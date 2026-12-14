use crate::model::*;
use crate::xml::{self, Element};
use crate::css::StyleSheet;
use crate::{Adapter, Error, Result, content, path, text};
use std::collections::HashMap;
use std::io::{Read, Seek};
use std::sync::Arc;
use zip::ZipArchive;

/// Limit for one decompressed entry, against zip bombs.
const MAX_ENTRY: u64 = 64 * 1024 * 1024;

pub struct Epub<R> {
    archive: ZipArchive<R>,
    /// Lowercase entry name to real name, for books with sloppy casing.
    names: HashMap<String, String>,
    spine: Vec<SpineItem>,
    chapters: HashMap<String, usize>,
    sheets: HashMap<String, Arc<StyleSheet>>,
    metadata: Metadata,
    toc: Vec<TocEntry>,
}

struct SpineItem {
    path: String,
    size: u64,
}

struct ManifestItem<'a> {
    path: String,
    media_type: &'a str,
    properties: &'a str,
}

impl<R: Read + Seek> Epub<R> {
    pub fn open(source: R, name: &str) -> Result<Self> {
        let (mut archive, names, opf_path, opf) = open_package(source)?;
        let package = package(&opf)?;
        let manifest = read_manifest(package, &opf_path);

        let spine_element = package.child("spine").ok_or_else(|| Error::Malformed("no spine".into()))?;
        let mut spine = Vec::new();
        for item in spine_element.elements().filter_map(|e| manifest.get(e.attr("idref")?)) {
            // Entries that are listed but missing are skipped, not fatal.
            if let Some(real) = real_name(&names, &item.path) {
                let size = archive.by_name(&real).map(|f| f.size()).unwrap_or(0);
                spine.push(SpineItem { path: item.path.clone(), size });
            }
        }
        if spine.is_empty() {
            return Err(Error::Malformed("the book has no readable chapters".into()));
        }
        if is_protected(&mut archive, &names, &spine) {
            return Err(Error::Protected);
        }
        let mut chapters = HashMap::new();
        for (i, item) in spine.iter().enumerate() {
            chapters.entry(item.path.clone()).or_insert(i);
        }

        let metadata = read_metadata(package, &manifest, name);
        let nav = manifest.values().find(|i| has_word(i.properties, "nav")).map(|i| i.path.clone());
        let ncx = spine_element
            .attr("toc")
            .and_then(|id| manifest.get(id))
            .or_else(|| manifest.values().find(|i| i.media_type == "application/x-dtbncx+xml"))
            .map(|i| i.path.clone());

        let mut toc = Vec::new();
        if let Some(file) = nav
            && let Ok(bytes) = read(&mut archive, &names, &file)
        {
            read_nav(&xml::parse_html(&bytes), &file, &chapters, &mut toc);
        }
        if toc.is_empty()
            && let Some(file) = ncx
            && let Ok(bytes) = read(&mut archive, &names, &file)
            && let Ok(root) = xml::parse(&bytes)
            && let Some(map) = root.child("navmap")
        {
            read_ncx(map, 0, &file, &chapters, &mut toc);
        }
        Ok(Self { archive, names, spine, chapters, sheets: HashMap::new(), metadata, toc })
    }

    /// Style sheets the chapter links to or contains, in order. A missing or
    /// unreadable one is skipped, as in a browser.
    fn sheets(&mut self, root: &Element, file: &str) -> Vec<Arc<StyleSheet>> {
        let head = root.find(&|e| e.name == "head");
        let mut sheets = Vec::new();
        for element in head.into_iter().flat_map(Element::elements) {
            if element.name == "style" {
                sheets.push(Arc::new(StyleSheet::parse(&element.raw_text())));
            } else if element.name == "link"
                && element.attr("rel").is_some_and(|r| has_word(&r.to_ascii_lowercase(), "stylesheet"))
                && let Some(href) = element.attr("href")
            {
                let path = path::resolve(file, href);
                let sheet = self.sheets.get(&path).cloned().unwrap_or_else(|| {
                    let source = read(&mut self.archive, &self.names, &path).unwrap_or_default();
                    Arc::new(StyleSheet::parse(&text::decode(&source, None)))
                });
                self.sheets.insert(path, sheet.clone());
                sheets.push(sheet);
            }
        }
        sheets
    }
}

impl<R: Read + Seek + Send> Adapter for Epub<R> {
    fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    fn toc(&self) -> &[TocEntry] {
        &self.toc
    }

    fn chapter_count(&self) -> usize {
        self.spine.len()
    }

    fn chapter_weights(&self) -> Vec<u64> {
        self.spine.iter().map(|s| s.size).collect()
    }

    fn chapter(&mut self, index: usize) -> Result<Chapter> {
        let file = self.spine.get(index).ok_or(Error::NotFound)?.path.clone();
        let bytes = read(&mut self.archive, &self.names, &file)?;
        let root = xml::parse_html(&bytes);
        let sheets = self.sheets(&root, &file);
        Ok(content::to_chapter(&root, &file, &sheets))
    }

    fn resource(&mut self, path: &str) -> Result<Vec<u8>> {
        read(&mut self.archive, &self.names, path)
    }

    fn resolve_link(&self, link: &str) -> Option<(usize, Option<String>)> {
        locate(link, &self.chapters)
    }
}

/// Reads only what a library shows: the metadata and the cover image.
pub fn peek(source: impl Read + Seek, name: &str) -> Result<(Metadata, Option<Vec<u8>>)> {
    let (mut archive, names, opf_path, opf) = open_package(source)?;
    let package = package(&opf)?;
    let metadata = read_metadata(package, &read_manifest(package, &opf_path), name);
    let cover = metadata.cover.as_ref().and_then(|path| read(&mut archive, &names, path).ok());
    Ok((metadata, cover))
}

type Names = HashMap<String, String>;

fn open_package<R: Read + Seek>(source: R) -> Result<(ZipArchive<R>, Names, String, Element)> {
    let mut archive = ZipArchive::new(source)?;
    let names = archive.file_names().flatten().map(|n| (n.to_lowercase(), n.into_owned())).collect();
    let opf_path = find_package(&mut archive, &names)?;
    let opf = xml::parse_html(&read(&mut archive, &names, &opf_path)?);
    Ok((archive, names, opf_path, opf))
}

/// The lenient parser wraps the package in html and body elements.
fn package(opf: &Element) -> Result<&Element> {
    let found = if opf.name == "package" { Some(opf) } else { opf.find(&|e| e.name == "package") };
    found.ok_or_else(|| Error::Malformed("no package element".into()))
}

fn read_manifest<'a>(package: &'a Element, opf_path: &str) -> HashMap<&'a str, ManifestItem<'a>> {
    let mut manifest = HashMap::new();
    for item in package.child("manifest").into_iter().flat_map(Element::elements) {
        if let (Some(id), Some(href)) = (item.attr("id"), item.attr("href")) {
            manifest.insert(id, ManifestItem {
                path: path::resolve(opf_path, href),
                media_type: item.attr("media-type").unwrap_or_default(),
                properties: item.attr("properties").unwrap_or_default(),
            });
        }
    }
    manifest
}

fn real_name(names: &HashMap<String, String>, path: &str) -> Option<String> {
    names.get(&path.to_lowercase()).cloned()
}

fn read<R: Read + Seek>(archive: &mut ZipArchive<R>, names: &HashMap<String, String>, path: &str) -> Result<Vec<u8>> {
    let name = real_name(names, path).ok_or(Error::NotFound)?;
    let entry = archive.by_name(&name)?;
    // The declared size is untrusted: use it as a hint and cap the real read.
    let mut bytes = Vec::with_capacity(entry.size().min(4 * 1024 * 1024) as usize);
    entry.take(MAX_ENTRY + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_ENTRY {
        return Err(Error::TooLarge);
    }
    Ok(bytes)
}

fn find_package<R: Read + Seek>(archive: &mut ZipArchive<R>, names: &HashMap<String, String>) -> Result<String> {
    if let Ok(bytes) = read(archive, names, "META-INF/container.xml")
        && let Some(path) = xml::parse_html(&bytes)
            .find(&|e| e.name == "rootfile" && e.attr("full-path").is_some())
            .and_then(|e| e.attr("full-path").map(path::percent_decode))
        && real_name(names, &path).is_some()
    {
        return Ok(path);
    }
    // A missing or wrong container is recoverable if there is a package file.
    names.values().find(|n| n.to_lowercase().ends_with(".opf")).cloned().ok_or(Error::Unsupported)
}

/// Obfuscated fonts are listed here too, so only encrypted chapters count.
fn is_protected<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    names: &HashMap<String, String>,
    spine: &[SpineItem],
) -> bool {
    let Ok(bytes) = read(archive, names, "META-INF/encryption.xml") else { return false };
    xml::parse_html(&bytes)
        .find(&|e| {
            e.name == "cipherreference"
                && e.attr("uri").is_some_and(|uri| spine.iter().any(|s| s.path == path::resolve("", uri)))
        })
        .is_some()
}

fn read_metadata(package: &Element, manifest: &HashMap<&str, ManifestItem>, name: &str) -> Metadata {
    let empty = Element::default();
    let metadata = package.child("metadata").unwrap_or(&empty);
    // OPF 2 may wrap the Dublin Core elements.
    let dublin_core = metadata.child("dc-metadata").unwrap_or(metadata);
    let texts = |tag: &str| -> Vec<String> {
        // The lenient parser keeps the prefix in the name.
        let prefixed = format!("dc:{tag}");
        dublin_core
            .elements()
            .filter(|e| e.name == tag || e.name == prefixed)
            .map(Element::text)
            .filter(|t| !t.is_empty())
            .collect()
    };
    let cover_id = metadata.elements().find(|e| e.name == "meta" && e.attr("name") == Some("cover"));
    let cover = manifest
        .values()
        .find(|i| has_word(i.properties, "cover-image"))
        .or_else(|| manifest.get(cover_id?.attr("content")?))
        .filter(|i| i.media_type.starts_with("image/"))
        .map(|i| i.path.clone());
    // EPUB 3 describes an element in separate ones that refer to its id.
    let refined = |id: &str, property: &str| {
        metadata
            .elements()
            .find(|e| {
                e.attr("property") == Some(property) && e.attr("refines").is_some_and(|r| r.trim_start_matches('#') == id)
            })
            .map(Element::text)
            .filter(|t| !t.is_empty())
    };
    let named = |name: &str| {
        let meta = metadata.elements().find(|e| e.name == "meta" && e.attr("name") == Some(name))?;
        Some(meta.attr("content")?.trim().to_owned()).filter(|t| !t.is_empty())
    };
    let authors = texts("creator");
    let creator = dublin_core.elements().find(|e| e.name == "creator" || e.name == "dc:creator");
    let author_sort = creator
        .and_then(|c| {
            let stated = c.attr("opf:file-as").or_else(|| c.attr("file-as")).map(|s| s.trim().to_owned());
            stated.filter(|s| !s.is_empty()).or_else(|| refined(c.attr("id")?, "file-as"))
        })
        .unwrap_or_else(|| authors.first().map(|a| surname_first(a)).unwrap_or_default());
    let collection = metadata.elements().find(|e| {
        e.attr("property") == Some("belongs-to-collection")
            // A "set" is an edition of works, not a series.
            && e.attr("id").and_then(|id| refined(id, "collection-type")).is_none_or(|t| t == "series")
    });
    let series = named("calibre:series").or_else(|| collection.map(Element::text)).filter(|s| !s.is_empty());
    let series_index = named("calibre:series_index")
        .or_else(|| refined(collection?.attr("id")?, "group-position"))
        .and_then(|i| i.parse().ok())
        .filter(|i: &f32| i.is_finite() && series.is_some());
    Metadata {
        author_sort,
        series,
        series_index,
        title: texts("title").into_iter().next().unwrap_or_else(|| title_from_name(name)),
        authors,
        language: texts("language").into_iter().next(),
        identifier: texts("identifier").into_iter().next(),
        cover,
    }
}

/// "Jane Austen" becomes "Austen, Jane". Wrong for some names, but only ever
/// used for sorting.
pub fn surname_first(name: &str) -> String {
    match name.trim().rsplit_once(' ') {
        Some((first, last)) if !name.contains(',') => format!("{last}, {}", first.trim()),
        _ => name.trim().to_owned(),
    }
}

pub fn title_from_name(name: &str) -> String {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    stem.replace('_', " ").trim().to_owned()
}

fn has_word(list: &str, word: &str) -> bool {
    list.split_whitespace().any(|w| w == word)
}

fn locate(link: &str, chapters: &HashMap<String, usize>) -> Option<(usize, Option<String>)> {
    let (file, anchor) = path::split_fragment(link);
    Some((*chapters.get(file)?, anchor.map(str::to_owned)))
}

fn push_entry(toc: &mut Vec<TocEntry>, title: String, depth: u32, link: &str, chapters: &HashMap<String, usize>) {
    if let Some((chapter, anchor)) = locate(link, chapters).filter(|_| !title.is_empty()) {
        toc.push(TocEntry { title, depth, chapter, anchor });
    }
}

fn read_nav(root: &Element, file: &str, chapters: &HashMap<String, usize>, toc: &mut Vec<TocEntry>) {
    fn list(ol: &Element, depth: u32, file: &str, chapters: &HashMap<String, usize>, toc: &mut Vec<TocEntry>) {
        for item in ol.elements().filter(|e| e.name == "li") {
            if let Some(link) = item.child("a")
                && let Some(href) = link.attr("href")
            {
                push_entry(toc, link.text(), depth, &path::resolve(file, href), chapters);
            }
            if let Some(nested) = item.child("ol") {
                list(nested, depth + 1, file, chapters, toc);
            }
        }
    }
    let nav = root
        .find(&|e| e.name == "nav" && e.attr("epub:type").is_some_and(|t| has_word(t, "toc")))
        .or_else(|| root.find(&|e| e.name == "nav"));
    if let Some(ol) = nav.and_then(|n| n.find(&|e| e.name == "ol")) {
        list(ol, 0, file, chapters, toc);
    }
}

fn read_ncx(parent: &Element, depth: u32, file: &str, chapters: &HashMap<String, usize>, toc: &mut Vec<TocEntry>) {
    for point in parent.elements().filter(|e| e.name == "navpoint") {
        let title = point.child("navlabel").map(Element::text).unwrap_or_default();
        if let Some(source) = point.child("content").and_then(|c| c.attr("src")) {
            push_entry(toc, title, depth, &path::resolve(file, source), chapters);
        }
        read_ncx(point, depth + 1, file, chapters, toc);
    }
}
