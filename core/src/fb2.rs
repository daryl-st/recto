//! FictionBook 2: one XML file with the text, and the images in base64.

use crate::epub::title_from_name;
use crate::flow::{CHAPTER, Flow, weight};
use crate::model::*;
use crate::text::{decode, xml_encoding};
use crate::txt::read_all;
use crate::xml::{self, Element, Node};
use crate::{Adapter, Error, Result, path};
use std::collections::HashMap;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::ops::Range;

/// Parts longer than this are opened one chapter at a time.
const PART: usize = CHAPTER / 2;
const MAX_IMAGE: u64 = 64 * 1024 * 1024;

const CSS: &str = "
    .epigraph { margin-left: 3em; font-style: italic }
    .poem { margin: 1em 0 1em 1.5em }
    .stanza { margin-top: 0.8em }
    .v { text-indent: 0; text-align: left }
    .text-author { text-align: right; text-indent: 0; font-style: italic }
    .date { text-align: right; text-indent: 0 }
    .subtitle { text-align: center; text-indent: 0; font-weight: bold; margin: 1em 0 0.5em 0 }
    .empty-line { margin-top: 1em }
";

pub struct Fb2 {
    metadata: Metadata,
    flow: Flow,
    images: Images,
}

impl Fb2 {
    pub fn open(source: impl Read + Seek + Send + 'static, name: &str) -> Result<Self> {
        let (text, images) = read(source)?;
        let mut root = parse(&text)?;
        let metadata = read_metadata(&root, name);
        let mut reader = Reader { flow: Flow::new(CSS), sections: 0 };
        if let Some(cover) = &metadata.cover {
            let mut image = Element::new("img");
            image.set_attr("src", cover.clone());
            reader.flow.push(vec![Node::Element(image)]);
        }
        let bodies = std::mem::take(&mut root.children).into_iter().filter_map(|n| match n {
            Node::Element(e) if e.name == "body" => Some(e),
            _ => None,
        });
        for (i, body) in bodies.enumerate() {
            if i == 0 { reader.body(body) } else { reader.notes(body) }
        }
        let flow = reader.flow;
        if flow.chapter_count() == 0 {
            return Err(Error::Malformed("the book has no text".into()));
        }
        Ok(Self { metadata, flow, images })
    }
}

impl Adapter for Fb2 {
    fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    fn toc(&self) -> &[TocEntry] {
        &self.flow.toc
    }

    fn chapter_count(&self) -> usize {
        self.flow.chapter_count()
    }

    fn chapter_weights(&self) -> Vec<u64> {
        self.flow.chapter_weights()
    }

    fn chapter(&mut self, index: usize) -> Result<Chapter> {
        self.flow.chapter(index)
    }

    fn resource(&mut self, path: &str) -> Result<Vec<u8>> {
        self.images.read(path)
    }

    fn resolve_link(&self, link: &str) -> Option<(usize, Option<String>)> {
        self.flow.resolve_link(link)
    }
}

/// Reads only what a library shows: the metadata and the cover image.
pub fn peek(source: impl Read + Seek + Send + 'static, name: &str) -> Result<(Metadata, Option<Vec<u8>>)> {
    let (mut text, mut images) = read(source)?;
    if let Some(end) = text.find("</description>") {
        text.truncate(end);
        text.push_str("</description></FictionBook>");
    }
    let metadata = read_metadata(&parse(&text)?, name);
    let cover = metadata.cover.as_ref().and_then(|c| images.read(c).ok());
    Ok((metadata, cover))
}

trait Source: Read + Seek + Send {}
impl<T: Read + Seek + Send> Source for T {}

/// Images stay in the file until they are needed.
struct Images {
    source: Box<dyn Source>,
    ranges: HashMap<String, Range<u64>>,
}

impl Images {
    fn read(&mut self, id: &str) -> Result<Vec<u8>> {
        let range = self.ranges.get(id).ok_or(Error::NotFound)?;
        if range.end - range.start > MAX_IMAGE {
            return Err(Error::TooLarge);
        }
        self.source.seek(SeekFrom::Start(range.start))?;
        let mut encoded = Vec::new();
        self.source.by_ref().take(range.end - range.start).read_to_end(&mut encoded)?;
        Ok(from_base64(&encoded))
    }
}

/// Returns the text without the images, and the images.
fn read(source: impl Read + Seek + Send + 'static) -> Result<(String, Images)> {
    let mut source: Box<dyn Source> = Box::new(source);
    let mut magic = [0; 4];
    let is_zip = source.read_exact(&mut magic).is_ok() && &magic == b"PK\x03\x04";
    source.rewind()?;
    if is_zip {
        let mut archive = zip::ZipArchive::new(source)?;
        let index = (0..archive.len())
            .find(|&i| is_fb2(&archive, i))
            .ok_or(Error::Unsupported)?;
        source = Box::new(Cursor::new(read_all(archive.by_index(index)?)?));
    }
    let mut bytes = read_all(&mut source)?;
    if bytes.starts_with(b"\xFF\xFE") || bytes.starts_with(b"\xFE\xFF") {
        bytes = decode(&bytes, None).into_bytes();
        source = Box::new(Cursor::new(bytes.clone()));
    }
    let declared = xml_encoding(&bytes);
    let mut ranges = HashMap::new();
    let mut text = Vec::new();
    let mut rest = 0;
    let find = |from: usize, what: &[u8]| memchr::memmem::find(&bytes[from..], what).map(|i| from + i);
    while let Some(start) = find(rest, b"<binary") {
        text.extend_from_slice(&bytes[rest..start]);
        rest = bytes.len();
        let Some(content) = find(start, b">").map(|i| i + 1) else { break };
        let end = find(content, b"<").unwrap_or(bytes.len());
        let tag = String::from_utf8_lossy(&bytes[start..content]);
        if let Some(id) = attribute(&tag, "id") {
            ranges.entry(id.to_owned()).or_insert(content as u64..end as u64);
        }
        rest = find(end, b">").map_or(bytes.len(), |i| i + 1);
    }
    text.extend_from_slice(&bytes[rest..]);
    Ok((decode(&text, declared.as_deref()), Images { source, ranges }))
}

fn is_fb2<R: Read + Seek>(archive: &zip::ZipArchive<R>, index: usize) -> bool {
    archive.name_for_index(index).and_then(|n| n.ok()).is_some_and(|n| n.to_lowercase().ends_with(".fb2"))
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let value = tag.split_whitespace().find_map(|part| part.strip_prefix(name)?.strip_prefix('='))?;
    let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    // The value may contain spaces, so it is read from the whole tag again.
    let start = value.as_ptr() as usize - tag.as_ptr() as usize + 1;
    tag[start..].split(quote).next()
}

fn from_base64(encoded: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(encoded.len() / 4 * 3);
    let (mut bits, mut count) = (0u32, 0);
    for b in encoded {
        let value = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        bits = bits << 6 | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    out
}

/// An HTML parser gives these names a meaning of its own.
const CLASHING: [&str; 4] = ["title", "body", "style", "image"];

fn parse(text: &str) -> Result<Element> {
    // The text is decoded already, whatever its declaration says.
    let text = text.trim_start();
    let text = match text.strip_prefix("<?xml").and_then(|t| t.split_once("?>")) {
        Some((_, rest)) => rest,
        None => text,
    };
    if let Ok(root) = xml::parse(text.as_bytes())
        && root.name == "fictionbook"
    {
        return Ok(root);
    }
    let mut text = text.to_owned();
    for name in CLASHING {
        for open in ["<", "</"] {
            text = text.replace(&format!("{open}{name}"), &format!("{open}fb-{name}"));
        }
    }
    let mut root = xml::parse_html(text.as_bytes());
    restore_names(&mut root);
    take(&mut root, "fictionbook").ok_or_else(|| Error::Malformed("not a FictionBook".into()))
}

fn restore_names(element: &mut Element) {
    if let Some(name) = element.name.strip_prefix("fb-") {
        element.name = name.to_owned();
    }
    for node in &mut element.children {
        if let Node::Element(e) = node {
            restore_names(e);
        }
    }
}

fn take(element: &mut Element, name: &str) -> Option<Element> {
    if element.name == name {
        return Some(std::mem::take(element));
    }
    element.children.iter_mut().find_map(|n| match n {
        Node::Element(e) => take(e, name),
        Node::Text(_) => None,
    })
}

fn read_metadata(root: &Element, name: &str) -> Metadata {
    let empty = Element::default();
    let description = root.child("description").unwrap_or(&empty);
    let info = description.child("title-info").unwrap_or(&empty);
    let text = |parent: &Element, tag: &str| parent.child(tag).map(Element::text).filter(|t| !t.is_empty());
    let mut authors = Vec::new();
    let mut author_sort = String::new();
    for author in info.elements().filter(|e| e.name == "author") {
        let given: Vec<_> = ["first-name", "middle-name"].iter().filter_map(|n| text(author, n)).collect();
        let (given, last) = (given.join(" "), text(author, "last-name").unwrap_or_default());
        let (full, sort) = match (given.is_empty(), last.is_empty()) {
            (false, false) => (format!("{given} {last}"), format!("{last}, {given}")),
            (true, true) => match text(author, "nickname") {
                Some(nickname) => (nickname.clone(), nickname),
                None => continue,
            },
            _ => (format!("{given}{last}"), format!("{given}{last}")),
        };
        if authors.is_empty() {
            author_sort = sort;
        }
        authors.push(full);
    }
    let sequence = info.child("sequence").filter(|s| s.attr("name").is_some_and(|n| !n.trim().is_empty()));
    let cover = info.child("coverpage").and_then(|c| c.find(&|e| e.name == "image")).and_then(image_id);
    Metadata {
        title: text(info, "book-title").unwrap_or_else(|| title_from_name(title_from_name(name).as_str())),
        authors,
        author_sort,
        series: sequence.and_then(|s| s.attr("name")).map(|n| n.trim().to_owned()),
        series_index: sequence
            .and_then(|s| s.attr("number")?.trim().parse().ok())
            .filter(|n: &f32| n.is_finite()),
        language: text(info, "lang"),
        identifier: description.child("document-info").and_then(|d| text(d, "id")),
        cover,
    }
}

fn image_id(image: &Element) -> Option<String> {
    Some(image.attr_any_prefix("href")?.trim().trim_start_matches('#').to_owned()).filter(|id| !id.is_empty())
}

struct Reader {
    flow: Flow,
    sections: usize,
}

impl Reader {
    fn body(&mut self, body: Element) {
        let (own, sections) = split(body);
        self.own(own, 1, None);
        for section in sections {
            self.section(section, 0);
        }
    }

    /// Notes are short and only reached through links.
    fn notes(&mut self, body: Element) {
        let title = body.child("title").map(title_text);
        let id = self.next_id();
        let mut nodes = vec![Node::Element(anchor(&id))];
        for node in body.children {
            if let Node::Element(mut e) = node {
                convert(&mut e, 2);
                nodes.push(Node::Element(e));
            }
        }
        self.flow.push(nodes);
        self.flow.push_entry(title.unwrap_or_default(), 0, &id);
    }

    fn section(&mut self, mut section: Element, depth: u32) {
        let is_long = section.children.iter().map(weight).sum::<usize>() > PART;
        if is_long && section.child("section").is_some() {
            let title = section.child("title").map(title_text);
            let id = section.attr("id").map(str::to_owned).unwrap_or_else(|| self.next_id());
            let (own, sections) = split(section);
            self.own(own, depth, Some((id, title.unwrap_or_default())));
            for section in sections {
                self.section(section, depth + 1);
            }
            return;
        }
        let mut entries = Vec::new();
        self.name_sections(&mut section, depth, &mut entries);
        let id = section.attr("id").map(anchor);
        convert_children(&mut section, depth + 1);
        let mut nodes: Vec<_> = id.map(Node::Element).into_iter().collect();
        nodes.append(&mut section.children);
        self.flow.push(nodes);
        for (title, depth, id) in entries {
            self.flow.push_entry(title, depth, &id);
        }
    }

    /// What a long section has before its subsections.
    fn own(&mut self, nodes: Vec<Node>, depth: u32, entry: Option<(String, String)>) {
        let mut out = Vec::new();
        if let Some((id, _)) = &entry {
            out.push(Node::Element(anchor(id)));
        }
        for node in nodes {
            if let Node::Element(mut e) = node {
                convert(&mut e, depth + 1);
                out.push(Node::Element(e));
            }
        }
        if out.len() > usize::from(entry.is_some()) {
            self.flow.push(out);
        }
        if let Some((id, title)) = entry {
            self.flow.push_entry(title, depth, &id);
        }
    }

    /// Makes sure that every section with a title can be linked to.
    fn name_sections(&mut self, section: &mut Element, depth: u32, entries: &mut Vec<(String, u32, String)>) {
        if let Some(title) = section.child("title").map(title_text) {
            let id = section.attr("id").map(str::to_owned).unwrap_or_else(|| self.next_id());
            section.set_attr("id", id.clone());
            entries.push((title, depth, id));
        }
        for node in &mut section.children {
            if let Node::Element(e) = node
                && e.name == "section"
            {
                self.name_sections(e, depth + 1, entries);
            }
        }
    }

    fn next_id(&mut self) -> String {
        self.sections += 1;
        format!("recto-section-{}", self.sections)
    }
}

fn anchor(id: &str) -> Element {
    let mut anchor = Element::new("a");
    anchor.set_attr("id", id.to_owned());
    anchor
}

/// Separates the subsections from what comes before them.
fn split(parent: Element) -> (Vec<Node>, Vec<Element>) {
    let (mut own, mut sections) = (Vec::new(), Vec::new());
    for node in parent.children {
        match node {
            Node::Element(e) if e.name == "section" => sections.push(e),
            node => own.push(node),
        }
    }
    (own, sections)
}

/// Titles have a paragraph for each line.
fn title_text(title: &Element) -> String {
    let mut out = String::new();
    for line in title.elements().map(Element::text).filter(|l| !l.is_empty()) {
        if !out.is_empty() {
            out.push_str(if out.ends_with(|c: char| c.is_alphanumeric()) { ". " } else { " " });
        }
        out.push_str(&line);
    }
    if out.is_empty() { title.text() } else { out }
}

fn convert_children(element: &mut Element, depth: u32) {
    for node in &mut element.children {
        if let Node::Element(e) = node {
            convert(e, depth);
        }
    }
}

/// Turns FictionBook elements into the XHTML ones that mean the same.
/// `depth` is the heading level of a title found here.
fn convert(element: &mut Element, depth: u32) {
    let (name, is_classed) = match element.name.as_str() {
        "title" => {
            let mut lines = Vec::new();
            for node in std::mem::take(&mut element.children) {
                match node {
                    Node::Element(mut line) if line.name != "empty-line" => {
                        if !lines.is_empty() {
                            lines.push(Node::Element(Element::new("br")));
                        }
                        convert(&mut line, depth);
                        if line.name == "p" {
                            line.name = "span".to_owned();
                        }
                        lines.push(Node::Element(line));
                    }
                    Node::Text(text) if !text.trim().is_empty() => lines.push(Node::Text(text)),
                    _ => {}
                }
            }
            element.children = lines;
            element.name = format!("h{}", depth.clamp(1, 6));
            return;
        }
        "section" => {
            convert_children(element, depth + 1);
            element.name = "div".to_owned();
            return;
        }
        "image" => {
            if let Some(id) = image_id(element) {
                element.set_attr("src", id);
            }
            ("img", false)
        }
        "a" => {
            if let Some(href) = element.attr_any_prefix("href").map(str::to_owned) {
                // Links to other files lead nowhere.
                let is_useful = href.starts_with('#') || path::is_external(&href);
                element.set_attr("href", if is_useful { href } else { String::new() });
            }
            ("a", false)
        }
        "epigraph" => ("blockquote", true),
        "cite" => ("blockquote", false),
        "emphasis" => ("em", false),
        "strikethrough" => ("s", false),
        "style" => ("span", false),
        "poem" | "stanza" | "annotation" | "empty-line" => ("div", true),
        "v" | "text-author" | "subtitle" | "date" => ("p", true),
        _ => return convert_children(element, depth),
    };
    if is_classed {
        let class = element.name.clone();
        element.set_attr("class", class);
    }
    element.name = name.to_owned();
    convert_children(element, depth);
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOOK: &str = r##"<?xml version="1.0" encoding="windows-1251"?>
<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0" xmlns:l="http://www.w3.org/1999/xlink">
<description><title-info><author><first-name>Лев</first-name><middle-name>Н.</middle-name><last-name>Толстой</last-name></author>
<book-title>Проба</book-title><lang>ru</lang><sequence name="Ряд" number="2"/>
<coverpage><image l:href="#c.png"/></coverpage></title-info><document-info><id>abc</id></document-info></description>
<body><title><p>Проба</p></title>
<section id="one"><title><p>Глава 1</p><p>Начало</p></title><epigraph><p>мудрость</p><text-author>кто-то</text-author></epigraph>
<p>Текст <emphasis>важный</emphasis><a l:href="#n1" type="note">[1]</a>.</p><empty-line/><subtitle>* * *</subtitle>
<poem><stanza><v>строка</v><v>другая</v></stanza></poem><image l:href="#c.png"/></section></body>
<body name="notes"><title><p>Примечания</p></title><section id="n1"><title><p>1</p></title><p>сноска</p></section></body>
<binary id="c.png" content-type="image/png">aGVs
bG8=</binary></FictionBook>"##;

    fn open(text: &str) -> Result<Fb2> {
        let (bytes, _, _) = encoding_rs::WINDOWS_1251.encode(text);
        Fb2::open(Cursor::new(bytes.into_owned()), "x.fb2")
    }

    #[test]
    fn reads_a_book() {
        let mut book = open(BOOK).unwrap();
        let m = book.metadata();
        assert_eq!((m.title.as_str(), m.authors[0].as_str()), ("Проба", "Лев Н. Толстой"));
        assert_eq!((m.author_sort.as_str(), m.series.as_deref(), m.series_index), ("Толстой, Лев Н.", Some("Ряд"), Some(2.0)));
        assert_eq!(book.resource("c.png").unwrap(), b"hello");
        // Cover, title, the section and the notes.
        assert_eq!(book.chapter_count(), 4);
        let toc: Vec<_> = book.toc().iter().map(|t| (t.title.as_str(), t.chapter)).collect();
        assert_eq!(toc, [("Глава 1. Начало", 2), ("Примечания", 3)]);
        let chapter = book.chapter(2).unwrap();
        let text: Vec<_> = chapter.blocks.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(text, ["Глава 1\nНачало", "мудрость", "кто-то", "Текст важный[1].", "* * *", "строка", "другая", "\u{FFFC}"]);
        assert_eq!(chapter.blocks[7].kind, BlockKind::Image { path: "c.png".into(), alt: String::new() });
        let link = chapter.blocks[3].spans.iter().find_map(|s| s.link.clone()).unwrap();
        assert_eq!(book.resolve_link(&link), Some((3, Some("n1".into()))));
    }

    #[test]
    fn reads_broken_xml_and_peeks() {
        let broken = BOOK.replace("<empty-line/>", "<empty-line/>&nbsp;").replace(" xmlns:l=\"http://www.w3.org/1999/xlink\"", "");
        let mut book = open(&broken).unwrap();
        assert_eq!(book.metadata().title, "Проба");
        assert!(book.chapter(2).unwrap().text().contains("Текст важный[1]."));
        assert!(book.toc()[0].title.contains("Глава 1"));
        let (bytes, _, _) = encoding_rs::WINDOWS_1251.encode(BOOK);
        let (metadata, cover) = peek(Cursor::new(bytes.into_owned()), "x").unwrap();
        assert_eq!((metadata.title.as_str(), cover.as_deref()), ("Проба", Some(&b"hello"[..])));
    }

    #[test]
    fn long_parts_are_split() {
        let section = |i: usize| format!("<section><title><p>C{i}</p></title><p>{}</p></section>", "word ".repeat(6000));
        let body: String = (0..5).map(section).collect();
        let text = format!("<FictionBook><body><section><title><p>Part</p></title>{body}</section></body></FictionBook>");
        let book = open(&text).unwrap();
        assert_eq!(book.chapter_count(), 6);
        assert_eq!(book.toc()[2], TocEntry { title: "C1".into(), depth: 1, chapter: 2, anchor: Some("recto-section-3".into()) });
    }

    #[test]
    fn damaged_files_are_errors() {
        assert!(matches!(open("<FictionBook></FictionBook>"), Err(Error::Malformed(_))));
        assert!(matches!(open("<html></html>"), Err(Error::Malformed(_))));
        for end in (0..BOOK.len()).step_by(37).filter(|&e| BOOK.is_char_boundary(e)) {
            let _ = open(&BOOK[..end]);
        }
    }
}
