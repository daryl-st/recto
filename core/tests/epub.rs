use recto_core::{BlockKind, Book, Error};
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;

const CONTAINER: &str = r#"<?xml version="1.0"?><container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;

const OPF: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
<dc:identifier id="id">urn:uuid:1</dc:identifier><dc:title>A Test</dc:title>
<dc:creator>Ann Author</dc:creator><dc:creator>Bo Writer</dc:creator><dc:language>en</dc:language>
<meta name="cover" content="cov"/></metadata>
<manifest>
<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
<item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
<item id="cov" href="cover.jpg" media-type="image/jpeg"/>
<item id="c1" href="text/One%20a.xhtml" media-type="application/xhtml+xml"/>
<item id="c2" href="text/two.xhtml" media-type="application/xhtml+xml"/>
<item id="gone" href="text/gone.xhtml" media-type="application/xhtml+xml"/>
</manifest>
<spine toc="ncx"><itemref idref="c1"/><itemref idref="gone"/><itemref idref="c2"/></spine></package>"#;

const NAV: &str = r#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><body>
<nav epub:type="landmarks"><ol><li><a href="text/two.xhtml">Wrong</a></li></ol></nav>
<nav epub:type="toc"><ol><li><a href="text/One%20a.xhtml">One</a><ol><li><a href="text/two.xhtml#mid">Two, middle</a></li></ol></li></ol></nav></body></html>"#;

const NCX: &str = r#"<?xml version="1.0"?><!DOCTYPE ncx PUBLIC "-//NISO//DTD ncx 2005-1//EN" "http://www.daisy.org/z3986/2005/ncx-2005-1.dtd">
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/"><navMap><navPoint><navLabel><text>From NCX</text></navLabel><content src="text/two.xhtml"/></navPoint></navMap></ncx>"#;

const ONE: &str = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>x</title></head><body><h1>One</h1><p>Hello <em>there</em>.</p></body></html>"#;
const TWO: &str = r#"<html><head><title/></head><body><p>Broken&nbsp;<b>markup<p id="mid">Still here</body>"#;

fn base() -> Vec<(&'static str, Vec<u8>)> {
    [
        ("mimetype", "application/epub+zip"),
        ("META-INF/container.xml", CONTAINER),
        ("OEBPS/book.opf", OPF),
        ("OEBPS/nav.xhtml", NAV),
        ("OEBPS/toc.ncx", NCX),
        ("OEBPS/text/One a.xhtml", ONE),
        // Casing differs from the manifest on purpose.
        ("OEBPS/Text/two.xhtml", TWO),
        ("OEBPS/cover.jpg", "jpeg"),
    ]
    .map(|(n, c)| (n, c.as_bytes().to_vec()))
    .into()
}

fn zip(files: &[(&str, Vec<u8>)]) -> Cursor<Vec<u8>> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in files {
        writer.start_file(*name, SimpleFileOptions::default()).unwrap();
        writer.write_all(content).unwrap();
    }
    Cursor::new(writer.finish().unwrap().into_inner())
}

#[test]
fn reads_a_whole_book() {
    let mut book = Book::open(zip(&base()), "file.epub").unwrap();
    let metadata = book.metadata().clone();
    assert_eq!(metadata.title, "A Test");
    assert_eq!(metadata.authors, ["Ann Author", "Bo Writer"]);
    assert_eq!(metadata.identifier.as_deref(), Some("urn:uuid:1"));
    assert_eq!(book.resource(&metadata.cover.unwrap()).unwrap(), b"jpeg");

    assert_eq!(book.chapter_count(), 2);
    let toc: Vec<_> = book.toc().iter().map(|e| (e.title.as_str(), e.depth, e.chapter, e.anchor.as_deref())).collect();
    assert_eq!(toc, [("One", 0, 0, None), ("Two, middle", 1, 1, Some("mid"))]);

    let one = book.chapter(0).unwrap();
    assert_eq!(one.blocks[0].kind, BlockKind::Heading { level: 1 });
    assert_eq!(one.blocks[1].text, "Hello there.");

    let two = book.chapter(1).unwrap();
    assert_eq!(two.blocks[1].text, "Still here");
    assert_eq!(two.anchors[0].offset, two.blocks[1].start);
    assert!(matches!(book.chapter(2), Err(Error::NotFound)));
}

#[test]
fn falls_back_to_ncx_and_to_searching_for_the_package() {
    let files: Vec<_> = base().into_iter().filter(|(n, _)| !n.contains("nav") && !n.contains("META")).collect();
    let book = Book::open(zip(&files), "file.epub").unwrap();
    assert_eq!(book.toc()[0].title, "From NCX");
}

#[test]
fn reports_drm_but_allows_obfuscated_fonts() {
    let encryption = |uri: &str| {
        format!(r#"<encryption><EncryptedData><CipherData><CipherReference URI="{uri}"/></CipherData></EncryptedData></encryption>"#)
            .into_bytes()
    };
    let mut files = base();
    files.push(("META-INF/encryption.xml", encryption("OEBPS/fonts/a.ttf")));
    assert!(Book::open(zip(&files), "").is_ok());
    files.last_mut().unwrap().1 = encryption("OEBPS/text/two.xhtml");
    assert!(matches!(Book::open(zip(&files), ""), Err(Error::Protected)));
}

#[test]
fn refuses_zip_bombs() {
    let mut files = base();
    files.iter_mut().find(|(n, _)| n.ends_with("a.xhtml")).unwrap().1 = vec![b' '; 70 * 1024 * 1024];
    let mut book = Book::open(zip(&files), "").unwrap();
    assert!(matches!(book.chapter(0), Err(Error::TooLarge)));
    assert!(book.chapter(1).is_ok());
}

#[test]
fn damaged_files_never_panic() {
    let good = zip(&base()).into_inner();
    for cut in (0..good.len()).step_by(37) {
        let _ = Book::open(Cursor::new(good[..cut].to_vec()), "");
    }
    for position in (0..good.len()).step_by(3) {
        let mut bytes = good.clone();
        bytes[position] ^= 0xA5;
        if let Ok(mut book) = Book::open(Cursor::new(bytes), "") {
            for i in 0..book.chapter_count() {
                let _ = book.chapter(i);
            }
        }
    }
    assert!(matches!(Book::open(zip(&[("a.txt", b"x".to_vec())]), ""), Err(Error::Unsupported)));
}

#[test]
fn scans_metadata_without_reading_the_book() {
    let opf = |metadata: &str| {
        format!(
            r#"<package xmlns="http://www.idpf.org/2007/opf" xmlns:opf="http://www.idpf.org/2007/opf"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
            <dc:title>Emma</dc:title>{metadata}</metadata><manifest>
            <item id="c" href="c.jpg" media-type="image/jpeg" properties="cover-image"/></manifest></package>"#
        )
    };
    let scanned = |metadata: &str| {
        let files = [("b.opf", opf(metadata).into_bytes()), ("c.jpg", b"jpg".to_vec())];
        recto_core::scan(zip(&files), "file.epub").unwrap()
    };
    let epub2 = scanned(
        r#"<dc:creator opf:file-as="Austen, J.">Jane Austen</dc:creator>
        <meta name="calibre:series" content="Novels"/><meta name="calibre:series_index" content="4.5"/>"#,
    );
    assert_eq!(epub2.cover.as_deref(), Some(&b"jpg"[..]));
    let m = epub2.metadata;
    assert_eq!((m.title.as_str(), m.author_sort.as_str(), m.series.as_deref(), m.series_index), ("Emma", "Austen, J.", Some("Novels"), Some(4.5)));
    let m = scanned(
        r##"<dc:creator id="a">Jane Austen</dc:creator><meta refines="#a" property="file-as">Austen, Jane!</meta>
        <meta property="belongs-to-collection" id="s">Box set</meta><meta refines="#s" property="collection-type">set</meta>
        <meta property="belongs-to-collection" id="n">Novels</meta><meta refines="#n" property="group-position">4</meta>"##,
    )
    .metadata;
    assert_eq!((m.author_sort.as_str(), m.series.as_deref(), m.series_index), ("Austen, Jane!", Some("Novels"), Some(4.0)));
    let m = scanned("<dc:creator>Jane  Austen</dc:creator>").metadata;
    assert_eq!((m.author_sort.as_str(), m.series, m.series_index), ("Austen, Jane", None, None));

    let text = recto_core::scan(Cursor::new(b"Hello".to_vec()), "my_notes.txt").unwrap();
    assert_eq!((text.metadata.title.as_str(), text.format.as_str(), text.cover), ("my notes", "TXT", None));
    assert!(recto_core::scan(Cursor::new(b"%PDF-1.4".to_vec()), "a.epub").is_err());
    assert!(recto_core::scan(zip(&[("a.txt", b"x".to_vec())]), "a.epub").is_err());
}
