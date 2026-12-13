//! Times searching and indexing: `cargo run --release --example search -- word book.epub...`

use recto_core::{Book, Index, Query, SearchText, index_words};
use std::time::Instant;

fn main() {
    let mut arguments = std::env::args().skip(1);
    let query = Query::new(&arguments.next().expect("a word")).expect("something to look for");
    let path = std::env::temp_dir().join("recto-search-example.db");
    let _ = std::fs::remove_file(&path);
    let mut index = Index::open(path.to_str().expect("a plain path")).expect("cannot open the index");
    for name in arguments {
        let file = std::io::BufReader::new(std::fs::File::open(&name).expect("cannot open"));
        let Ok(mut book) = Book::open(file, &name) else { continue };
        let started = Instant::now();
        let (mut hits, mut count) = (Vec::new(), 0);
        for i in 0..book.chapter_count() {
            let Ok(chapter) = book.chapter(i) else { continue };
            count += SearchText::new(chapter.text()).find(&query, i as u32, 1_000, &mut hits);
        }
        let searched = started.elapsed();
        let started = Instant::now();
        index.add(&name, &index_words(&mut book)).expect("cannot index");
        let indexed = started.elapsed();
        let started = Instant::now();
        let chapters = index.chapters(&name, &query).expect("cannot search").unwrap_or_default().len();
        println!(
            "{name}\n  {count} places in {searched:?}, indexed in {indexed:?}, then {chapters} of {} chapters in {:?}",
            book.chapter_count(),
            started.elapsed()
        );
        if let Some(hit) = hits.first() {
            println!("  …{}[{}]{}…", hit.before, hit.found, hit.after);
        }
    }
    let size = |suffix: &str| std::fs::metadata(format!("{}{suffix}", path.display())).map_or(0, |m| m.len());
    println!("index: {} KB", (size("") + size("-wal")) / 1024);
}
