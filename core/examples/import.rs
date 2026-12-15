//! Shows what Recto would bring over from another app for one book:
//! `import <koreader .lua | readera .bak | moon .mrpro> <book>`.

use recto_core::{Book, place, read_koreader, read_moon, read_readera};
use std::fs::File;
use std::io::BufReader;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [from, book] = &args[..] else {
        eprintln!("usage: import <settings or backup> <book>");
        std::process::exit(2);
    };
    let (app, books) = if from.ends_with(".lua") {
        ("koreader", vec![read_koreader(&std::fs::read_to_string(from).unwrap(), 0, 0).unwrap()])
    } else if from.ends_with(".bak") {
        ("readera", read_readera(BufReader::new(File::open(from).unwrap())).unwrap())
    } else {
        let scratch = std::env::temp_dir().join("recto-import-example.db");
        ("moon", read_moon(BufReader::new(File::open(from).unwrap()), &scratch).unwrap())
    };
    let name = std::path::Path::new(book).file_name().unwrap().to_string_lossy().to_lowercase();
    let mut opened = Book::open(BufReader::new(File::open(book).unwrap()), book).unwrap();
    for foreign in &books {
        println!("{} / {} / {}: {} marks, place {:?}", foreign.file_name, foreign.title, foreign.authors, foreign.marks.len(), foreign.place);
        if foreign.file_name.to_lowercase() != name && books.len() > 1 {
            continue;
        }
        let placed = place(&mut opened, app, foreign);
        if let Some((position, progress)) = &placed.position {
            println!("  place: chapter {} offset {} ({:.0}%) {:?}", position.chapter, position.offset, progress * 100.0, position.quote);
        }
        for a in &placed.annotations {
            println!("  {} {}-{} color {} {:?} note {:?} [{}]", a.chapter, a.start, a.end, a.color, a.quote, a.note, a.section);
        }
        println!("  not found: {}", placed.missed);
    }
}
