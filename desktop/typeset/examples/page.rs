//! Sets a whole book, and prints how evenly and how fast.
//!
//! Usage: page <book> [width] [size]
use std::time::Instant;

use recto_core::Book;
use recto_typeset::{Format, Typesetter};

static FONTS: [&[u8]; 4] = [
    include_bytes!("../../app/fonts/literata.ttf"),
    include_bytes!("../../app/fonts/literata-bold.ttf"),
    include_bytes!("../../app/fonts/literata-italic.ttf"),
    include_bytes!("../../app/fonts/literata-italic-bold.ttf"),
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = std::path::Path::new(args.first().ok_or("which book?")?);
    let number = |index: usize, usual: f32| args.get(index).and_then(|a| a.parse().ok()).unwrap_or(usual);
    let mut book = Book::open(std::fs::File::open(path)?, &path.to_string_lossy())?;
    let format = Format {
        width: number(1, 589.0),
        height: 960.0,
        size: number(2, 19.0),
        line: 1.5,
        justify: true,
        book_style: true,
        family: "Literata".into(),
        language: "en".into(),
    };
    let mut typesetter = Typesetter::new(FONTS);
    let (mut pages, mut lines, mut words, mut others, mut hyphens, mut out) = (0, 0, 0, 0, 0, 0);
    let (mut all, mut slowest) = (0.0, 0f64);
    for index in 0..book.chapter_count() {
        let chapter = book.chapter(index)?;
        let begun = Instant::now();
        let set = typesetter.pages(&chapter, &format, |_| Some((600.0, 400.0)));
        let took = begun.elapsed().as_secs_f64() * 1e3;
        all += took;
        slowest = slowest.max(took);
        assert!(set.windows(2).all(|p| p[0].end == p[1].start && p[0].start < p[0].end), "pages do not join in chapter {index}");
        pages += set.len();
        for page in &set {
            words += page.runs.len();
            others += page.runs.iter().filter(|run| !run.own).count();
            for line in page.runs.chunk_by(|a, b| a.baseline == b.baseline) {
                lines += 1;
                hyphens += usize::from(line.iter().any(|run| run.hyphenated));
                // Punctuation may hang a little into the margin.
                let end = line.iter().map(|run| run.x + run.width).fold(0.0, f32::max);
                if end > format.width + format.size * 0.6 {
                    out += 1;
                    println!("chapter {index}: a line at {} reaches {end:.0}", line[0].start);
                }
            }
        }
    }
    println!("{pages} pages, {lines} lines, {words} words, {others} of them in another font");
    println!("{all:.0} ms in all, {slowest:.1} ms for the slowest chapter");
    println!("{:.1}% of lines end in a hyphen, {out} stick out", 100.0 * hyphens as f32 / lines.max(1) as f32);
    Ok(())
}
