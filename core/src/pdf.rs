//! PDF, read and drawn by MuPDF.

// Only for linking; the calls go through `pdf.c`.
use mupdf_sys as _;

use crate::epub::{surname_first, title_from_name};
use crate::model::*;
use crate::pages::*;
use crate::text::utf16_len;
use crate::{Adapter, Error, Result};
use std::time::Duration;
use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::io::{Read, Seek, SeekFrom};

/// Stands for a picture of the first page.
const COVER_PATH: &str = "cover";
/// Adding many books must not wait long for a single cover.
const COVER_TIME: Duration = Duration::from_millis(1500);
/// Covers are drawn this wide.
const COVER: f32 = 600.0;
/// Nothing needs more pixels at once; it protects against broken callers.
const MAX_PIXELS: usize = 64 * 1024 * 1024;

#[repr(C)]
struct Handle {
    _private: [u8; 0],
}

type ReadAt = extern "C" fn(*mut c_void, i64, *mut u8, c_int) -> c_int;
type OnOutline = extern "C" fn(*mut c_void, *const c_char, c_int, c_int);
type OnLink = extern "C" fn(*mut c_void, *const f32, *const c_char, c_int);
type OnChar = extern "C" fn(*mut c_void, c_int, *const f32);

unsafe extern "C" {
    fn recto_pdf_open(user: *mut c_void, read: ReadAt, length: i64, password: *const c_char, out: *mut *mut Handle) -> c_int;
    fn recto_pdf_close(pdf: *mut Handle);
    fn recto_pdf_count(pdf: *mut Handle) -> c_int;
    fn recto_pdf_metadata(pdf: *mut Handle, key: *const c_char, out: *mut c_char, size: c_int) -> c_int;
    fn recto_pdf_size(pdf: *mut Handle, page: c_int, out: *mut f32) -> c_int;
    #[allow(clippy::too_many_arguments)]
    fn recto_pdf_render(
        pdf: *mut Handle, page: c_int, scale: f32, left: c_int, top: c_int, width: c_int, height: c_int, out: *mut u8,
        cookie: *const Stopper,
    ) -> c_int;
    fn recto_pdf_outline(pdf: *mut Handle, user: *mut c_void, emit: OnOutline) -> c_int;
    fn recto_pdf_links(pdf: *mut Handle, page: c_int, user: *mut c_void, emit: OnLink) -> c_int;
    fn recto_pdf_text(pdf: *mut Handle, page: c_int, user: *mut c_void, emit: OnChar) -> c_int;
}

fn check(result: c_int) -> Result<()> {
    match result {
        0.. => Ok(()),
        -2 => Err(Error::Password),
        -3 => Err(Error::Stopped),
        _ => Err(Error::Malformed("bad PDF".into())),
    }
}

trait Source: Read + Seek + Send {}
impl<T: Read + Seek + Send> Source for T {}

/// The document, and the file it reads from.
struct Document {
    handle: *mut Handle,
    /// Used by MuPDF through a pointer, so it must outlive the handle and
    /// never move.
    source: *mut Box<dyn Source>,
}

// SAFETY: the handle has its own context and no thread affinity; all methods
// that use it take `&mut self` or are behind the same borrow.
unsafe impl Send for Document {}

impl Drop for Document {
    fn drop(&mut self) {
        // SAFETY: both were created in `open` and are not used afterwards. The
        // handle goes first because it refers to the source.
        unsafe {
            recto_pdf_close(self.handle);
            drop(Box::from_raw(self.source));
        }
    }
}

extern "C" fn read_at(user: *mut c_void, offset: i64, out: *mut u8, length: c_int) -> c_int {
    // SAFETY: `user` is the source given to `open`, and only used by one
    // thread at a time; `out` has room for `length` bytes.
    let (source, out) = unsafe {
        out.write_bytes(0, length as usize);
        (&mut *user.cast::<Box<dyn Source>>(), std::slice::from_raw_parts_mut(out, length as usize))
    };
    if source.seek(SeekFrom::Start(offset as u64)).is_err() {
        return -1;
    }
    let mut done = 0;
    while done < out.len() {
        match source.read(&mut out[done..]) {
            Ok(0) => break,
            Ok(n) => done += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return -1,
        }
    }
    done as c_int
}

impl Document {
    fn open(mut source: impl Source + 'static, password: Option<&str>) -> Result<Self> {
        // A password with a nul in it can't be right.
        let password = password.map(|p| std::ffi::CString::new(p).map_err(|_| Error::Password)).transpose()?;
        let length = source.seek(SeekFrom::End(0))? as i64;
        let source: *mut Box<dyn Source> = Box::into_raw(Box::new(Box::new(source)));
        let mut handle = std::ptr::null_mut();
        // SAFETY: the source stays valid until after the handle is closed.
        let password = password.as_ref().map_or(std::ptr::null(), |p| p.as_ptr());
        let result = unsafe { recto_pdf_open(source.cast(), read_at, length, password, &mut handle) };
        if let Err(e) = check(result) {
            // SAFETY: nothing refers to it after a failure.
            drop(unsafe { Box::from_raw(source) });
            return Err(e);
        }
        Ok(Self { handle, source })
    }

    fn count(&mut self) -> usize {
        // SAFETY: the handle is valid as long as `self` is.
        unsafe { recto_pdf_count(self.handle) }.max(0) as usize
    }

    fn metadata(&mut self, key: &CStr) -> Option<String> {
        let mut buffer = vec![0u8; 1024];
        // SAFETY: as above, and the length is that of the buffer.
        let length = unsafe { recto_pdf_metadata(self.handle, key.as_ptr(), buffer.as_mut_ptr().cast(), 1024) };
        if length <= 0 {
            return None;
        }
        let text = String::from_utf8_lossy(CStr::from_bytes_until_nul(&buffer).ok()?.to_bytes()).into_owned();
        Some(text.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|t| !t.is_empty())
    }

    fn size(&mut self, page: usize) -> Result<PageSize> {
        let mut out = [0f32; 2];
        // SAFETY: as above; `out` has room for both numbers.
        check(unsafe { recto_pdf_size(self.handle, page as c_int, out.as_mut_ptr()) })?;
        let [width, height] = out;
        let is_sane = |v: f32| v.is_finite() && v > 0.0;
        if !is_sane(width) || !is_sane(height) {
            return Err(Error::Malformed("bad page size".into()));
        }
        Ok(PageSize { width, height })
    }

    fn render(&mut self, page: usize, view: Viewport, target: &mut [u8], stopper: &Stopper) -> Result<()> {
        let pixels = (view.width as usize).saturating_mul(view.height as usize);
        if pixels == 0 || pixels > MAX_PIXELS || target.len() != pixels * 4 || !view.scale.is_finite() || view.scale <= 0.0 {
            return Err(Error::TooLarge);
        }
        // SAFETY: as above; the target has four bytes for each pixel.
        check(unsafe {
            recto_pdf_render(
                self.handle,
                page as c_int,
                view.scale,
                view.left,
                view.top,
                view.width as c_int,
                view.height as c_int,
                target.as_mut_ptr(),
                stopper,
            )
        })
    }

    fn outline(&mut self, count: usize) -> Vec<TocEntry> {
        extern "C" fn emit(user: *mut c_void, title: *const c_char, depth: c_int, page: c_int) {
            // SAFETY: `user` is the list below; the title ends with a NUL.
            let (out, title) = unsafe { (&mut *user.cast::<Vec<TocEntry>>(), CStr::from_ptr(title)) };
            let title = title.to_string_lossy().split_whitespace().collect::<Vec<_>>().join(" ");
            if page >= 0 && !title.is_empty() {
                out.push(TocEntry { title, depth: depth as u32, chapter: page as usize, anchor: None });
            }
        }
        let mut out: Vec<TocEntry> = Vec::new();
        // SAFETY: the callback only gets the list during the call. A damaged
        // outline gives the entries before the damage.
        unsafe { recto_pdf_outline(self.handle, (&raw mut out).cast(), emit) };
        out.retain(|t| t.chapter < count);
        out
    }

    fn links(&mut self, page: usize) -> Result<Vec<PageLink>> {
        extern "C" fn emit(user: *mut c_void, area: *const f32, uri: *const c_char, page: c_int) {
            // SAFETY: as for the outline; the area has four numbers.
            let (out, area, uri) =
                unsafe { (&mut *user.cast::<Vec<PageLink>>(), *area.cast::<[f32; 4]>(), CStr::from_ptr(uri)) };
            let target = if page >= 0 { format!("#page={}", page + 1) } else { uri.to_string_lossy().into_owned() };
            out.push(PageLink { area, target });
        }
        let mut out: Vec<PageLink> = Vec::new();
        // SAFETY: the callback only gets the list during the call.
        check(unsafe { recto_pdf_links(self.handle, page as c_int, (&raw mut out).cast(), emit) })?;
        Ok(out)
    }

    fn text(&mut self, page: usize) -> Result<TextBuilder> {
        extern "C" fn emit(user: *mut c_void, c: c_int, area: *const f32) {
            // SAFETY: as for links; there is an area for every character.
            let out = unsafe { &mut *user.cast::<TextBuilder>() };
            match c {
                -1 => out.end_block(),
                0 => out.end_line(),
                c => out.push(c as u32, unsafe { *area.cast::<[f32; 4]>() }),
            }
        }
        let mut out = TextBuilder::default();
        // SAFETY: the callback only gets the builder during the call.
        check(unsafe { recto_pdf_text(self.handle, page as c_int, (&raw mut out).cast(), emit) })?;
        out.end_block();
        Ok(out)
    }
}

/// Collects a page's text, and a box for each of its UTF-16 units.
#[derive(Default)]
struct TextBuilder {
    blocks: Vec<Block>,
    boxes: Vec<[f32; 4]>,
    text: String,
    /// The line ended, and more of the block may follow.
    is_line_over: bool,
    offset: u32,
}

impl TextBuilder {
    fn push(&mut self, c: u32, area: [f32; 4]) {
        let Some(c) = char::from_u32(c).filter(|c| !c.is_control() && *c != '\u{FFFD}' && *c != '\u{AD}') else { return };
        let c = if c.is_whitespace() { ' ' } else { c };
        if std::mem::take(&mut self.is_line_over) && self.text.chars().next_back().is_some_and(needs_space) && needs_space(c) {
            self.space();
        }
        // Spaces are often drawn twice, or start a line.
        if c == ' ' && (self.text.is_empty() || self.text.ends_with(' ')) {
            return;
        }
        self.text.push(c);
        self.boxes.extend(std::iter::repeat_n(area, c.len_utf16()));
    }

    /// A space that is not on the page has no width.
    fn space(&mut self) {
        let last = self.boxes.last().copied().unwrap_or_default();
        self.text.push(' ');
        self.boxes.push([last[2], last[1], last[2], last[3]]);
    }

    fn end_line(&mut self) {
        self.is_line_over = !self.text.is_empty();
    }

    fn end_block(&mut self) {
        self.is_line_over = false;
        if self.text.ends_with(' ') {
            self.text.pop();
            self.boxes.pop();
        }
        if self.text.is_empty() {
            return;
        }
        // Blocks are separated by a line break, which counts as a unit too.
        if !self.blocks.is_empty() {
            let at = self.offset as usize - 1;
            let last = self.boxes[at - 1];
            self.boxes.insert(at, [last[2], last[1], last[2], last[3]]);
        }
        let text = std::mem::take(&mut self.text);
        let length = utf16_len(&text);
        let style = BlockStyle::default();
        self.blocks.push(Block { kind: BlockKind::Paragraph, style, text, spans: Vec::new(), start: self.offset });
        self.offset += length + 1;
    }
}

/// Chinese and Japanese lines are joined without a space.
fn needs_space(c: char) -> bool {
    !matches!(c, ' ' | '\u{2E80}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{FF00}'..='\u{FFEF}' | '\u{20000}'..='\u{3FFFF}')
}

pub struct Pdf {
    document: Document,
    metadata: Metadata,
    toc: Vec<TocEntry>,
    count: usize,
    sizes: HashMap<usize, PageSize>,
}

impl Pdf {
    pub fn open(source: impl Read + Seek + Send + 'static, name: &str, password: Option<&str>) -> Result<Self> {
        let mut document = Document::open(source, password)?;
        let count = document.count();
        let metadata = read_metadata(&mut document, name);
        let toc = document.outline(count);
        Ok(Self { document, metadata, toc, count, sizes: HashMap::new() })
    }

    fn check(&self, page: usize) -> Result<()> {
        if page < self.count { Ok(()) } else { Err(Error::NotFound) }
    }
}

impl Adapter for Pdf {
    fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    fn toc(&self) -> &[TocEntry] {
        &self.toc
    }

    fn chapter_count(&self) -> usize {
        self.count
    }

    fn chapter_weights(&self) -> Vec<u64> {
        vec![1; self.count]
    }

    fn chapter(&mut self, index: usize) -> Result<Chapter> {
        self.check(index)?;
        let text = self.document.text(index)?;
        Ok(Chapter { blocks: text.blocks, anchors: Vec::new(), length: text.offset.saturating_sub(1) })
    }

    fn resource(&mut self, path: &str) -> Result<Vec<u8>> {
        if path == COVER_PATH { draw_cover(&mut self.document) } else { Err(Error::NotFound) }
    }

    fn resolve_link(&self, link: &str) -> Option<(usize, Option<String>)> {
        let page = link.strip_prefix("#page=")?.parse::<usize>().ok()?.checked_sub(1)?;
        (page < self.count).then_some((page, None))
    }

    fn pages(&mut self) -> Option<&mut dyn Pages> {
        Some(self)
    }
}

impl Pages for Pdf {
    fn size(&mut self, page: usize) -> Result<PageSize> {
        self.check(page)?;
        if let Some(size) = self.sizes.get(&page) {
            return Ok(*size);
        }
        let size = self.document.size(page)?;
        self.sizes.insert(page, size);
        Ok(size)
    }

    fn content(&self, _page: usize) -> PageContent {
        PageContent::Drawn
    }

    fn render(&mut self, page: usize, view: Viewport, target: &mut [u8], stopper: &Stopper) -> Result<()> {
        self.check(page)?;
        self.document.render(page, view, target, stopper)
    }

    fn text(&mut self, page: usize) -> Result<PageText> {
        self.check(page)?;
        Ok(PageText { boxes: self.document.text(page)?.boxes })
    }

    fn links(&mut self, page: usize) -> Result<Vec<PageLink>> {
        self.check(page)?;
        self.document.links(page)
    }
}

/// Reads only what a library shows: the metadata and a picture of page one.
pub fn peek(source: impl Read + Seek + Send + 'static, name: &str) -> Result<(Metadata, Option<Vec<u8>>)> {
    // A locked file still belongs on the shelf, under its name; it asks for the password when opened.
    let mut document = match Document::open(source, None) {
        Err(Error::Password) => return Ok((Metadata { title: title_from_name(name), ..Metadata::default() }, None)),
        other => other?,
    };
    let metadata = read_metadata(&mut document, name);
    Ok((metadata, draw_cover(&mut document).ok()))
}

fn draw_cover(document: &mut Document) -> Result<Vec<u8>> {
    let size = document.size(0)?;
    let scale = COVER / size.width;
    let height = (size.height * scale).clamp(1.0, 3.0 * COVER);
    let view = Viewport { scale, left: 0, top: 0, width: COVER as u32, height: height as u32 };
    let mut pixels = vec![0; (view.width * view.height * 4) as usize];
    Stopper::after(COVER_TIME, |stopper| document.render(0, view, &mut pixels, stopper))?;
    Ok(bitmap(&pixels, view.width, view.height))
}

/// A BMP file, which needs no compression. The cover is scaled and stored in
/// a better format right away.
fn bitmap(pixels: &[u8], width: u32, height: u32) -> Vec<u8> {
    let stride = (width * 3).next_multiple_of(4) as usize;
    let size = stride * height as usize;
    let mut out = Vec::with_capacity(54 + size);
    out.extend(b"BM");
    for n in [54 + size as u32, 0, 54, 40, width, height, 24 << 16 | 1, 0, size as u32, 2835, 2835, 0, 0] {
        out.extend(n.to_le_bytes());
    }
    for row in pixels.chunks_exact(width as usize * 4).rev() {
        let end = out.len() + stride;
        out.extend(row.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0]]));
        out.resize(end, 0);
    }
    out
}

fn read_metadata(document: &mut Document, name: &str) -> Metadata {
    let authors: Vec<_> = document
        .metadata(c"info:Author")
        .iter()
        .flat_map(|a| a.split(';'))
        .map(|a| a.trim().to_owned())
        .filter(|a| !a.is_empty())
        .collect();
    let title = document.metadata(c"info:Title").filter(|t| is_title(t));
    Metadata {
        title: title.unwrap_or_else(|| title_from_name(name)),
        author_sort: authors.first().map(|a| surname_first(a)).unwrap_or_default(),
        authors,
        cover: Some(COVER_PATH.into()),
        ..Default::default()
    }
}

/// Many programs put their own idea of a title there, such as a file name.
fn is_title(title: &str) -> bool {
    let lower = title.to_lowercase();
    let is_file = [".doc", ".docx", ".tex", ".dvi", ".pdf", ".indd", ".qxd", ".rtf", ".ps", ".odt"].iter().any(|e| lower.ends_with(e));
    !is_file && !lower.starts_with("microsoft word") && !matches!(lower.as_str(), "untitled" | "title" | "unknown")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// A PDF with a line of text at 72, 700 on each page. It has no
    /// cross-reference table, which MuPDF repairs.
    fn sample(pages: &[&str]) -> Vec<u8> {
        let mut out = String::from("%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R/Outlines 4 0 R>>endobj\n");
        let kids: String = (0..pages.len()).map(|i| format!("{} 0 R ", 10 + i * 2)).collect();
        out += &format!("2 0 obj<</Type/Pages/Kids[{kids}]/Count {}/MediaBox[0 0 400 800]>>endobj\n", pages.len());
        out += "3 0 obj<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>endobj\n";
        out += "4 0 obj<</First 5 0 R/Last 5 0 R>>endobj\n5 0 obj<</Title(Last page)/Parent 4 0 R/Dest[12 0 R/Fit]>>endobj\n";
        out += "6 0 obj<</Title(A  Title)/Author(Ann Author; Bo)>>endobj\n";
        out += "7 0 obj<</Type/Annot/Subtype/Link/Rect[72 700 100 712]/Dest[12 0 R/Fit]>>endobj\n";
        for (i, page) in pages.iter().enumerate() {
            let (id, content) = (10 + i * 2, format!("BT /F 12 Tf 14 TL 72 700 Td {page} ET"));
            out += &format!("{id} 0 obj<</Type/Page/Parent 2 0 R/Annots[7 0 R]/Resources<</Font<</F 3 0 R>>>>/Contents {} 0 R>>endobj\n", id + 1);
            out += &format!("{} 0 obj<</Length {}>>stream\n{content}\nendstream endobj\n", id + 1, content.len());
        }
        out += "trailer<</Root 1 0 R/Info 6 0 R>>\n";
        out.into_bytes()
    }

    fn open(bytes: Vec<u8>) -> Result<Pdf> {
        Pdf::open(Cursor::new(bytes), "file.pdf", None)
    }

    #[test]
    fn opens_with_its_password() {
        const LOCKED: &[u8] = include_bytes!("../tests/data/locked.pdf");
        let locked = |password| Pdf::open(Cursor::new(LOCKED), "Locked.pdf", password);
        assert!(matches!(locked(None), Err(Error::Password)));
        assert!(matches!(locked(Some("wrong")), Err(Error::Password)));
        assert!(matches!(locked(Some("open\0sesame")), Err(Error::Password)));
        let mut pdf = locked(Some("open sesame")).unwrap();
        assert_eq!(pdf.metadata.title, "Locked Book");
        assert_eq!(pdf.chapter(0).unwrap().text(), "Behind a lock");
        // On the shelf it goes by its name until it is opened.
        let (metadata, cover) = peek(Cursor::new(LOCKED), "My locked file.pdf").unwrap();
        assert_eq!((metadata.title.as_str(), cover), ("My locked file", None));
    }

    #[test]
    fn stops_drawing() {
        // Enough lines to keep any computer busy for longer than the limit.
        let mut pdf = open(sample(&[&format!("ET {} BT", "0 0 m 400 800 10 700 390 20 c S ".repeat(300_000)), "(Two) Tj"])).unwrap();
        let view = Viewport { scale: 2.0, left: 0, top: 0, width: 800, height: 1600 };
        let mut pixels = vec![0; 800 * 1600 * 4];
        let limited = |stopper: &Stopper| pdf.render(0, view, &mut pixels, stopper);
        assert!(matches!(Stopper::after(Duration::from_millis(30), limited), Err(Error::Stopped)));
        // Other pages still work afterwards.
        pdf.render(1, view, &mut pixels, &Stopper::default()).unwrap();
        assert!(pixels.iter().any(|p| *p < 100));
    }

    #[test]
    fn reads_text_and_structure() {
        let mut pdf = open(sample(&["(Hello won-) Tj T* (derful world) Tj 0 -60 Td (Next) Tj", "(Two) Tj"])).unwrap();
        assert_eq!((pdf.metadata.title.as_str(), pdf.metadata.authors.len()), ("A Title", 2));
        assert_eq!(pdf.count, 2);
        assert_eq!(pdf.toc, [TocEntry { title: "Last page".into(), depth: 0, chapter: 1, anchor: None }]);
        assert_eq!(pdf.size(0).unwrap(), PageSize { width: 400.0, height: 800.0 });
        let chapter = pdf.chapter(0).unwrap();
        assert_eq!(chapter.text(), "Hello wonderful world\nNext");
        let text = pdf.text(0).unwrap();
        assert_eq!(text.boxes.len() as u32, chapter.length);
        let [left, top, right, bottom] = text.boxes[0];
        assert!((left - 72.0).abs() < 2.0 && right > left && top < 100.0 && bottom >= 99.0, "{:?}", text.boxes[0]);
        assert!(text.boxes[22][1] > 140.0);
        let links = pdf.links(0).unwrap();
        assert_eq!((links[0].target.as_str(), links[0].area), ("#page=2", [72.0, 88.0, 100.0, 100.0]));
        assert_eq!(pdf.resolve_link("#page=2"), Some((1, None)));
        assert_eq!(pdf.resolve_link("#page=3"), None);
        assert!(matches!(pdf.size(2), Err(Error::NotFound)));
    }

    #[test]
    fn draws_any_part_of_a_page() {
        let mut pdf = open(sample(&["(HHHH) Tj"])).unwrap();
        let is_blank = |pdf: &mut Pdf, left, top| {
            let mut pixels = vec![7; 40 * 20 * 4];
            pdf.render(0, Viewport { scale: 2.0, left, top, width: 40, height: 20 }, &mut pixels, &Stopper::default()).unwrap();
            assert!(pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
            pixels.iter().all(|b| *b == 255)
        };
        assert!(is_blank(&mut pdf, 0, 0));
        assert!(!is_blank(&mut pdf, 140, 180));
        assert!(pdf.render(0, Viewport { scale: 1.0, left: 0, top: 0, width: 10, height: 10 }, &mut [0; 4], &Stopper::default()).is_err());
        let (_, cover) = peek(Cursor::new(sample(&["(H) Tj"])), "x").unwrap();
        let cover = cover.unwrap();
        assert_eq!((&cover[..2], cover.len()), (&b"BM"[..], 54 + 600 * 3 * 1200));
    }

    #[test]
    fn damaged_files_are_errors() {
        assert!(matches!(open(b"%PDF-1.4\nnothing".to_vec()), Err(Error::Malformed(_))));
        let bytes = sample(&["(Hello) Tj"]);
        for end in (0..bytes.len()).step_by(41) {
            if let Ok(mut pdf) = open(bytes[..end].to_vec()) {
                let _ = (pdf.size(0), pdf.chapter(0), pdf.links(0));
            }
        }
    }

    #[test]
    fn ignores_titles_from_programs() {
        assert!(is_title("Calculus Made Easy"));
        assert!(!is_title("Microsoft Word - thesis") && !is_title("book.indd") && !is_title("Untitled"));
    }
}
