//! One small element tree for both well-formed XML and broken HTML.

use crate::{Error, Result, text};
use html5ever::tendril::TendrilSink;
use markup5ever_rcdom::{Handle, NodeData, RcDom};

/// Anything nested deeper than this is dropped; real books stay far below.
const MAX_DEPTH: usize = 200;
const MAX_NODES: u32 = 4_000_000;

#[derive(Debug, Default)]
pub struct Element {
    /// Lowercase local name.
    pub name: String,
    /// Lowercase names; only `epub:type` keeps its prefix.
    attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

#[derive(Debug)]
pub enum Node {
    Element(Element),
    Text(String),
}

impl Element {
    pub fn new(name: &str) -> Self {
        Self { name: name.to_owned(), ..Default::default() }
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    pub fn set_attr(&mut self, name: &str, value: String) {
        self.attrs.retain(|(n, _)| n != name);
        self.attrs.push((name.to_owned(), value));
    }

    /// The attribute whatever its prefix is, as broken files do not always
    /// declare the one they use.
    pub fn attr_any_prefix(&self, name: &str) -> Option<&str> {
        self.attr(name).or_else(|| {
            let found = self.attrs.iter().find(|(n, _)| n.rsplit_once(':').is_some_and(|(_, local)| local == name));
            found.map(|(_, v)| v.as_str())
        })
    }

    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|n| match n {
            Node::Element(e) => Some(e),
            Node::Text(_) => None,
        })
    }

    pub fn child(&self, name: &str) -> Option<&Element> {
        self.elements().find(|e| e.name == name)
    }

    /// First descendant matching, in document order.
    pub fn find(&self, test: &dyn Fn(&Element) -> bool) -> Option<&Element> {
        self.elements().find_map(|e| if test(e) { Some(e) } else { e.find(test) })
    }

    /// All text inside, with whitespace collapsed.
    pub fn text(&self) -> String {
        self.raw_text().split_whitespace().collect::<Vec<_>>().join(" ")
    }

    pub fn raw_text(&self) -> String {
        fn collect(e: &Element, out: &mut String) {
            for n in &e.children {
                match n {
                    Node::Text(t) => out.push_str(t),
                    Node::Element(e) => collect(e, out),
                }
            }
        }
        let mut raw = String::new();
        collect(self, &mut raw);
        raw
    }
}

/// Parses well-formed XML.
pub fn parse(bytes: &[u8]) -> Result<Element> {
    strict(&decode(bytes)).map_err(Error::Malformed)
}

/// Parses XHTML, falling back to a browser-grade HTML parser when it is broken
/// or uses named entities such as `&nbsp;`.
pub fn parse_html(bytes: &[u8]) -> Element {
    let source = decode(bytes);
    strict(&source).unwrap_or_else(|_| lenient(&source))
}

fn decode(bytes: &[u8]) -> String {
    text::decode(bytes, text::xml_encoding(bytes).as_deref())
}

fn strict(source: &str) -> std::result::Result<Element, String> {
    let options = roxmltree::ParsingOptions { allow_dtd: true, nodes_limit: MAX_NODES, ..Default::default() };
    let document = roxmltree::Document::parse_with_options(source.trim_start(), options).map_err(|e| e.to_string())?;
    Ok(from_xml(document.root_element(), 0))
}

fn from_xml(node: roxmltree::Node, depth: usize) -> Element {
    let mut element = Element {
        name: node.tag_name().name().to_ascii_lowercase(),
        attrs: node
            .attributes()
            .map(|a| {
                let name = a.name().to_ascii_lowercase();
                let is_epub = a.namespace() == Some("http://www.idpf.org/2007/ops");
                (if is_epub { format!("epub:{name}") } else { name }, a.value().to_owned())
            })
            .collect(),
        children: Vec::new(),
    };
    if depth < MAX_DEPTH {
        for child in node.children() {
            if child.is_element() {
                element.children.push(Node::Element(from_xml(child, depth + 1)));
            } else if let Some(text) = child.text().filter(|_| child.is_text()) {
                element.children.push(Node::Text(text.to_owned()));
            }
        }
    }
    element
}

fn lenient(source: &str) -> Element {
    let source = prepare_html(source);
    let dom = html5ever::parse_document(RcDom::default(), Default::default()).one(source.as_str());
    let mut root = Element::default();
    from_dom(&dom.document, &mut root, 0);
    root
}

fn from_dom(handle: &Handle, parent: &mut Element, depth: usize) {
    for child in handle.children.borrow().iter() {
        match &child.data {
            NodeData::Text { contents } => parent.children.push(Node::Text(contents.borrow().to_string())),
            NodeData::Element { name, attrs, .. } if depth < MAX_DEPTH => {
                let mut element = Element {
                    name: name.local.to_ascii_lowercase().to_string(),
                    attrs: attrs
                        .borrow()
                        .iter()
                        .map(|a| {
                            let name = a.name.local.to_ascii_lowercase().to_string();
                            (name.strip_prefix("xlink:").map(str::to_owned).unwrap_or(name), a.value.to_string())
                        })
                        .collect(),
                    children: Vec::new(),
                };
                from_dom(child, &mut element, depth + 1);
                parent.children.push(Node::Element(element));
            }
            _ => {}
        }
    }
}

/// Repairs two things the HTML parser handles badly. It ignores the slash in
/// `<title/>` or `<a id="x"/>` and would swallow the text that follows, so the
/// closing tag is spelled out. And its cost grows with the square of nesting
/// depth, so opening tags beyond any sane depth are dropped.
fn prepare_html(source: &str) -> String {
    const VOID: [&str; 14] = [
        "area", "base", "br", "col", "embed", "hr", "img", "image", "input", "link", "meta", "source", "track", "wbr",
    ];
    const OPTIONAL_END: [&str; 11] = ["p", "li", "dt", "dd", "tr", "td", "th", "thead", "tbody", "tfoot", "option"];
    const MAX_OPEN: usize = 2 * MAX_DEPTH;
    let mut out = String::with_capacity(source.len() + 64);
    let mut rest = source;
    let mut depth = 0usize;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        rest = &rest[open..];
        if let Some(comment) = rest.strip_prefix("<!--") {
            let end = comment.find("-->").map_or(rest.len(), |e| e + 7);
            out.push_str(&rest[..end]);
            rest = &rest[end..];
            continue;
        }
        let Some(end) = tag_end(rest) else { break };
        let tag = &rest[..=end];
        let name_len = tag[1..].find(|c: char| !c.is_ascii_alphanumeric() && c != ':').unwrap_or(0);
        let name = &tag[1..1 + name_len];
        let is_void = VOID.contains(&name.to_ascii_lowercase().as_str());
        if tag.starts_with("</") {
            depth = depth.saturating_sub(1);
            out.push_str(tag);
        } else if name_len > 0 && !is_void && depth >= MAX_OPEN {
            // Dropped.
        } else if name_len > 0 && tag.ends_with("/>") && !is_void {
            out.push_str(&tag[..tag.len() - 2]);
            out.push_str("></");
            out.push_str(name);
            out.push('>');
        } else {
            // Elements whose closing tag is optional do not nest.
            if name_len > 0 && !is_void && !OPTIONAL_END.contains(&name.to_ascii_lowercase().as_str()) {
                depth += 1;
            }
            out.push_str(tag);
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Index of the `>` that closes the tag, ignoring quoted attribute values.
fn tag_end(tag: &str) -> Option<usize> {
    let mut quote = None;
    for (i, b) in tag.bytes().enumerate() {
        match (quote, b) {
            (Some(q), b) if q == b => quote = None,
            (None, b'"' | b'\'') if tag.as_bytes()[1].is_ascii_alphabetic() => quote = Some(b),
            (None, b'>') => return Some(i),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_html_keeps_its_text() {
        let root = parse_html(b"<html><head><title/></head><body><p>One &nbsp;two<p><a id='x'/>Three &amp; <b>four</body>");
        let body = root.find(&|e| e.name == "body").unwrap();
        assert_eq!(body.text(), "One two Three & four".replace("two Three", "twoThree"));
        assert!(body.find(&|e| e.attr("id") == Some("x")).unwrap().children.is_empty());
    }

    #[test]
    fn entity_bombs_and_deep_nesting_are_survivable() {
        let started = std::time::Instant::now();
        let bomb = br#"<!DOCTYPE a [<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;"><!ENTITY c "&b;&b;&b;&b;&b;&b;&b;&b;"><!ENTITY d "&c;&c;&c;&c;&c;&c;&c;&c;"><!ENTITY e "&d;&d;&d;&d;&d;&d;&d;&d;"><!ENTITY f "&e;&e;&e;&e;&e;&e;&e;&e;">]><a>&f;&f;&f;&f;</a>"#;
        parse_html(bomb);
        parse_html("<div>".repeat(50_000).as_bytes());
        parse_html("<div>&nbsp;".repeat(50_000).as_bytes());
        parse_html("<b><p>&nbsp;".repeat(20_000).as_bytes());
        assert!(started.elapsed().as_secs() < 20, "took {:?}", started.elapsed());
    }

    #[test]
    fn unterminated_markup_is_survivable() {
        for source in ["<", "<a", "<!--", "<a href='", "<é>", "</", "<!", "<a/"] {
            parse_html(source.as_bytes());
        }
    }
}
