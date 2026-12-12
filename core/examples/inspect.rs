//! Prints what the core makes of a book: `cargo run --release --example inspect -- book.epub`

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
        let (mut blocks, mut units, mut slowest) = (0, 0u64, (0, std::time::Duration::ZERO));
        for i in 0..book.chapter_count() {
            let started = Instant::now();
            match book.chapter(i) {
                Ok(chapter) => {
                    blocks += chapter.blocks.len();
                    units += u64::from(chapter.length);
                }
                Err(e) => println!("  chapter {i}: {e}"),
            }
            if started.elapsed() > slowest.1 {
                slowest = (i, started.elapsed());
            }
        }
        println!("  {} chapters, {blocks} blocks, {units} characters, slowest chapter {slowest:?}", book.chapter_count());
    }
}
