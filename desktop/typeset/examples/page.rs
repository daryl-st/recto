//! Prints how evenly a chapter is set, and how long that takes.
use std::path::Path;
use std::time::Instant;
use recto_core::Book;
use recto_typeset::{Format, Typesetter, reading::FONTS};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = Path::new(&args[1]);
    let mut book = Book::open(std::fs::File::open(path).unwrap(), "book").unwrap();
    let mut typesetter = Typesetter::new(FONTS);
    let format = Format { width: 589.0, height: 960.0, size: 19.0, line: 1.5, justify: true, family: "Literata".into(), language: "en".into() };
    let (mut pages, mut chars, mut slowest, mut strange, mut runs) = (0, 0, 0f64, 0, 0);
    let mut lines = Vec::new();
    let start = Instant::now();
    for index in 0..book.chapter_count() {
        let chapter = book.chapter(index).unwrap();
        let begun = Instant::now();
        let set = typesetter.pages(&chapter, &format);
        slowest = slowest.max(begun.elapsed().as_secs_f64() * 1e3);
        chars += chapter.length;
        pages += set.len();
        assert!(set.windows(2).all(|p| p[0].end == p[1].start && p[0].start < p[0].end), "pages do not join");
        for page in &set {
            runs += page.runs.len();
            strange += page.runs.iter().filter(|r| !r.own).count();
            for line in page.runs.chunk_by(|a, b| a.baseline == b.baseline) {
                let end = line.last().and_then(|r| r.glyphs.last()).map_or(0.0, |g| g.x);
                let hyphen = line.last().is_some_and(|r| r.text.ends_with('-'));
                lines.push((end, hyphen, line.iter().map(|r| r.text.as_str()).collect::<Vec<_>>().join(" ")));
            }
        }
    }
    println!("{pages} pages, {chars} characters, {} lines, {runs} words, {strange} in another font", lines.len());
    println!("all: {:.0} ms, slowest chapter {slowest:.1} ms", start.elapsed().as_secs_f64() * 1e3);
    println!("lines ending in a hyphen: {:.1}%, sticking out: {}", 100.0 * lines.iter().filter(|l| l.1).count() as f64 / lines.len() as f64, lines.iter().filter(|l| l.0 > format.width + 4.0).count());
    for line in lines.iter().filter(|l| l.0 > format.width + 4.0).take(5) { println!("  out {:.0}: {}", line.0, line.2); }
    for line in lines.iter().skip(lines.len() / 2).take(12) { println!("{:6.1} {}", line.0, line.2); }
}
