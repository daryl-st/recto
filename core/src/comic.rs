//! Comics: archives of images, one for each page.

use crate::epub::{surname_first, title_from_name};
use crate::model::*;
use crate::pages::*;
use crate::xml::{self, Element};
use crate::{Adapter, Error, Result};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::io::{Read, Seek};

const MAX_PAGE: u64 = 64 * 1024 * 1024;
const MAX_PAGES: usize = 20_000;

/// The archive formats, reduced to what a comic needs.
trait Archive: Send {
    /// Every file, with the number to read it by.
    fn names(&self) -> Vec<(String, usize)>;

    fn read(&mut self, index: usize) -> Result<Vec<u8>>;
}

impl<R: Read + Seek + Send> Archive for zip::ZipArchive<R> {
    fn names(&self) -> Vec<(String, usize)> {
        (0..self.len()).filter_map(|i| Some((self.name_for_index(i)?.ok()?.into_owned(), i))).collect()
    }

    fn read(&mut self, index: usize) -> Result<Vec<u8>> {
        let entry = self.by_index(index)?;
        let mut bytes = Vec::with_capacity(entry.size().min(4 * 1024 * 1024) as usize);
        entry.take(MAX_PAGE + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_PAGE { Err(Error::TooLarge) } else { Ok(bytes) }
    }
}

impl<R: Read + Seek + Send> Archive for rar_reader::Archive<R> {
    fn names(&self) -> Vec<(String, usize)> {
        let files = self.entries().iter().enumerate().filter(|(_, e)| e.is_file());
        files.map(|(i, e)| (e.name.clone(), i)).collect()
    }

    fn read(&mut self, index: usize) -> Result<Vec<u8>> {
        Ok(self.extract_to_vec(index)?)
    }
}

impl From<rar_reader::Error> for Error {
    fn from(e: rar_reader::Error) -> Self {
        use rar_reader::{Error as Rar, Unsupported};
        match e {
            Rar::Io(e) | Rar::Output(e) => Error::Io(e),
            Rar::Unsupported(Unsupported::EncryptedData | Unsupported::EncryptedHeaders) => Error::Password,
            Rar::Unsupported(_) | Rar::NotRar | Rar::NotFirstVolume => Error::Unsupported,
            Rar::Limit(_) => Error::TooLarge,
            e => Error::Malformed(e.to_string()),
        }
    }
}

fn open_archive(mut source: impl Read + Seek + Send + 'static) -> Result<Box<dyn Archive>> {
    let mut magic = [0; 4];
    source.read_exact(&mut magic)?;
    source.rewind()?;
    if &magic == b"PK\x03\x04" {
        return Ok(Box::new(zip::ZipArchive::new(source)?));
    }
    let mut limits = rar_reader::Limits::default();
    limits.max_memory = 128 << 20;
    limits.max_entry_size = MAX_PAGE;
    // Pages are read again and again, so a total makes no sense.
    limits.max_total_size = u64::MAX;
    Ok(Box::new(rar_reader::Archive::with_limits(source, limits)?))
}

pub struct Comic {
    archive: Box<dyn Archive>,
    metadata: Metadata,
    toc: Vec<TocEntry>,
    pages: Vec<(String, usize)>,
    is_right_to_left: bool,
    sizes: HashMap<usize, PageSize>,
    /// The page read last, as its size and its image are asked for separately.
    last: Option<(usize, Vec<u8>)>,
}

impl Comic {
    pub fn open(source: impl Read + Seek + Send + 'static, name: &str) -> Result<Self> {
        let mut archive = open_archive(source)?;
        let files = archive.names();
        let pages = find_pages(&files);
        if pages.is_empty() {
            return Err(Error::Unsupported);
        }
        let info = read_info(&mut *archive, &files);
        let metadata = read_metadata(info.as_ref(), &pages, name);
        let is_right_to_left = info
            .as_ref()
            .and_then(|i| i.child("manga"))
            .is_some_and(|m| m.text().eq_ignore_ascii_case("YesAndRightToLeft"));
        let toc = info.as_ref().map(|i| marked_pages(i, pages.len())).filter(|t| !t.is_empty());
        let toc = toc.unwrap_or_else(|| folders(&pages));
        // A first page that cannot be read at all means that none can.
        if let Err(e @ (Error::Password | Error::Unsupported)) = archive.read(pages[0].1) {
            return Err(e);
        }
        Ok(Self { archive, metadata, toc, pages, is_right_to_left, sizes: HashMap::new(), last: None })
    }

    fn read(&mut self, page: usize) -> Result<&[u8]> {
        let index = self.pages.get(page).ok_or(Error::NotFound)?.1;
        if self.last.as_ref().is_none_or(|(p, _)| *p != page) {
            self.last = None;
            self.last = Some((page, self.archive.read(index)?));
        }
        Ok(&self.last.as_ref().expect("just read").1)
    }
}

impl Adapter for Comic {
    fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    fn toc(&self) -> &[TocEntry] {
        &self.toc
    }

    fn chapter_count(&self) -> usize {
        self.pages.len()
    }

    fn chapter_weights(&self) -> Vec<u64> {
        vec![1; self.pages.len()]
    }

    /// Comics have no text.
    fn chapter(&mut self, index: usize) -> Result<Chapter> {
        self.pages.get(index).map(|_| Chapter::default()).ok_or(Error::NotFound)
    }

    fn resource(&mut self, path: &str) -> Result<Vec<u8>> {
        let page = self.pages.iter().position(|(name, _)| name == path).ok_or(Error::NotFound)?;
        self.read(page)?;
        // The image is needed once; keeping it here as well wastes memory.
        Ok(self.last.take().expect("just read").1)
    }

    fn pages(&mut self) -> Option<&mut dyn Pages> {
        Some(self)
    }
}

impl Pages for Comic {
    fn is_right_to_left(&self) -> bool {
        self.is_right_to_left
    }

    fn size(&mut self, page: usize) -> Result<PageSize> {
        if let Some(size) = self.sizes.get(&page) {
            return Ok(*size);
        }
        let size = image_size(self.read(page)?).ok_or_else(|| Error::Malformed("not an image".into()))?;
        self.sizes.insert(page, size);
        Ok(size)
    }

    fn content(&self, page: usize) -> PageContent {
        PageContent::Image(self.pages.get(page).map(|p| p.0.clone()).unwrap_or_default())
    }
}

/// Reads only what a library shows: the metadata and the first page.
pub fn peek(source: impl Read + Seek + Send + 'static, name: &str) -> Result<(Metadata, Option<Vec<u8>>)> {
    let mut archive = open_archive(source)?;
    let files = archive.names();
    let pages = find_pages(&files);
    if pages.is_empty() {
        return Err(Error::Unsupported);
    }
    let info = read_info(&mut *archive, &files);
    let metadata = read_metadata(info.as_ref(), &pages, name);
    let cover = metadata.cover.as_ref().and_then(|c| pages.iter().find(|p| p.0 == *c));
    match archive.read(cover.unwrap_or(&pages[0]).1) {
        Err(e @ (Error::Password | Error::Unsupported)) => Err(e),
        cover => Ok((metadata, cover.ok())),
    }
}

pub fn is_image(name: &str) -> bool {
    let file = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let is_hidden = file.starts_with('.') || name.starts_with("__MACOSX");
    let extension = file.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    !is_hidden && matches!(extension.as_str(), "jpg" | "jpeg" | "jpe" | "png" | "webp" | "gif" | "avif")
}

fn find_pages(files: &[(String, usize)]) -> Vec<(String, usize)> {
    let mut pages: Vec<_> = files.iter().filter(|(name, _)| is_image(name)).take(MAX_PAGES).cloned().collect();
    pages.sort_by(|a, b| natural(&a.0, &b.0).then_with(|| a.1.cmp(&b.1)));
    pages
}

/// Compares names as a person would: folder by folder, and "2" before "10".
fn natural(a: &str, b: &str) -> Ordering {
    fn parts(path: &str) -> (Vec<&str>, &str) {
        let mut folders: Vec<_> = path.split(['/', '\\']).collect();
        let file = folders.pop().unwrap_or_default();
        (folders, file)
    }
    let ((folders_a, file_a), (folders_b, file_b)) = (parts(a), parts(b));
    for (a, b) in folders_a.iter().zip(&folders_b) {
        let order = natural_name(a, b);
        if order != Ordering::Equal {
            return order;
        }
    }
    folders_a.len().cmp(&folders_b.len()).then_with(|| natural_name(file_a, file_b))
}

fn natural_name(a: &str, b: &str) -> Ordering {
    fn number(text: &str) -> (&str, &str) {
        let end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
        (text[..end].trim_start_matches('0'), &text[end..])
    }
    // Without extensions, so that "1.jpg" comes before "1a.jpg".
    let stem = |name| str::rsplit_once(name, '.').map_or(name, |(stem, _)| stem);
    let (mut a, mut b) = (stem(a), stem(b));
    loop {
        match (a.chars().next(), b.chars().next()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let ((digits_a, rest_a), (digits_b, rest_b)) = (number(a), number(b));
                let order = digits_a.len().cmp(&digits_b.len()).then_with(|| digits_a.cmp(digits_b));
                if order != Ordering::Equal {
                    return order;
                }
                (a, b) = (rest_a, rest_b);
            }
            (Some(x), Some(y)) => {
                let order = x.to_lowercase().cmp(y.to_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                (a, b) = (&a[x.len_utf8()..], &b[y.len_utf8()..]);
            }
        }
    }
}

/// ComicInfo.xml, which most comic managers write.
fn read_info(archive: &mut dyn Archive, files: &[(String, usize)]) -> Option<Element> {
    let is_info = |name: &str| name.rsplit(['/', '\\']).next().is_some_and(|n| n.eq_ignore_ascii_case("ComicInfo.xml"));
    let (_, index) = files.iter().find(|(name, _)| is_info(name))?;
    xml::parse(&archive.read(*index).ok()?).ok().filter(|root| root.name == "comicinfo")
}

fn read_metadata(info: Option<&Element>, pages: &[(String, usize)], name: &str) -> Metadata {
    let text = |tag: &str| info.and_then(|i| i.child(tag)).map(Element::text).filter(|t| !t.is_empty());
    let (series, number) = (text("series"), text("number"));
    let in_series = series.as_ref().map(|s| number.as_ref().map_or(s.clone(), |n| format!("{s} #{n}")));
    let authors: Vec<_> = text("writer")
        .or_else(|| text("penciller"))
        .iter()
        .flat_map(|w| w.split(','))
        .map(|w| w.trim().to_owned())
        .filter(|w| !w.is_empty())
        .collect();
    let marked = info.and_then(|i| i.find(&|e| e.name == "page" && e.attr("type") == Some("FrontCover")));
    let front = marked.and_then(|p| p.attr("image")?.parse::<usize>().ok()).and_then(|i| pages.get(i));
    Metadata {
        title: match (in_series, text("title")) {
            (Some(series), Some(title)) => format!("{series}: {title}"),
            (Some(title), None) | (None, Some(title)) => title,
            (None, None) => title_from_name(name),
        },
        author_sort: authors.first().map(|a| surname_first(a)).unwrap_or_default(),
        authors,
        series_index: number.and_then(|n| n.parse().ok()).filter(|n: &f32| n.is_finite() && series.is_some()),
        series,
        language: text("languageiso"),
        identifier: None,
        cover: front.or(pages.first()).map(|p| p.0.clone()),
    }
}

fn marked_pages(info: &Element, count: usize) -> Vec<TocEntry> {
    let pages = info.child("pages").into_iter().flat_map(Element::elements);
    pages
        .filter_map(|page| {
            let title = page.attr("bookmark").map(str::trim).filter(|t| !t.is_empty())?;
            let chapter = page.attr("image")?.parse().ok().filter(|&c| c < count)?;
            Some(TocEntry { title: title.to_owned(), depth: 0, chapter, anchor: None })
        })
        .collect()
}

/// Collections have a folder for each issue.
fn folders(pages: &[(String, usize)]) -> Vec<TocEntry> {
    let mut toc: Vec<TocEntry> = Vec::new();
    let mut last = None;
    for (i, (name, _)) in pages.iter().enumerate() {
        let folder = name.rsplit_once(['/', '\\']).map_or("", |(folder, _)| folder);
        if last != Some(folder) {
            last = Some(folder);
            let title = folder.rsplit(['/', '\\']).next().unwrap_or_default().replace('_', " ");
            toc.push(TocEntry { title, depth: 0, chapter: i, anchor: None });
        }
    }
    toc.retain(|t| !t.title.is_empty());
    if toc.len() > 1 { toc } else { Vec::new() }
}

/// Reads the size from the start of an image, without decoding it.
fn image_size(bytes: &[u8]) -> Option<PageSize> {
    let be4 = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    let le = |at: usize| Some(u32::from(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?)));
    let le3 = |at: usize| Some(le(at)? | u32::from(*bytes.get(at + 2)?) << 16);
    let (width, height) = if bytes.starts_with(b"\xFF\xD8") {
        jpeg_size(bytes)?
    } else if bytes.starts_with(b"\x89PNG") {
        (be4(16)?, be4(20)?)
    } else if bytes.starts_with(b"GIF8") {
        (le(6)?, le(8)?)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        match bytes.get(12..16)? {
            b"VP8 " => (le(26)? & 0x3FFF, le(28)? & 0x3FFF),
            b"VP8L" => {
                let bits = u32::from_le_bytes(bytes.get(21..25)?.try_into().ok()?);
                ((bits & 0x3FFF) + 1, (bits >> 14 & 0x3FFF) + 1)
            }
            b"VP8X" => (le3(24)? + 1, le3(27)? + 1),
            _ => return None,
        }
    } else if bytes.get(4..8) == Some(b"ftyp") {
        let at = memchr::memmem::find(&bytes[..bytes.len().min(64 * 1024)], b"ispe")?;
        (be4(at + 8)?, be4(at + 12)?)
    } else {
        return None;
    };
    (width > 0 && height > 0).then_some(PageSize { width: width as f32, height: height as f32 })
}

fn jpeg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let be = |at: usize| Some(u32::from(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?)));
    let mut at = 2;
    loop {
        while *bytes.get(at)? != 0xFF {
            at += 1;
        }
        while *bytes.get(at)? == 0xFF {
            at += 1;
        }
        match bytes[at] {
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => return Some((be(at + 6)?, be(at + 4)?)),
            0x01 | 0xD0..=0xD8 => at += 1,
            0xD9 | 0xDA => return None,
            _ => at += 1 + be(at + 1)? as usize,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    fn png(width: u32, height: u32) -> Vec<u8> {
        [&b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"[..], &width.to_be_bytes(), &height.to_be_bytes(), &[8, 2, 0, 0, 0]].concat()
    }

    fn zip(files: &[(&str, Vec<u8>)]) -> Cursor<Vec<u8>> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in files {
            writer.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            writer.write_all(content).unwrap();
        }
        Cursor::new(writer.finish().unwrap().into_inner())
    }

    #[test]
    fn orders_pages_naturally() {
        let mut names = ["b/1.jpg", "a/10.jpg", "a/9.jpg", "a/9a.jpg", "cover.jpg", "a/P010.jpg", "a/p9.jpg", "a 2/1.jpg", "a 10/1.jpg"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["cover.jpg", "a/9.jpg", "a/9a.jpg", "a/10.jpg", "a/p9.jpg", "a/P010.jpg", "a 2/1.jpg", "a 10/1.jpg", "b/1.jpg"]);
    }

    #[test]
    fn reads_pages_and_metadata() {
        let info = br#"<?xml version="1.0"?><ComicInfo><Title>Start</Title><Series>Hero</Series><Number>3</Number><Writer>Ann Author, Bo</Writer>
            <Manga>YesAndRightToLeft</Manga><Pages><Page Image="1" Bookmark="Part 1"/><Page Image="9" Bookmark="None"/></Pages></ComicInfo>"#;
        let files = [("10.png", png(3, 4)), ("2.png", png(1, 2)), ("__MACOSX/._2.png", vec![1]), ("ComicInfo.xml", info.to_vec()), ("broken.jpg", vec![0; 9])];
        let mut comic = Comic::open(zip(&files), "x.cbz").unwrap();
        assert_eq!(comic.metadata.title, "Hero #3: Start");
        assert_eq!((comic.metadata.author_sort.as_str(), comic.metadata.series_index), ("Author, Ann", Some(3.0)));
        assert_eq!((comic.chapter_count(), comic.is_right_to_left()), (3, true));
        assert_eq!(comic.size(0).unwrap(), PageSize { width: 1.0, height: 2.0 });
        assert_eq!(comic.content(1), PageContent::Image("10.png".into()));
        assert_eq!(comic.resource("10.png").unwrap(), png(3, 4));
        assert!(matches!(comic.size(2), Err(Error::Malformed(_))));
        assert!(matches!(comic.size(3), Err(Error::NotFound)));
        assert_eq!(comic.toc, [TocEntry { title: "Part 1".into(), depth: 0, chapter: 1, anchor: None }]);
        let (metadata, cover) = peek(zip(&files), "x.cbz").unwrap();
        assert_eq!((metadata.title.as_str(), cover), ("Hero #3: Start", Some(png(1, 2))));
        assert!(matches!(Comic::open(zip(&[("a.doc", vec![1])]), "x"), Err(Error::Unsupported)));
    }

    #[test]
    fn folders_become_contents() {
        let files = [("b_2/1.png", png(1, 1)), ("a 1/1.png", png(1, 1)), ("a 1/2.png", png(1, 1))];
        let comic = Comic::open(zip(&files), "x.cbz").unwrap();
        let toc: Vec<_> = comic.toc.iter().map(|t| (t.title.as_str(), t.chapter)).collect();
        assert_eq!(toc, [("a 1", 0), ("b 2", 2)]);
        assert!(Comic::open(zip(&files[1..]), "x.cbz").unwrap().toc.is_empty());
    }

    /// A RAR 4 archive with stored files. `flags` goes on every file.
    fn rar(files: &[(&str, Vec<u8>)], flags: u16) -> Cursor<Vec<u8>> {
        fn header(kind: u8, flags: u16, body: &[u8]) -> Vec<u8> {
            let mut out = vec![kind];
            out.extend(flags.to_le_bytes());
            out.extend((body.len() as u16 + 7).to_le_bytes());
            out.extend(body);
            let sum = crc32(&out) as u16;
            [&sum.to_le_bytes()[..], &out].concat()
        }
        fn crc32(bytes: &[u8]) -> u32 {
            !bytes.iter().fold(!0u32, |crc, b| (0..8).fold(crc ^ u32::from(*b), |c, _| c >> 1 ^ (0xEDB8_8320 & 0u32.wrapping_sub(c & 1))))
        }
        let mut out = b"Rar!\x1a\x07\0".to_vec();
        out.extend(header(0x73, 0, &[0; 6]));
        for (name, data) in files {
            let size = (data.len() as u32).to_le_bytes();
            let mut body = [&size[..], &size, &[3], &crc32(data).to_le_bytes(), &[0, 0, 0x21, 0x50, 20, 0x30]].concat();
            body.extend((name.len() as u16).to_le_bytes());
            body.extend(0o100644u32.to_le_bytes());
            body.extend(name.as_bytes());
            out.extend(header(0x74, 0x8000 | flags, &body));
            out.extend(data);
        }
        out.extend(header(0x7b, 0x4000, &[]));
        Cursor::new(out)
    }

    #[test]
    fn reads_rar() {
        let files = [("10.png", png(3, 4)), ("2.png", png(1, 2)), ("notes.txt", vec![1])];
        let mut comic = Comic::open(rar(&files, 0), "Old Comic.cbr").unwrap();
        assert_eq!((comic.metadata.title.as_str(), comic.chapter_count()), ("Old Comic", 2));
        assert_eq!(comic.resource("2.png").unwrap(), png(1, 2));
        assert_eq!(comic.size(1).unwrap(), PageSize { width: 3.0, height: 4.0 });
        // In any order, and again.
        assert_eq!(comic.resource("2.png").unwrap(), png(1, 2));
        assert!(matches!(Comic::open(rar(&files, 4), "x.cbr"), Err(Error::Password)));
        let whole = rar(&files, 0).into_inner();
        assert!(Comic::open(Cursor::new(whole[..60].to_vec()), "x.cbr").is_err());
    }

    #[test]
    fn reads_image_sizes() {
        let size = |bytes: &[u8]| image_size(bytes).map(|s| (s.width, s.height));
        assert_eq!(size(b"\xFF\xD8\xFF\xE0\0\x04ab\xFF\xFF\xC2\0\x11\x08\x00\x10\x00\x20\x03"), Some((32.0, 16.0)));
        assert_eq!(size(b"GIF89a\x05\0\x06\0"), Some((5.0, 6.0)));
        assert_eq!(size(b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\0\0\0\0\x09\0\0\x13\0\0"), Some((10.0, 20.0)));
        for broken in [&b"\xFF\xD8"[..], b"\xFF\xD8\xFF\xE0\xFF\xFF", b"\x89PNG", b"RIFF\0\0\0\0WEBP", b""] {
            assert_eq!(size(broken), None);
        }
    }
}
