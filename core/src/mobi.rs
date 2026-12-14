//! Kindle books without DRM: the older MOBI 6 (.mobi, .prc, .azw) and KF8
//! (.azw3). A file may hold both; then the newer one is read.
//!
//! The formats are not published. This follows what the MobileRead community
//! and the KindleUnpack project documented.

use crate::css::StyleSheet;
use crate::epub::{surname_first, title_from_name};
use crate::model::*;
use crate::text::decode;
use crate::xml::{self, Element, Node};
use crate::{Adapter, Error, Result, content};
use std::collections::{BTreeSet, HashMap};
use std::io::{Read, Seek, SeekFrom};
use std::sync::Arc;

const MAX_RECORD: u64 = 64 * 1024 * 1024;
const MAX_TEXT: usize = 128 * 1024 * 1024;
const NONE: u32 = u32::MAX;

pub struct Mobi<R> {
    records: Records<R>,
    metadata: Metadata,
    toc: Vec<TocEntry>,
    /// The whole book as marked-up text, with links made harmless to parse.
    text: Vec<u8>,
    encoding: &'static str,
    layout: Layout,
    /// Number of the first image.
    images: usize,
    /// Places in the text that something links to.
    targets: BTreeSet<usize>,
}

enum Layout {
    /// One document, cut where the pages are.
    Mobi6 { chapters: Vec<(usize, usize)> },
    Kf8 { files: Vec<Skeleton>, fragments: Vec<Fragment>, flows: Vec<(usize, usize)>, sheets: HashMap<usize, Arc<StyleSheet>> },
}

/// A chapter's outer markup. Its fragments follow it in the text.
struct Skeleton {
    start: usize,
    length: usize,
    fragments: std::ops::Range<usize>,
}

struct Fragment {
    /// Where it goes, counted as if all earlier ones were inserted.
    position: usize,
    length: usize,
}

impl<R: Read + Seek> Mobi<R> {
    pub fn open(source: R, name: &str) -> Result<Self> {
        let (mut records, first) = open_file(source)?;
        let metadata = read_metadata(&first, name);
        let images = first.first_image;
        let header = match first.newer_part() {
            Some(start) => Header::read(&mut records, start).ok().filter(|h| h.version == 8).unwrap_or(first),
            None => first,
        };
        let text = read_text(&mut records, &header)?;
        let encoding = header.encoding;
        let mut book = Self {
            records,
            metadata,
            toc: Vec::new(),
            text,
            encoding,
            layout: Layout::Mobi6 { chapters: Vec::new() },
            images,
            targets: BTreeSet::new(),
        };
        if header.version == 8 { book.read_kf8(&header)? } else { book.read_mobi6(&header) }
        if book.chapter_count() == 0 {
            return Err(Error::Malformed("the book has no text".into()));
        }
        Ok(book)
    }

    fn read_mobi6(&mut self, header: &Header) {
        // Tags have no pages of their own, so every break starts a chapter.
        let mut chapters = Vec::new();
        let mut start = 0;
        for at in memchr::memmem::find_iter(&self.text, b"<mbp:pagebreak") {
            push_piece(&self.text, start, at, &mut chapters);
            start = at;
        }
        push_piece(&self.text, start, self.text.len(), &mut chapters);
        self.layout = Layout::Mobi6 { chapters };

        let is_digit = |b: &u8| b.is_ascii_digit();
        for at in memchr::memmem::find_iter(&self.text, b"filepos=") {
            let digits = self.text[at + 8..].iter().skip_while(|b| matches!(b, b'"' | b'\'')).take_while(|b| is_digit(b));
            self.targets.insert(digits.fold(0usize, |n, d| n.saturating_mul(10).saturating_add(usize::from(d - b'0'))));
        }
        let entries = header.contents.and_then(|at| read_contents(&mut self.records, at, self.encoding).ok());
        for entry in entries.into_iter().flatten() {
            if let Some(position) = entry.position {
                self.targets.insert(position);
                self.push_entry(entry.title, entry.depth, position);
            }
        }
        if self.toc.is_empty() {
            self.read_linked_contents();
        }
    }

    /// Old books only have a page of links as their contents.
    fn read_linked_contents(&mut self) {
        let start = String::from_utf8_lossy(&self.text[..self.text.len().min(64 * 1024)]).into_owned();
        let root = xml::parse_html(start.as_bytes());
        let reference = root.find(&|e| e.name == "reference" && e.attr("type").is_some_and(|t| t.eq_ignore_ascii_case("toc")));
        let Some(position) = reference.and_then(|r| r.attr("filepos")?.trim().parse::<usize>().ok()) else { return };
        let Some((chapter, _)) = self.locate(position) else { return };
        let Ok(page) = self.tree(chapter) else { return };
        fn collect(element: &Element, out: &mut Vec<(String, usize)>) {
            if let Some(position) = element.attr("filepos").and_then(|p| p.trim().parse().ok()) {
                out.push((element.text(), position));
            }
            element.elements().for_each(|e| collect(e, out));
        }
        let mut links = Vec::new();
        collect(&page, &mut links);
        for (title, position) in links {
            self.push_entry(title, 0, position);
        }
    }

    fn push_entry(&mut self, title: String, depth: u32, position: usize) {
        if let Some((chapter, anchor)) = self.locate(position).filter(|_| !title.is_empty()) {
            self.toc.push(TocEntry { title, depth, chapter, anchor: Some(anchor) });
        }
    }

    fn read_kf8(&mut self, header: &Header) -> Result<()> {
        let flows = match header.flows {
            Some((at, count)) => read_flows(&self.records.read(at)?, count, self.text.len()),
            None => Vec::new(),
        };
        let markup = flows.first().map_or(self.text.len(), |f| f.1);
        let mut fragments = Vec::new();
        if let Some(at) = header.fragments {
            for entry in read_index(&mut self.records, at)?.entries {
                fragments.push(Fragment {
                    position: entry.name.parse().unwrap_or(0),
                    length: entry.value(6, 1).unwrap_or(0) as usize,
                });
            }
        }
        let mut files = Vec::new();
        let mut next = 0usize;
        if let Some(at) = header.skeletons {
            for entry in read_index(&mut self.records, at)?.entries {
                let count = entry.value(1, 0).unwrap_or(0) as usize;
                let end = next.saturating_add(count).min(fragments.len());
                files.push(Skeleton {
                    start: entry.value(6, 0).unwrap_or(0) as usize,
                    length: entry.value(6, 1).unwrap_or(0) as usize,
                    fragments: next..end,
                });
                next = end;
            }
        }
        if files.is_empty() {
            files.push(Skeleton { start: 0, length: markup, fragments: 0..0 });
        }

        for link in ["kindle:pos:", "kindle:embed:", "kindle:flow:"] {
            let found: Vec<_> = memchr::memmem::find_iter(&self.text, link).collect();
            for at in found {
                // A name with a colon would be taken for a web address.
                self.text[at + 6] = b'/';
            }
        }
        let links: Vec<_> = memchr::memmem::find_iter(&self.text, b"kindle/pos:fid:")
            .filter_map(|at| parse_place(&self.text[at..(at + 64).min(self.text.len())]))
            .collect();
        self.targets.extend(links.into_iter().filter_map(|p| place(&fragments, p)));

        self.layout = Layout::Kf8 { files, fragments, flows, sheets: HashMap::new() };
        let entries = header.contents.and_then(|at| read_contents(&mut self.records, at, self.encoding).ok());
        for entry in entries.into_iter().flatten() {
            let Layout::Kf8 { fragments, .. } = &self.layout else { break };
            let position = entry.place.and_then(|p| place(fragments, p)).or(entry.position);
            if let Some(position) = position {
                self.targets.insert(position);
                self.push_entry(entry.title, entry.depth, position);
            }
        }
        Ok(())
    }

    /// The chapter with this place in the text, and the anchor put there.
    fn locate(&self, position: usize) -> Option<(usize, String)> {
        let starts: Vec<usize> = match &self.layout {
            Layout::Mobi6 { chapters } => chapters.iter().map(|c| c.0).collect(),
            Layout::Kf8 { files, .. } => files.iter().map(|f| f.start).collect(),
        };
        let chapter = starts.iter().rposition(|&s| s <= position).or((!starts.is_empty()).then_some(0))?;
        Some((chapter, format!("place-{position}")))
    }

    /// A chapter's markup with its fragments in place, and where it starts.
    fn source(&self, index: usize) -> Result<(usize, Vec<u8>)> {
        match &self.layout {
            Layout::Mobi6 { chapters } => {
                let &(start, end) = chapters.get(index).ok_or(Error::NotFound)?;
                Ok((start, self.text[start..end].to_vec()))
            }
            Layout::Kf8 { files, fragments, .. } => {
                let file = files.get(index).ok_or(Error::NotFound)?;
                let mut next = file.start.saturating_add(file.length);
                let mut out = slice(&self.text, file.start, file.length).to_vec();
                for fragment in &fragments[file.fragments.clone()] {
                    let at = fragment.position.saturating_sub(file.start).min(out.len());
                    let part = slice(&self.text, next, fragment.length);
                    out.splice(at..at, part.iter().copied());
                    next = next.saturating_add(fragment.length);
                }
                Ok((file.start, out))
            }
        }
    }

    fn tree(&self, index: usize) -> Result<Element> {
        let (start, source) = self.source(index)?;
        let mut marked = Vec::with_capacity(source.len() + 1024);
        let mut done = 0;
        for &target in self.targets.range(start..start.saturating_add(source.len()).saturating_add(1)) {
            let at = outside_tag(&source, target - start);
            if at > done {
                marked.extend_from_slice(&source[done..at]);
                done = at;
            }
            marked.extend_from_slice(format!("<a id=\"place-{target}\"></a>").as_bytes());
        }
        marked.extend_from_slice(&source[done..]);
        let text = decode(&marked, Some(self.encoding));
        // Already decoded, so an encoding named in the markup is wrong now.
        let text = match text.trim_start().strip_prefix("<?xml").and_then(|t| t.split_once("?>")) {
            Some((_, rest)) => rest,
            None => &text,
        };
        let mut root = xml::parse_html(text.as_bytes());
        if matches!(self.layout, Layout::Mobi6 { .. }) {
            modernize(&mut root);
        }
        Ok(root)
    }

    fn sheets(&mut self, root: &Element) -> Vec<Arc<StyleSheet>> {
        let Layout::Kf8 { flows, sheets, .. } = &mut self.layout else { return Vec::new() };
        let mut out = Vec::new();
        for element in root.find(&|e| e.name == "head").into_iter().flat_map(Element::elements) {
            if element.name == "style" {
                out.push(Arc::new(StyleSheet::parse(&element.raw_text())));
            } else if element.name == "link"
                && let Some(flow) = element.attr("href").and_then(|h| number_after(h, "flow:"))
                && let Some(&(start, end)) = flows.get(flow)
            {
                let sheet = sheets.entry(flow).or_insert_with(|| {
                    Arc::new(StyleSheet::parse(&decode(slice(&self.text, start, end - start), Some(self.encoding))))
                });
                out.push(sheet.clone());
            }
        }
        out
    }

    fn image(&mut self, number: usize) -> Result<Vec<u8>> {
        let index = number.checked_sub(1).and_then(|n| self.images.checked_add(n)).ok_or(Error::NotFound)?;
        self.records.read(index)
    }
}

impl<R: Read + Seek + Send> Adapter for Mobi<R> {
    fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    fn toc(&self) -> &[TocEntry] {
        &self.toc
    }

    fn chapter_count(&self) -> usize {
        Mobi::chapter_count(self)
    }

    fn chapter_weights(&self) -> Vec<u64> {
        match &self.layout {
            Layout::Mobi6 { chapters } => chapters.iter().map(|(start, end)| (end - start) as u64).collect(),
            Layout::Kf8 { files, fragments, .. } => files
                .iter()
                .map(|f| fragments[f.fragments.clone()].iter().fold(f.length as u64, |n, p| n.saturating_add(p.length as u64)))
                .map(|n| n.min(self.text.len() as u64))
                .collect(),
        }
    }

    fn chapter(&mut self, index: usize) -> Result<Chapter> {
        let root = self.tree(index)?;
        let sheets = self.sheets(&root);
        Ok(content::to_chapter(&root, "", &sheets))
    }

    fn resource(&mut self, path: &str) -> Result<Vec<u8>> {
        if let Some(number) = path.strip_prefix("image/") {
            return self.image(number.parse().map_err(|_| Error::NotFound)?);
        }
        if let Some(number) = number_after(path, "embed:") {
            return self.image(number);
        }
        // Covers are often wrapped in a drawing that only holds the image.
        if let Some(flow) = number_after(path, "flow:")
            && let Layout::Kf8 { flows, .. } = &self.layout
            && let Some(&(start, end)) = flows.get(flow)
            && let Some(number) = number_after(&String::from_utf8_lossy(slice(&self.text, start, end - start)), "embed:")
        {
            return self.image(number);
        }
        Err(Error::NotFound)
    }

    fn resolve_link(&self, link: &str) -> Option<(usize, Option<String>)> {
        let position = match &self.layout {
            Layout::Mobi6 { .. } => link.strip_prefix("#place-")?.parse().ok()?,
            Layout::Kf8 { fragments, .. } => place(fragments, parse_place(link.as_bytes())?)?,
        };
        self.locate(position).map(|(chapter, anchor)| (chapter, Some(anchor)))
    }
}

impl<R> Mobi<R> {
    fn chapter_count(&self) -> usize {
        match &self.layout {
            Layout::Mobi6 { chapters } => chapters.len(),
            Layout::Kf8 { files, .. } => files.len(),
        }
    }
}

/// Whether the file holds the newer format, the older one or both.
pub fn is_kf8(source: impl Read + Seek) -> Result<bool> {
    let mut records = Records::open(source)?;
    Ok(Header::read(&mut records, 0)?.version == 8)
}

/// Reads only what a library shows: the metadata and the cover image.
pub fn peek(source: impl Read + Seek, name: &str) -> Result<(Metadata, Option<Vec<u8>>)> {
    let (mut records, header) = open_file(source)?;
    let metadata = read_metadata(&header, name);
    let cover = header.number(201).and_then(|n| records.read(header.first_image.checked_add(n as usize)?).ok());
    Ok((metadata, cover))
}

fn open_file<R: Read + Seek>(source: R) -> Result<(Records<R>, Header)> {
    let mut records = Records::open(source)?;
    let header = Header::read(&mut records, 0)?;
    if header.is_encrypted { Err(Error::Protected) } else { Ok((records, header)) }
}

fn slice(bytes: &[u8], start: usize, length: usize) -> &[u8] {
    let start = start.min(bytes.len());
    &bytes[start..start.saturating_add(length).min(bytes.len())]
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(bytes.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn damaged(what: &str) -> Error {
    Error::Malformed(format!("bad {what}"))
}

/// The container: a Palm database, which is a list of records.
struct Records<R> {
    source: R,
    offsets: Vec<u64>,
}

impl<R: Read + Seek> Records<R> {
    fn open(mut source: R) -> Result<Self> {
        let length = source.seek(SeekFrom::End(0))?;
        source.rewind()?;
        let mut head = [0; 78];
        source.read_exact(&mut head).map_err(|_| damaged("header"))?;
        let mut table = vec![0; usize::from(u16::from_be_bytes([head[76], head[77]])) * 8];
        source.read_exact(&mut table).map_err(|_| damaged("record list"))?;
        let mut offsets: Vec<u64> = table.as_chunks::<8>().0.iter().map(|e| u64::from(u32::from_be_bytes([e[0], e[1], e[2], e[3]]))).collect();
        offsets.push(length);
        Ok(Self { source, offsets })
    }

    fn read(&mut self, index: usize) -> Result<Vec<u8>> {
        let (Some(&start), Some(&end)) = (self.offsets.get(index), self.offsets.get(index.saturating_add(1))) else {
            return Err(Error::NotFound);
        };
        let length = end.checked_sub(start).ok_or_else(|| damaged("record"))?;
        if length > MAX_RECORD {
            return Err(Error::TooLarge);
        }
        self.source.seek(SeekFrom::Start(start))?;
        let mut record = Vec::with_capacity(length as usize);
        self.source.by_ref().take(length).read_to_end(&mut record)?;
        Ok(record)
    }
}

struct Header {
    /// The record it is in. Others are counted from here.
    start: usize,
    compression: u16,
    text_records: usize,
    is_encrypted: bool,
    encoding: &'static str,
    version: u32,
    title: Option<Vec<u8>>,
    /// Absolute.
    first_image: usize,
    huffman: Option<(usize, usize)>,
    trailing: u16,
    contents: Option<usize>,
    flows: Option<(usize, usize)>,
    fragments: Option<usize>,
    skeletons: Option<usize>,
    /// Metadata by type.
    extra: Vec<(u32, Vec<u8>)>,
}

impl Header {
    fn read<R: Read + Seek>(records: &mut Records<R>, start: usize) -> Result<Self> {
        let bytes = records.read(start)?;
        let short = |at| u16_at(&bytes, at).ok_or_else(|| damaged("header"));
        let is_mobi = bytes.get(16..20) == Some(b"MOBI");
        let length = if is_mobi { u32_at(&bytes, 20).unwrap_or(0) as usize } else { 0 };
        // Fields past the end of a shorter header are something else.
        let long = |at: usize| u32_at(&bytes, at).filter(|_| at + 4 <= length.saturating_add(16));
        let record = |at: usize| long(at).filter(|&n| n != NONE && n != 0).and_then(|n| start.checked_add(n as usize));
        let version = long(36).unwrap_or(0);
        let title = long(84)
            .zip(long(88))
            .map(|(at, length)| slice(&bytes, at as usize, length.min(4096) as usize).to_vec())
            .filter(|t| !t.is_empty());
        let has_extra = long(128).is_some_and(|f| f & 0x40 != 0);
        Ok(Self {
            start,
            compression: short(0)?,
            text_records: usize::from(short(8)?),
            is_encrypted: short(12)? != 0,
            encoding: if long(28) == Some(65001) { "utf-8" } else { "windows-1252" },
            version,
            title,
            first_image: long(108).filter(|&n| n != NONE).map_or(usize::MAX, |n| n as usize),
            huffman: record(112).zip(long(116).map(|n| n as usize)),
            trailing: if length >= 228 { u16_at(&bytes, 242).unwrap_or(0) } else { 0 },
            contents: record(244),
            flows: record(192).zip(long(196).map(|n| n as usize)).filter(|_| version == 8),
            fragments: record(248).filter(|_| version == 8),
            skeletons: record(252).filter(|_| version == 8),
            extra: if has_extra { read_extra(&bytes, length.saturating_add(16)) } else { Vec::new() },
        })
    }

    fn extra(&self, kind: u32) -> impl Iterator<Item = &[u8]> {
        self.extra.iter().filter(move |(k, _)| *k == kind).map(|(_, v)| v.as_slice())
    }

    fn number(&self, kind: u32) -> Option<u32> {
        self.extra(kind).next().and_then(|v| u32_at(v, 0)).filter(|&n| n != NONE)
    }

    /// Where the KF8 part starts in a file that holds both formats.
    fn newer_part(&self) -> Option<usize> {
        self.number(121).map(|n| n as usize).filter(|&n| n > 0 && self.version != 8)
    }
}

fn read_extra(bytes: &[u8], at: usize) -> Vec<(u32, Vec<u8>)> {
    let mut out = Vec::new();
    if bytes.get(at..at.saturating_add(4)) != Some(b"EXTH") {
        return out;
    }
    let count = u32_at(bytes, at + 8).unwrap_or(0);
    let mut at = at + 12;
    for _ in 0..count.min(10_000) {
        let (Some(kind), Some(length)) = (u32_at(bytes, at), u32_at(bytes, at + 4)) else { break };
        let Some(value) = (length as usize).checked_sub(8).and_then(|l| bytes.get(at + 8..(at + 8).checked_add(l)?)) else {
            break;
        };
        out.push((kind, value.to_vec()));
        at += length as usize;
    }
    out
}

fn read_metadata(header: &Header, name: &str) -> Metadata {
    let text = |bytes: &[u8]| {
        let text = decode(bytes, Some(header.encoding));
        // Some tools leave entities in the metadata.
        let text = if text.contains('&') { xml::parse_html(format!("<p>{text}</p>").as_bytes()).text() } else { text };
        Some(text.trim().trim_matches('\0').to_owned()).filter(|t| !t.is_empty())
    };
    let first = |kind| header.extra(kind).next().and_then(text);
    let authors: Vec<_> = header.extra(100).filter_map(text).collect();
    Metadata {
        title: first(503)
            .or_else(|| header.title.as_deref().and_then(text))
            .unwrap_or_else(|| title_from_name(name)),
        author_sort: authors.first().map(|a| surname_first(a)).unwrap_or_default(),
        authors,
        language: first(524),
        identifier: first(113).or_else(|| first(104)),
        cover: header.number(201).map(|n| format!("image/{}", u64::from(n) + 1)),
        ..Default::default()
    }
}

// --- Text -----------------------------------------------------------------

fn read_text<R: Read + Seek>(records: &mut Records<R>, header: &Header) -> Result<Vec<u8>> {
    let mut huffman = match (header.compression, header.huffman) {
        (1 | 2, _) => None,
        (17480, Some((at, count))) => Some(Huffman::read(records, at, count)?),
        _ => return Err(Error::Unsupported),
    };
    let mut out = Vec::new();
    for i in 1..=header.text_records {
        let record = records.read(header.start + i)?;
        let data = without_trailing(&record, header.trailing);
        match &mut huffman {
            Some(huffman) => huffman.unpack(data, &mut out, 0)?,
            None if header.compression == 2 => unpack(data, &mut out),
            None => out.extend_from_slice(data),
        }
        if out.len() > MAX_TEXT {
            return Err(Error::TooLarge);
        }
    }
    Ok(out)
}

/// Records may end with data that is not text; each kind has its own size at
/// the very end, written backwards.
fn without_trailing(record: &[u8], flags: u16) -> &[u8] {
    let mut data = record;
    for _ in 0..(flags >> 1).count_ones() {
        let mut size = 0usize;
        for &b in &data[data.len().saturating_sub(4)..] {
            if b & 0x80 != 0 {
                size = 0;
            }
            size = size << 7 | usize::from(b & 0x7f);
        }
        data = &data[..data.len().saturating_sub(size)];
    }
    if flags & 1 != 0 {
        let size = data.last().map_or(0, |b| usize::from(b & 3) + 1);
        data = &data[..data.len().saturating_sub(size)];
    }
    data
}

/// PalmDOC compression. Damaged data gives wrong text, never an error.
fn unpack(data: &[u8], out: &mut Vec<u8>) {
    let start = out.len();
    let mut i = 0;
    while let Some(&b) = data.get(i) {
        i += 1;
        match b {
            1..=8 => {
                out.extend_from_slice(slice(data, i, usize::from(b)));
                i += usize::from(b);
            }
            0x80..=0xBF => {
                let Some(&low) = data.get(i) else { break };
                i += 1;
                let pair = usize::from(b) << 8 | usize::from(low);
                let distance = pair >> 3 & 0x7FF;
                if distance == 0 || distance > out.len() - start {
                    continue;
                }
                for _ in 0..(pair & 7) + 3 {
                    out.push(out[out.len() - distance]);
                }
            }
            0xC0.. => out.extend([b' ', b ^ 0x80]),
            _ => out.push(b),
        }
    }
}

/// HUFF/CDIC compression: codes stand for phrases, which may be compressed
/// themselves.
struct Huffman {
    /// Code length, whether that is final, and the highest code.
    short: Vec<(u32, bool, u64)>,
    /// Lowest and highest code of each length.
    long: Vec<(u64, u64)>,
    phrases: Vec<Phrase>,
}

struct Phrase {
    text: Vec<u8>,
    is_packed: bool,
}

impl Huffman {
    fn read<R: Read + Seek>(records: &mut Records<R>, at: usize, count: usize) -> Result<Self> {
        let table = records.read(at)?;
        let bad = || damaged("compression table");
        if table.get(..4) != Some(b"HUFF") {
            return Err(bad());
        }
        let first = u32_at(&table, 8).ok_or_else(bad)? as usize;
        let second = u32_at(&table, 12).ok_or_else(bad)? as usize;
        let top = |code: u32, length: u32| (u64::from(code) + 1).checked_shl(32 - length).map_or(0, |c| c.wrapping_sub(1));
        let mut short = Vec::with_capacity(256);
        for i in 0..256 {
            let v = u32_at(&table, first.saturating_add(i * 4)).ok_or_else(bad)?;
            let length = v & 0x1f;
            short.push((length, v & 0x80 != 0, top(v >> 8, length)));
        }
        let mut long = vec![(0, 0)];
        for i in 0..32 {
            let low = u32_at(&table, second.saturating_add(i * 8)).ok_or_else(bad)?;
            let high = u32_at(&table, second.saturating_add(i * 8 + 4)).ok_or_else(bad)?;
            let length = i as u32 + 1;
            long.push((u64::from(low) << (32 - length), top(high, length)));
        }
        let mut phrases = Vec::new();
        for i in 1..count.min(4096) {
            let record = records.read(at + i)?;
            if record.get(..4) != Some(b"CDIC") {
                return Err(bad());
            }
            let total = u32_at(&record, 8).ok_or_else(bad)? as usize;
            let bits = u32_at(&record, 12).ok_or_else(bad)?;
            let here = total.saturating_sub(phrases.len()).min(1 << bits.min(16));
            for i in 0..here {
                let at = 16 + usize::from(u16_at(&record, 16 + i * 2).ok_or_else(bad)?);
                let length = u16_at(&record, at).ok_or_else(bad)?;
                phrases.push(Phrase {
                    text: slice(&record, at + 2, usize::from(length & 0x7FFF)).to_vec(),
                    is_packed: length & 0x8000 == 0,
                });
            }
        }
        Ok(Self { short, long, phrases })
    }

    fn unpack(&mut self, data: &[u8], out: &mut Vec<u8>, depth: usize) -> Result<()> {
        if depth > 32 {
            return Err(damaged("compression table"));
        }
        let mut left = data.len() * 8;
        let mut at = 0;
        loop {
            // The next 32 bits, with zeros past the end.
            let window = (0..5).fold(0u64, |w, i| w << 8 | u64::from(*data.get(at / 8 + i).unwrap_or(&0)));
            let code = window >> (8 - at % 8) & 0xFFFF_FFFF;
            let (mut length, is_final, mut top) = self.short[(code >> 24) as usize];
            if !is_final {
                while self.long.get(length as usize).is_some_and(|l| code < l.0) {
                    length += 1;
                }
                top = self.long.get(length as usize).ok_or_else(|| damaged("compressed text"))?.1;
            }
            if length == 0 {
                return Err(damaged("compressed text"));
            }
            if left < length as usize {
                return Ok(());
            }
            left -= length as usize;
            at += length as usize;
            let index = (top.wrapping_sub(code) >> (32 - length)) as usize;
            let Some(phrase) = self.phrases.get_mut(index) else { return Err(damaged("compressed text")) };
            if phrase.is_packed {
                // Unpacked once, then kept. Empty meanwhile, against loops.
                let packed = std::mem::take(&mut phrase.text);
                let mut text = Vec::new();
                self.unpack(&packed, &mut text, depth + 1)?;
                self.phrases[index] = Phrase { text, is_packed: false };
            }
            out.extend_from_slice(&self.phrases[index].text);
            if out.len() > MAX_TEXT {
                return Err(Error::TooLarge);
            }
        }
    }
}

// --- Indexes --------------------------------------------------------------

#[derive(Default)]
struct IndexData {
    entries: Vec<IndexEntry>,
    /// Records with the strings that entries refer to.
    strings: Vec<Vec<u8>>,
}

struct IndexEntry {
    name: String,
    tags: Vec<(u8, Vec<u32>)>,
}

impl IndexEntry {
    fn value(&self, tag: u8, index: usize) -> Option<u32> {
        self.tags.iter().find(|(t, _)| *t == tag)?.1.get(index).copied()
    }
}

impl IndexData {
    fn string(&self, offset: u32, encoding: &str) -> Option<String> {
        let record = self.strings.get((offset >> 16) as usize)?;
        let mut at = (offset & 0xFFFF) as usize;
        let length = variable(record, &mut at)? as usize;
        Some(decode(slice(record, at, length), Some(encoding)))
    }
}

/// A number in groups of seven bits; the last one is marked.
fn variable(bytes: &[u8], at: &mut usize) -> Option<u32> {
    let mut value = 0u32;
    for _ in 0..5 {
        let b = *bytes.get(*at)?;
        *at += 1;
        value = value << 7 | u32::from(b & 0x7f);
        if b & 0x80 != 0 {
            break;
        }
    }
    Some(value)
}

fn read_index<R: Read + Seek>(records: &mut Records<R>, at: usize) -> Result<IndexData> {
    const MAX_ENTRIES: usize = 1_000_000;
    let bad = || damaged("index");
    let head = records.read(at)?;
    if head.get(..4) != Some(b"INDX") {
        return Err(bad());
    }
    let tags_at = u32_at(&head, 4).ok_or_else(bad)? as usize;
    let count = u32_at(&head, 24).ok_or_else(bad)? as usize;
    let strings = u32_at(&head, 52).ok_or_else(bad)? as usize;
    if slice(&head, tags_at, 4) != b"TAGX" {
        return Err(bad());
    }
    let tags_length = u32_at(&head, tags_at + 4).ok_or_else(bad)? as usize;
    let control_bytes = u32_at(&head, tags_at + 8).ok_or_else(bad)? as usize;
    let tags = slice(&head, tags_at + 12, tags_length.saturating_sub(12)).as_chunks::<4>().0.to_vec();

    let mut out = IndexData::default();
    for i in 1..=count.min(records.offsets.len()) {
        let record = records.read(at + i)?;
        if record.get(..4) != Some(b"INDX") {
            return Err(bad());
        }
        let offsets_at = u32_at(&record, 20).ok_or_else(bad)? as usize;
        let entries = u32_at(&record, 24).ok_or_else(bad)? as usize;
        for j in 0..entries.min(record.len()) {
            let Some(start) = u16_at(&record, offsets_at.saturating_add(4 + j * 2)) else { break };
            let start = usize::from(start);
            let end = u16_at(&record, offsets_at.saturating_add(6 + j * 2)).filter(|_| j + 1 < entries);
            let entry = record.get(start..end.map_or(offsets_at, usize::from)).ok_or_else(bad)?;
            let Some((&length, rest)) = entry.split_first() else { continue };
            let name = String::from_utf8_lossy(slice(rest, 0, usize::from(length))).into_owned();
            let values = rest.get(usize::from(length)..).unwrap_or_default();
            out.entries.push(IndexEntry { name, tags: read_tags(values, control_bytes, &tags) });
            if out.entries.len() > MAX_ENTRIES {
                return Err(Error::TooLarge);
            }
        }
    }
    for i in 0..strings.min(records.offsets.len()) {
        match records.read(at + count + 1 + i) {
            Ok(record) => out.strings.push(record),
            Err(_) => break,
        }
    }
    Ok(out)
}

fn read_tags(entry: &[u8], control_bytes: usize, table: &[[u8; 4]]) -> Vec<(u8, Vec<u32>)> {
    enum Amount {
        Values(usize),
        Bytes(usize),
    }
    let mut at = control_bytes;
    let mut control = 0;
    let mut present = Vec::new();
    for &[tag, per_entry, mask, is_end] in table {
        if is_end == 1 {
            control += 1;
            continue;
        }
        let value = entry.get(control).copied().unwrap_or(0) & mask;
        if value == 0 {
            continue;
        }
        let amount = if value == mask && mask.count_ones() > 1 {
            let Some(bytes) = variable(entry, &mut at) else { return Vec::new() };
            Amount::Bytes(bytes as usize)
        } else {
            Amount::Values(usize::from(value >> mask.trailing_zeros()) * usize::from(per_entry))
        };
        present.push((tag, amount));
    }
    let mut out = Vec::new();
    for (tag, amount) in present {
        let mut values = Vec::new();
        let end = match amount {
            Amount::Bytes(bytes) => at.saturating_add(bytes),
            Amount::Values(_) => usize::MAX,
        };
        let count = match amount {
            Amount::Values(count) => count,
            Amount::Bytes(_) => usize::MAX,
        };
        while at < end && values.len() < count {
            match variable(entry, &mut at) {
                Some(value) => values.push(value),
                None => break,
            }
        }
        out.push((tag, values));
    }
    out
}

struct ContentsEntry {
    title: String,
    depth: u32,
    /// Offset in the text, in MOBI 6.
    position: Option<usize>,
    /// Fragment and offset in it, in KF8.
    place: Option<(usize, usize)>,
}

/// The table of contents. Entries are stored level by level, so they have to
/// be put under their parents.
fn read_contents<R: Read + Seek>(records: &mut Records<R>, at: usize, encoding: &str) -> Result<Vec<ContentsEntry>> {
    let index = read_index(records, at)?;
    let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut roots = Vec::new();
    for (i, entry) in index.entries.iter().enumerate() {
        match entry.value(21, 0).map(|p| p as usize).filter(|&p| p < index.entries.len() && p != i) {
            Some(parent) => children.entry(parent).or_default().push(i),
            None => roots.push(i),
        }
    }
    let mut out = Vec::new();
    let mut open: Vec<(usize, u32)> = roots.into_iter().rev().map(|i| (i, 0)).collect();
    // Every entry has one parent, so each is visited at most once.
    while let Some((i, depth)) = open.pop() {
        let entry = &index.entries[i];
        out.push(ContentsEntry {
            title: entry.value(3, 0).and_then(|o| index.string(o, encoding)).unwrap_or_default().trim().to_owned(),
            depth,
            position: entry.value(1, 0).map(|p| p as usize),
            place: entry.value(6, 0).zip(entry.value(6, 1)).map(|(f, o)| (f as usize, o as usize)),
        });
        open.extend(children.remove(&i).into_iter().flatten().rev().map(|c| (c, depth + 1)));
    }
    Ok(out)
}

fn read_flows(record: &[u8], count: usize, length: usize) -> Vec<(usize, usize)> {
    let start = u32_at(record, 4).unwrap_or(12) as usize;
    (0..count.min(record.len() / 8))
        .map_while(|i| {
            let at = start.checked_add(i * 8)?;
            Some((u32_at(record, at)? as usize, u32_at(record, at + 4)? as usize))
        })
        .map(|(start, end)| (start.min(length), end.clamp(start.min(length), length)))
        .collect()
}

// --- Links ----------------------------------------------------------------

/// Kindle writes numbers in base 32.
fn base32(digits: &[u8]) -> Option<usize> {
    let mut value = 0usize;
    for d in digits.iter().take_while(|d| d.is_ascii_alphanumeric()) {
        value = value.checked_mul(32)?.checked_add((*d as char).to_digit(32)? as usize)?;
    }
    Some(value)
}

fn number_after(text: &str, key: &str) -> Option<usize> {
    let at = text.find(key)? + key.len();
    base32(&text.as_bytes()[at..])
}

/// `...pos:fid:0001:off:000000000A` is ten bytes into the second fragment.
fn parse_place(link: &[u8]) -> Option<(usize, usize)> {
    let after = |key: &[u8]| memchr::memmem::find(link, key).and_then(|i| base32(&link[i + key.len()..]));
    Some((after(b"fid:")?, after(b"off:")?))
}

fn place(fragments: &[Fragment], (fragment, offset): (usize, usize)) -> Option<usize> {
    fragments.get(fragment)?.position.checked_add(offset)
}

/// Moves a position that is inside a tag or a character behind it.
fn outside_tag(source: &[u8], at: usize) -> usize {
    let at = at.min(source.len());
    let before = source[..at].iter().rposition(|b| matches!(b, b'<' | b'>'));
    if before.is_some_and(|i| source[i] == b'<') {
        return source[at..].iter().position(|b| *b == b'>').map_or(at, |i| at + i + 1);
    }
    (at..source.len()).find(|&i| source[i] & 0xC0 != 0x80).unwrap_or(source.len())
}

// --- MOBI 6 markup --------------------------------------------------------

fn push_piece(text: &[u8], start: usize, end: usize, out: &mut Vec<(usize, usize)>) {
    let piece = &text[start..end];
    let has_image = memchr::memmem::find(piece, b"<img").is_some();
    let mut is_tag = false;
    let has_text = piece.iter().any(|b| {
        match b {
            b'<' => is_tag = true,
            b'>' => {
                is_tag = false;
                return false;
            }
            _ => {}
        }
        !is_tag && !b.is_ascii_whitespace()
    });
    if has_image || has_text {
        out.push((start, end));
    }
}

/// Gives MOBI's own attributes the form that EPUB books use.
fn modernize(element: &mut Element) {
    if let Some(position) = element.attr("filepos").and_then(|p| p.trim().parse::<usize>().ok()) {
        element.set_attr("href", format!("#place-{position}"));
    }
    if element.name == "img"
        && let Some(number) = element.attr("recindex").and_then(|n| n.trim().parse::<usize>().ok())
    {
        element.set_attr("src", format!("image/{number}"));
    }
    if matches!(element.name.as_str(), "p" | "div" | "blockquote" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6") {
        let mut style = element.attr("style").unwrap_or_default().to_owned();
        for (attribute, property) in [("width", "text-indent"), ("height", "margin-top")] {
            if let Some(value) = element.attr(attribute) {
                // A bare number means pixels.
                let unit = if value.ends_with(|c: char| c.is_ascii_digit()) { "px" } else { "" };
                style = format!("{property}:{value}{unit};{style}");
            }
        }
        if !style.is_empty() {
            element.set_attr("style", style);
        }
    }
    if element.name == "font" {
        let scale = match element.attr("size").map(str::trim) {
            Some("1" | "-2") => Some("0.7em"),
            Some("2" | "-1") => Some("0.83em"),
            Some("4" | "+1") => Some("1.2em"),
            Some("5" | "+2") => Some("1.5em"),
            Some("6" | "7" | "+3" | "+4") => Some("1.8em"),
            _ => None,
        };
        if let Some(scale) = scale {
            element.set_attr("style", format!("font-size:{scale}"));
        }
    }
    for node in &mut element.children {
        if let Node::Element(e) = node {
            modernize(e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn palm(records: &[Vec<u8>]) -> Cursor<Vec<u8>> {
        let mut out = vec![0; 76];
        out[60..68].copy_from_slice(b"BOOKMOBI");
        out.extend((records.len() as u16).to_be_bytes());
        let mut at = out.len() + records.len() * 8;
        for record in records {
            out.extend((at as u32).to_be_bytes());
            out.extend([0; 4]);
            at += record.len();
        }
        out.extend(records.concat());
        Cursor::new(out)
    }

    /// The first record of a MOBI 6 file with one text record.
    fn header(compression: u16, encryption: u16, huffman: Option<(u32, u32)>) -> Vec<u8> {
        let mut out = vec![0; 16 + 232];
        let mut put = |at: usize, bytes: &[u8]| out[at..at + bytes.len()].copy_from_slice(bytes);
        put(0, &compression.to_be_bytes());
        put(8, &1u16.to_be_bytes());
        put(12, &encryption.to_be_bytes());
        put(16, b"MOBI");
        put(20, &232u32.to_be_bytes());
        put(28, &65001u32.to_be_bytes());
        put(36, &6u32.to_be_bytes());
        put(84, &248u32.to_be_bytes());
        put(88, &5u32.to_be_bytes());
        put(108, &2u32.to_be_bytes());
        put(244, &NONE.to_be_bytes());
        if let Some((at, count)) = huffman {
            put(112, &at.to_be_bytes());
            put(116, &count.to_be_bytes());
        }
        out.extend(b"Title");
        out
    }

    #[test]
    fn reads_an_old_book() {
        let mut text = b"<html><body><p>One <a filepos=0000000080>go</a></p><mbp:pagebreak/>".to_vec();
        text.resize(80, b' ');
        text.extend(b"<h1>Two</h1><img recindex=\"00001\"></body></html>");
        let mut book = Mobi::open(palm(&[header(1, 0, None), text, b"picture".to_vec()]), "x.mobi").unwrap();
        assert_eq!((book.metadata().title.as_str(), Adapter::chapter_count(&book)), ("Title", 2));
        assert_eq!(book.chapter(0).unwrap().text().trim(), "One go");
        assert!(book.chapter(1).unwrap().text().contains("Two"));
        assert_eq!(book.resolve_link("#place-80").unwrap().0, 1);
        assert_eq!(book.resource("image/1").unwrap(), b"picture");
        assert!(matches!(book.resource("image/9"), Err(Error::NotFound)));
        assert!(matches!(Mobi::open(palm(&[header(1, 2, None), vec![]]), "x.mobi"), Err(Error::Protected)));
        assert!(matches!(Mobi::open(palm(&[header(9, 0, None), vec![]]), "x.mobi"), Err(Error::Unsupported)));
    }

    #[test]
    fn unpacks_palmdoc() {
        let mut out = Vec::new();
        // Plain letters, a copy of them, a space with a letter, and raw bytes.
        unpack(&[b'a', b'b', b'c', 0x80, 3 << 3 | 1, 0xC0 | b'x' & 0x7F, 2, 0xC3, 0xA9], &mut out);
        assert_eq!(out, "abcabca x\u{e9}".as_bytes());
        // Copies from before the start are ignored.
        unpack(&[0xBF, 0xFF, b'z'], &mut out);
        assert!(out.ends_with(b"z"));
    }

    /// Every code is 8 bits long, and the highest one stands for phrase 0.
    fn tables(phrases: &[(&[u8], bool)]) -> [Vec<u8>; 2] {
        let mut huff = b"HUFF\0\0\0\x18".to_vec();
        huff.extend(24u32.to_be_bytes());
        huff.extend((24u32 + 1024).to_be_bytes());
        huff.extend([0; 8]);
        for _ in 0..256 {
            huff.extend((255u32 << 8 | 0x80 | 8).to_be_bytes());
        }
        huff.extend([0; 256]);
        let mut cdic = b"CDIC\0\0\0\x10".to_vec();
        cdic.extend((phrases.len() as u32).to_be_bytes());
        cdic.extend(8u32.to_be_bytes());
        let mut body = Vec::new();
        for (text, is_packed) in phrases {
            cdic.extend(((phrases.len() * 2 + body.len()) as u16).to_be_bytes());
            body.extend((text.len() as u16 | if *is_packed { 0 } else { 0x8000 }).to_be_bytes());
            body.extend(*text);
        }
        cdic.extend(body);
        [huff, cdic]
    }

    #[test]
    fn unpacks_phrases() {
        let open = |phrases: &[(&[u8], bool)], text: &[u8]| {
            let [huff, cdic] = tables(phrases);
            Mobi::open(palm(&[header(17480, 0, Some((2, 2))), text.to_vec(), huff, cdic]), "x.mobi")
        };
        // Phrase 2 is made of the other two.
        let mut book = open(&[(b"<p>Hello ", false), (b"again</p>", false), (&[255, 254], true)], &[253, 253, 255]).unwrap();
        assert_eq!(book.text, b"<p>Hello again</p><p>Hello again</p><p>Hello ");
        assert!(book.chapter(0).unwrap().text().starts_with("Hello again\nHello again"));
        // A phrase that contains itself, and a code without a phrase.
        assert!(open(&[(b"<p>a</p>", false), (&[254, 254], true)], &[255, 254]).is_ok());
        assert!(matches!(open(&[(b"a", false)], &[0]), Err(Error::Malformed(_))));
    }
}
