//! Writes every page picture of a comic to a folder, to compare with other
//! programs: `cargo run --release --example unpack -- <folder> book.cbr`

use recto_core::PageContent;
use std::time::{Duration, Instant};

fn main() {
    let mut arguments = std::env::args().skip(1);
    let (folder, path) = arguments.next().zip(arguments.next()).expect("usage: unpack <folder> <book>");
    let file = std::io::BufReader::new(std::fs::File::open(&path).expect("cannot open"));
    let mut book = recto_core::Book::open(file, &path).expect("not a book");
    let mut slowest = Duration::ZERO;
    for index in 0..book.chapter_count() {
        let PageContent::Image(image) = book.pages().expect("no pages").content(index) else { panic!("not a comic") };
        let started = Instant::now();
        let bytes = book.resource(&image).expect("cannot unpack");
        slowest = slowest.max(started.elapsed());
        std::fs::write(format!("{folder}/{index:04}"), bytes).expect("cannot write");
    }
    println!("{} pages, slowest {slowest:?}", book.chapter_count());
}
