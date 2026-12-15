//! Damages books at random and reads what is left. Every result is fine except
//! a panic, a crash or taking forever:
//! `cargo run --release --example damage -- 200 <books>`

use std::io::Cursor;
use std::time::{Duration, Instant};

fn read(bytes: Vec<u8>, name: &str) -> bool {
    let _ = recto_core::scan(Cursor::new(bytes.clone()), name);
    let Ok(mut book) = recto_core::Book::open(Cursor::new(bytes), name) else { return false };
    let count = book.chapter_count();
    for i in (0..count).step_by((count / 20).max(1)) {
        let _ = book.chapter(i);
        if let Some(pages) = book.pages() {
            let _ = (pages.size(i), pages.links(i));
            let view = recto_core::Viewport { scale: 0.5, left: 0, top: 0, width: 300, height: 400 };
            let _ = pages.render(i, view, &mut vec![0; 300 * 400 * 4], &Default::default());
        }
    }
    true
}

fn main() {
    let mut arguments = std::env::args().skip(1);
    let rounds: u64 = arguments.next().and_then(|n| n.parse().ok()).expect("the number of rounds comes first");
    for path in arguments {
        let original = std::fs::read(&path).expect("cannot read");
        if original.is_empty() {
            // Nothing to damage; opening it once is enough.
            println!("{path}: empty, {}", if read(original, &path) { "opens" } else { "refused" });
            continue;
        }
        let mut state = 0x2545_F491_4F6C_DD1Du64;
        let mut random = |below: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % below.max(1) as u64) as usize
        };
        let (mut opened, mut slowest) = (0, (Duration::ZERO, 0));
        for round in 0..rounds {
            let mut bytes = original.clone();
            match round % 4 {
                0 => bytes.truncate(random(original.len())),
                // The start holds most of the structure.
                1 => (0..8).for_each(|_| bytes[random(original.len().min(4096))] = random(256) as u8),
                2 => (0..64).for_each(|_| bytes[random(original.len())] = random(256) as u8),
                _ => {
                    let (from, to) = (random(original.len()), random(original.len()));
                    let length = random(2048).min(original.len() - from.max(to));
                    bytes.copy_within(from..from + length, to);
                }
            }
            let started = Instant::now();
            opened += u64::from(read(bytes, &path));
            slowest = slowest.max((started.elapsed(), round));
        }
        println!("{path}: {opened} of {rounds} still open, slowest {:?} in round {}", slowest.0, slowest.1);
    }
}
