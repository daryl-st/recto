//! Turns an XHTML tree into document blocks.

use crate::model::*;
use crate::path;
use crate::text::utf16_len;
use crate::xml::{Element, Node};

const OBJECT: &str = "\u{FFFC}";

/// `file` is the chapter's path in the archive; links resolve against it.
pub fn to_chapter(root: &Element, file: &str) -> Chapter {
    let mut builder = Builder { file, ..Default::default() };
    let body = if root.name == "body" { Some(root) } else { root.find(&|e| e.name == "body") };
    builder.children(body.unwrap_or(root), &Context::default());
    builder.flush(&Context::default());
    builder.chapter.length = builder.offset.saturating_sub(1);
    let length = builder.chapter.length;
    // Anchors after the last block point at its end.
    for anchor in &mut builder.chapter.anchors {
        anchor.offset = anchor.offset.min(length);
    }
    builder.chapter
}

#[derive(Clone, Default)]
struct Context {
    style: Style,
    link: Option<String>,
    kind: Kind,
    list_depth: u8,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Kind {
    #[default]
    Paragraph,
    Heading(u8),
    Quote,
    Preformatted,
    ListItem,
}

#[derive(Default)]
struct Builder<'a> {
    file: &'a str,
    chapter: Chapter,
    /// Chapter offset where the current block starts.
    offset: u32,
    text: String,
    length: u32,
    spans: Vec<Span>,
    /// Collapsed whitespace, styled like the place it was found in.
    space_pending: Option<Context>,
    marker: Option<String>,
}

impl Builder<'_> {
    fn children(&mut self, element: &Element, context: &Context) {
        let mut number = element.attr("start").and_then(|s| s.parse::<i64>().ok()).unwrap_or(1);
        for node in &element.children {
            match node {
                Node::Text(text) => self.push_text(text, context),
                Node::Element(child) => {
                    if child.name == "li" {
                        self.flush(context);
                        self.marker = Some(if element.name == "ol" {
                            number = child.attr("value").and_then(|v| v.parse().ok()).unwrap_or(number);
                            let marker = format!("{number}.");
                            number = number.saturating_add(1);
                            marker
                        } else {
                            "•".to_owned()
                        });
                    }
                    self.element(child, context);
                }
            }
        }
    }

    fn element(&mut self, element: &Element, context: &Context) {
        if let Some(id) = element.attr("id").or_else(|| element.attr("name").filter(|_| element.name == "a")) {
            let pending = u32::from(self.space_pending.is_some() && self.length > 0);
            self.chapter.anchors.push(Anchor { id: id.to_owned(), offset: self.offset + self.length + pending });
        }
        let mut inner = context.clone();
        let mut style = |s: Style| inner.style = inner.style.with(s);
        match element.name.as_str() {
            "head" | "script" | "style" | "template" | "title" | "audio" | "video" | "rp" | "rt" => return,
            "br" => {
                self.space_pending = None;
                if self.length > 0 {
                    self.push_raw("\n", context);
                }
                return;
            }
            "hr" => {
                self.flush(context);
                self.push_object(BlockKind::Separator);
                return;
            }
            "img" | "image" => {
                if let Some(source) = element.attr("src").or_else(|| element.attr("href"))
                    && !path::is_external(source)
                {
                    self.flush(context);
                    self.push_object(BlockKind::Image {
                        path: path::split_fragment(&path::resolve(self.file, source)).0.to_owned(),
                        alt: element.attr("alt").unwrap_or_default().to_owned(),
                    });
                }
                return;
            }
            "b" | "strong" | "th" => style(Style::BOLD),
            "i" | "em" | "cite" | "dfn" | "var" => style(Style::ITALIC),
            "u" | "ins" => style(Style::UNDERLINE),
            "s" | "del" | "strike" => style(Style::STRIKE),
            "sup" => style(Style::SUPERSCRIPT),
            "sub" => style(Style::SUBSCRIPT),
            "code" | "kbd" | "samp" | "tt" => style(Style::MONOSPACE),
            "a" => {
                if let Some(href) = element.attr("href").filter(|h| !h.trim().is_empty()) {
                    let href = href.trim();
                    inner.link =
                        Some(if path::is_external(href) { href.to_owned() } else { path::resolve(self.file, href) });
                }
            }
            _ => {}
        }
        match element.name.as_str() {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => inner.kind = Kind::Heading(element.name.as_bytes()[1] - b'0'),
            "blockquote" => inner.kind = Kind::Quote,
            "pre" => inner.kind = Kind::Preformatted,
            "li" => inner.kind = Kind::ListItem,
            "ul" | "ol" => inner.list_depth = inner.list_depth.saturating_add(1),
            "td" | "th" if self.length > 0 => {
                self.space_pending = None;
                self.push_raw("\u{2003}", context);
            }
            _ => {}
        }
        let is_block = matches!(
            element.name.as_str(),
            "address" | "article" | "aside" | "blockquote" | "body" | "caption" | "center" | "dd" | "details" | "div"
                | "dl" | "dt" | "figcaption" | "figure" | "footer" | "form" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
                | "header" | "hgroup" | "li" | "main" | "nav" | "ol" | "p" | "pre" | "section" | "summary" | "table"
                | "tbody" | "tfoot" | "thead" | "tr" | "ul"
        );
        if is_block {
            self.flush(context);
        }
        self.children(element, &inner);
        if is_block {
            self.flush(&inner);
        }
        if element.name == "li" {
            self.marker = None;
        }
    }

    fn push_text(&mut self, text: &str, context: &Context) {
        if context.kind == Kind::Preformatted {
            let text = text.replace("\r\n", "\n").replace('\t', "    ");
            self.push_raw(&text, context);
            return;
        }
        let is_space = |c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}');
        for (i, word) in text.split(is_space).enumerate() {
            if i > 0 && self.space_pending.is_none() {
                self.space_pending = Some(context.clone());
            }
            if word.is_empty() {
                continue;
            }
            if let Some(outer) = self.space_pending.take()
                && self.length > 0
                && !self.text.ends_with('\n')
            {
                self.push_raw(" ", &outer);
            }
            self.push_raw(word, context);
        }
    }

    fn push_raw(&mut self, text: &str, context: &Context) {
        let start = self.length;
        self.text.push_str(text);
        self.length += utf16_len(text);
        if context.style == Style::default() && context.link.is_none() {
            return;
        }
        match self.spans.last_mut() {
            Some(last) if last.end == start && last.style == context.style && last.link == context.link => {
                last.end = self.length;
            }
            _ => self.spans.push(Span {
                start,
                end: self.length,
                style: context.style,
                link: context.link.clone(),
            }),
        }
    }

    fn push_object(&mut self, kind: BlockKind) {
        self.chapter.blocks.push(Block { kind, text: OBJECT.to_owned(), spans: Vec::new(), start: self.offset });
        self.offset += 2;
    }

    fn flush(&mut self, context: &Context) {
        self.space_pending = None;
        let mut text = std::mem::take(&mut self.text);
        let mut spans = std::mem::take(&mut self.spans);
        self.length = 0;
        text.truncate(text.trim_end_matches(['\n', ' ']).len());
        // A non-breaking space alone is a common way to fake vertical spacing.
        if text.chars().all(char::is_whitespace) {
            return;
        }
        let length = utf16_len(&text);
        spans.retain_mut(|s| {
            s.end = s.end.min(length);
            s.start < s.end
        });
        let kind = match context.kind {
            Kind::Paragraph if context.list_depth == 0 => BlockKind::Paragraph,
            Kind::Paragraph | Kind::ListItem => {
                BlockKind::ListItem { depth: context.list_depth.max(1), marker: self.marker.take() }
            }
            Kind::Heading(level) => BlockKind::Heading { level },
            Kind::Quote => BlockKind::Quote,
            Kind::Preformatted => BlockKind::Preformatted,
        };
        self.chapter.blocks.push(Block { kind, text, spans, start: self.offset });
        self.offset += length + 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml;

    fn chapter(body: &str) -> Chapter {
        let chapter = to_chapter(&xml::parse_html(format!("<html><body>{body}</body></html>").as_bytes()), "t/c.xhtml");
        // Every block must start where the previous one ended, plus a separator.
        let mut expected = 0;
        for block in &chapter.blocks {
            assert_eq!(block.start, expected);
            let length = utf16_len(&block.text);
            assert!(block.spans.iter().all(|s| s.start < s.end && s.end <= length));
            expected += length + 1;
        }
        assert_eq!(chapter.length, expected.saturating_sub(1));
        chapter
    }

    #[test]
    fn collapses_whitespace_across_inline_elements() {
        let c = chapter("<p>\n  One <i> two</i>\n three </p>  <p>&#160;</p><p>four</p>");
        assert_eq!(c.blocks.len(), 2);
        assert_eq!(c.blocks[0].text, "One two three");
        assert_eq!(c.blocks[0].spans, [Span { start: 4, end: 7, style: Style::ITALIC, link: None }]);
        assert_eq!(c.blocks[1].start, 14);
    }

    #[test]
    fn offsets_are_utf16() {
        let c = chapter("<p>😀 <b>x</b></p><p id='next'>y</p>");
        assert_eq!((c.blocks[0].spans[0].start, c.blocks[0].spans[0].end), (3, 4));
        assert_eq!(c.blocks[1].start, 5);
        assert_eq!(c.anchors, [Anchor { id: "next".into(), offset: 5 }]);
    }

    #[test]
    fn nested_styles_and_links_combine() {
        let c = chapter("<p><b>a<i>b</i></b><a href='../n.xhtml#f1'><sup>1</sup></a></p>");
        let spans = &c.blocks[0].spans;
        assert_eq!(spans[1].style, Style::BOLD.with(Style::ITALIC));
        assert_eq!(spans[2].style, Style::SUPERSCRIPT);
        assert_eq!(spans[2].link.as_deref(), Some("n.xhtml#f1"));
    }

    #[test]
    fn lists_images_and_breaks() {
        let c = chapter("<ol start='3'><li><p>a</p><p>b</p></li><li>c</li></ol><div>d<br/>e<img src='i.png' alt='x'/></div><hr/>");
        let kinds: Vec<_> = c.blocks.iter().map(|b| b.kind.clone()).collect();
        assert_eq!(kinds[0], BlockKind::ListItem { depth: 1, marker: Some("3.".into()) });
        assert_eq!(kinds[1], BlockKind::ListItem { depth: 1, marker: None });
        assert_eq!(kinds[2], BlockKind::ListItem { depth: 1, marker: Some("4.".into()) });
        assert_eq!(c.blocks[3].text, "d\ne");
        assert_eq!(kinds[4], BlockKind::Image { path: "t/i.png".into(), alt: "x".into() });
        assert_eq!(kinds[5], BlockKind::Separator);
    }

    #[test]
    fn preformatted_text_keeps_its_shape() {
        assert_eq!(chapter("<pre>a\n  b\n</pre>").blocks[0].text, "a\n  b");
    }

    #[test]
    fn empty_chapter() {
        let c = chapter("<div id='a'> </div>");
        assert!(c.blocks.is_empty());
        assert_eq!(c.anchors[0].offset, 0);
    }
}
