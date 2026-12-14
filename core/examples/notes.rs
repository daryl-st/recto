//! Lists what would open as a footnote: `notes <books>`

use recto_core::Book;

fn main() {
    for path in std::env::args().skip(1) {
        let name = path.rsplit('/').next().unwrap_or(&path);
        let Ok(mut book) = std::fs::File::open(&path).map_err(Into::into).and_then(|f| Book::open(f, name)) else { continue };
        let (mut links, mut notes, mut shown, mut others) = (0, 0, Vec::new(), Vec::new());
        let mut slowest = std::time::Duration::ZERO;
        for index in 0..book.chapter_count() {
            let Ok(chapter) = book.chapter(index) else { continue };
            for block in &chapter.blocks {
                let text: Vec<u16> = block.text.encode_utf16().collect();
                for span in &block.spans {
                    let Some(link) = &span.link else { continue };
                    links += 1;
                    if links > 4000 {
                        continue;
                    }
                    let label = String::from_utf16_lossy(&text[span.start as usize..span.end as usize]);
                    let started = std::time::Instant::now();
                    let note = book.note(link, &label);
                    slowest = slowest.max(started.elapsed());
                    if let Some((_, note)) = note {
                        notes += 1;
                        if notes % 40 == 1 && shown.len() < 4 {
                            shown.push(format!("{label:?}: {:?}", note.text().chars().take(150).collect::<String>()));
                        }
                    } else if label.chars().count() < 5 && others.len() < 4 {
                        others.push(format!("{label:?} -> {link}"));
                    }
                }
            }
        }
        if links > 0 {
            println!("{name}: {links} links, {notes} notes, slowest {slowest:?}\n    {}\n  not notes: {others:?}", shown.join("\n    "));
        }
    }
}
