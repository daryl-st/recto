//! Prints what the core makes of a book: `cargo run --release --example inspect -- book.epub`

use recto_core::{BlockKind, Chapter};
use std::time::Instant;

fn main() {
    for path in std::env::args().skip(1) {
        let started = Instant::now();
        let file = std::io::BufReader::new(std::fs::File::open(&path).expect("cannot open"));
        let mut book = match recto_core::Book::open(file, &path) {
            Ok(book) => book,
            Err(e) => {
                println!("{path}: {e}");
                continue;
            }
        };
        let opened = started.elapsed();
        let metadata = book.metadata().clone();
        println!("{path}\n  {} / {:?}, {} toc entries, opened in {opened:?}", metadata.title, metadata.authors, book.toc().len());
        let mut anchors = Vec::new();
        let (mut links, mut images) = (Vec::new(), Vec::new());
        let (mut blocks, mut units, mut slowest) = (0, 0u64, (0, std::time::Duration::ZERO));
        for i in 0..book.chapter_count() {
            let started = Instant::now();
            match book.chapter(i) {
                Ok(chapter) => {
                    blocks += chapter.blocks.len();
                    units += u64::from(chapter.length);
                    links.extend(chapter.blocks.iter().flat_map(|b| &b.spans).filter_map(|s| s.link.clone()));
                    images.extend(chapter.blocks.iter().filter_map(|b| match &b.kind {
                        BlockKind::Image { path, .. } => Some(path.clone()),
                        _ => None,
                    }));
                    anchors.push(chapter);
                }
                Err(e) => {
                    println!("  chapter {i}: {e}");
                    anchors.push(Default::default());
                }
            }
            if started.elapsed() > slowest.1 {
                slowest = (i, started.elapsed());
            }
        }
        println!("  {} chapters, {blocks} blocks, {units} characters, slowest chapter {slowest:?}", book.chapter_count());
        links.retain(|l| !l.contains("//") && !l.starts_with("mailto:"));
        let reaches = |chapter: usize, anchor: &Option<String>| {
            anchor.as_ref().is_none_or(|a| anchors.get(chapter).is_some_and(|c: &Chapter| c.anchors.iter().any(|x| x.id == *a)))
        };
        let lost = links.iter().filter(|l| !book.resolve_link(l).is_some_and(|(c, a)| reaches(c, &a))).count();
        let missing = images.iter().filter(|i| book.resource(i).map_or(true, |bytes| bytes.len() < 16)).count();
        println!("  {} links, {lost} lead nowhere; {} images, {missing} missing", links.len(), images.len());
        for entry in book.toc().iter().take(if std::env::var_os("TOC").is_some() { 500 } else { 0 }) {
            let chapter = &anchors[entry.chapter];
            let at = entry.anchor.as_ref().and_then(|a| chapter.anchors.iter().find(|x| x.id == *a)).map_or(0, |a| a.offset);
            let units: Vec<u16> = chapter.text().encode_utf16().skip(at as usize).take(40).collect();
            let text = String::from_utf16_lossy(&units);
            println!("  {}{} -> {}: {text:?}", "  ".repeat(entry.depth as usize), entry.title, entry.chapter);
        }
    }
}
