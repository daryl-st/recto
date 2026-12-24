use super::*;
use recto_core::Span;

static FONTS: [&[u8]; 4] = [
    include_bytes!("../../app/fonts/literata.ttf"),
    include_bytes!("../../app/fonts/literata-bold.ttf"),
    include_bytes!("../../app/fonts/literata-italic.ttf"),
    include_bytes!("../../app/fonts/literata-italic-bold.ttf"),
];

const TEXT: &str = "Alice was beginning to get very tired of sitting by her sister on the bank, and of having nothing to do: \
    once or twice she had peeped into the book her sister was reading, but it had no pictures or conversations in it, \
    “and what is the use of a book,” thought Alice “without pictures or conversations?”";

fn format() -> Format {
    Format { width: 400.0, height: 600.0, size: 18.0, line: 1.5, justify: true, book_style: true, family: "Literata".into(), language: "en".into() }
}

/// Makes a chapter, giving every block its place in the text.
fn chapter(blocks: Vec<Block>) -> Chapter {
    let mut chapter = Chapter { blocks, ..Chapter::default() };
    let mut at = 0;
    for block in &mut chapter.blocks {
        block.start = at;
        at += block.text.encode_utf16().count() as u32 + 1;
    }
    chapter.length = at.saturating_sub(1);
    chapter
}

fn heading(text: &str) -> Block {
    Block { kind: BlockKind::Heading { level: 2 }, ..paragraph(text) }
}

fn image() -> Block {
    Block { kind: BlockKind::Image { path: "a.png".into(), alt: String::new() }, ..paragraph("\u{fffc}") }
}

fn set(blocks: Vec<Block>, format: &Format) -> (Vec<Page>, Chapter) {
    let chapter = chapter(blocks);
    let pages = Typesetter::new(FONTS).pages(&chapter, format, |_| Some((300.0, 500.0)));
    assert_eq!(pages[0].start, 0);
    assert_eq!(pages.last().unwrap().end, chapter.length + 1);
    assert!(pages.windows(2).all(|p| p[0].end == p[1].start && p[0].start < p[0].end), "pages do not join");
    (pages, chapter)
}

fn lines(page: &Page) -> Vec<&[Run]> {
    page.runs.chunk_by(|a, b| a.baseline == b.baseline).collect()
}

fn says(run: &Run, chapter: &Chapter) -> String {
    let text: Vec<u16> = chapter.text().encode_utf16().collect();
    String::from_utf16_lossy(&text[run.start as usize..run.end as usize])
}

#[test]
fn justified_lines_end_together() {
    let (pages, _) = set(vec![paragraph(TEXT)], &format());
    let lines = lines(&pages[0]);
    assert!(lines.len() > 5);
    for line in &lines[..lines.len() - 1] {
        let last = line.last().unwrap();
        // Small marks may hang a little outside.
        assert!((-1.0..7.0).contains(&(last.x + last.width - 400.0)), "{}", last.x + last.width);
    }
}

#[test]
fn runs_know_their_text() {
    let (pages, chapter) = set(vec![paragraph("One two."), paragraph("Naïve 𝒳 café, done.")], &format());
    let words: Vec<String> = pages[0].runs.iter().map(|run| says(run, &chapter)).collect();
    assert!(words.starts_with(&["One".into(), "two.".into(), "Naïve".into()]), "{words:?}");
    assert_eq!(words.concat(), "Onetwo.Naïve𝒳café,done.");
}

#[test]
fn every_character_is_on_a_page() {
    let blocks: Vec<Block> = (0..40).map(|_| paragraph(TEXT)).collect();
    let (pages, chapter) = set(blocks, &format());
    assert!(pages.len() > 5);
    let shown: String = pages.iter().flat_map(|p| &p.runs).map(|run| says(run, &chapter)).collect();
    let expected: String = chapter.text().chars().filter(|c| !c.is_whitespace()).collect();
    assert_eq!(shown, expected);
    for page in &pages {
        assert!(page.runs.iter().all(|run| run.start >= page.start && run.end <= page.end && run.baseline <= 600.0));
    }
}

#[test]
fn a_heading_stays_with_its_text() {
    // Whatever comes before it, a heading is never the last thing on a page.
    for before in 1..14 {
        let mut blocks: Vec<Block> = (0..before).map(|_| paragraph("A short line.")).collect();
        blocks.extend([heading("A Chapter"), paragraph(TEXT), paragraph(TEXT), paragraph(TEXT)]);
        let (pages, chapter) = set(blocks, &format());
        let at = chapter.blocks[before].start;
        let page = pages.iter().find(|p| p.runs.iter().any(|run| run.start == at)).unwrap();
        assert!(page.runs.iter().any(|run| run.start >= chapter.blocks[before + 1].start), "stranded after {before}");
    }
}

#[test]
fn lines_keep_to_the_grid() {
    let (pages, _) = set(vec![heading("A Chapter"), paragraph(TEXT), heading("Another"), paragraph(TEXT)], &format());
    let body: Vec<f32> = pages[0].runs.iter().filter(|run| run.size == 18.0 && !run.bold).map(|run| run.baseline).collect();
    let first = body[0].rem_euclid(27.0);
    assert!(body.iter().all(|y| (y.rem_euclid(27.0) - first).abs() < 0.01), "{body:?}");
}

#[test]
fn styles_and_links() {
    let mut block = paragraph("plain bold italic link note1 end");
    let span = |start, end, style, link: Option<&str>| Span { start, end, style, link: link.map(Into::into) };
    block.spans = vec![
        span(6, 10, Style::BOLD, None),
        span(11, 17, Style::ITALIC, None),
        span(18, 22, Style::UNDERLINE, Some("a.html#x")),
        span(27, 28, Style::SUPERSCRIPT, None),
    ];
    let (pages, chapter) = set(vec![block], &format());
    let find = |word: &str| pages[0].runs.iter().find(|run| says(run, &chapter) == word).unwrap_or_else(|| panic!("no {word}"));
    assert!(find("bold").bold && !find("plain").bold);
    assert!(find("italic").italic && find("italic").own);
    assert!(find("bold").font != find("plain").font);
    assert_eq!(find("link").link.as_deref(), Some("a.html#x"));
    assert!(find("link").underline);
    assert!(find("1").baseline < find("note").baseline && find("1").size < find("note").size);
}

#[test]
fn lists_have_markers_beside_the_text() {
    let item = |text: &str| Block { kind: BlockKind::ListItem { depth: 0, marker: Some("12.".into()) }, ..paragraph(text) };
    let (pages, _) = set(vec![item(TEXT), item("Second")], &format());
    let markers: Vec<&Run> = pages[0].runs.iter().filter(|run| run.marker).collect();
    assert_eq!(markers.len(), 2);
    let edge = pages[0].runs.iter().filter(|run| !run.marker).map(|run| run.x).fold(f32::INFINITY, f32::min);
    assert!(markers.iter().all(|m| m.x >= -0.5 && m.x + m.width < edge), "{:?} {edge}", markers[0].x);
}

#[test]
fn pictures_fit_and_do_not_overlap() {
    let (pages, _) = set(vec![paragraph(TEXT), image(), paragraph(TEXT), image()], &format());
    assert_eq!(pages.iter().map(|p| p.pictures.len()).sum::<usize>(), 2);
    for page in &pages {
        for picture in &page.pictures {
            assert!(picture.x >= 0.0 && picture.y >= 0.0 && picture.y + picture.height <= 600.0);
            assert!(page.runs.iter().all(|run| run.baseline <= picture.y + 1.0 || run.baseline - run.size > picture.y + picture.height - 6.0));
        }
    }
    // A picture that cannot be read leaves no hole, and no endless loop.
    let chapter = chapter(vec![image()]);
    assert_eq!(Typesetter::new(FONTS).pages(&chapter, &format(), |_| None).len(), 1);
}

#[test]
fn right_to_left() {
    let text = "אבא הלך לבית הספר עם Alice Smith בבוקר ואז חזר הביתה לאכול ארוחת צהריים טובה מאוד עם כל המשפחה";
    let (pages, chapter) = set(vec![paragraph(text)], &format());
    let lines = lines(&pages[0]);
    assert!(lines.len() > 1);
    let first = lines[0].iter().max_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
    assert_eq!(says(first, &chapter), "אבא");
    assert!((first.x + first.width - 400.0).abs() < 1.5, "{}", first.x + first.width);
    let x = |word: &str| pages[0].runs.iter().find(|run| says(run, &chapter) == word).unwrap().x;
    assert!(x("Alice") < x("Smith"));
}

#[test]
fn chinese_breaks_without_spaces() {
    let text = "我能吞下玻璃而不伤身体。".repeat(12);
    let (pages, chapter) = set(vec![paragraph(&text)], &format());
    let lines = lines(&pages[0]);
    assert!(lines.len() > 3);
    for line in lines {
        let end = line.last().unwrap();
        assert!(end.x + end.width <= 410.0);
        assert!(!says(&line[0], &chapter).starts_with('。'));
    }
}

#[test]
fn strange_sizes_never_panic() {
    let all = || vec![heading("Heading"), paragraph(TEXT), image(), Block { kind: BlockKind::Separator, ..paragraph("\u{fffc}") }, paragraph("a\n\nb"), paragraph("\u{ad}\u{200b} ")];
    for (width, height, size) in [(1.0, 1.0, 40.0), (30.0, 10.0, 18.0), (2000.0, 20.0, 12.0), (100.0, 5000.0, 72.0)] {
        for justify in [true, false] {
            set(all(), &Format { width, height, size, justify, ..format() });
        }
    }
    set(Vec::new(), &format());
    set(vec![paragraph(&"wordwithoutanyend".repeat(400))], &format());
}

#[test]
fn a_tall_picture_stays_with_its_heading() {
    let format = format();
    let chapter = chapter(vec![paragraph(TEXT), heading("A tall picture"), image(), paragraph(TEXT)]);
    let pages = Typesetter::new(FONTS).pages(&chapter, &format, |_| Some((500.0, 1400.0)));
    let page = pages.iter().find(|page| !page.pictures.is_empty()).unwrap();
    let picture = &page.pictures[0];
    assert!(page.runs.iter().all(|run| run.glyphs.iter().all(|glyph| glyph.y == run.baseline)), "letters stayed behind");
    assert!(page.runs.first().is_some_and(|run| run.baseline < 60.0), "the heading is not at the top");
    assert!(picture.y > page.runs[0].baseline && picture.y + picture.height <= format.height + 0.5);
    assert!((picture.width / picture.height - 500.0 / 1400.0).abs() < 0.01, "the picture lost its shape");
}

#[test]
fn dots_come_down_to_their_letters() {
    // Fonts draw the dots of Arabic high up and lower them onto each letter.
    // Not every computer has such a font, so nothing is said about others.
    let (pages, _) = set(vec![paragraph("كانت الليلة هادئة")], &format());
    let runs = pages[0].runs.iter().filter(|run| run.font.data.as_ref().len() > 100);
    let moved: Vec<f32> = runs.flat_map(|run| run.glyphs.iter().map(|glyph| glyph.y - run.baseline)).filter(|y| y.abs() > 2.0).collect();
    assert!(moved.iter().all(|y| *y > 0.0), "dots move away from their letters: {moved:?}");
}

/// Pages change only on purpose. After a change that is meant, run the tests
/// once with `SAVE_PAGES=1` and look at what is different in `saved.txt`.
#[test]
fn pages_are_as_saved() {
    let quote = Block { kind: BlockKind::Quote, ..paragraph(TEXT) };
    let blocks = vec![heading("Down the Rabbit-Hole"), paragraph(TEXT), paragraph(TEXT), quote, heading("The Pool of Tears"), paragraph(TEXT), paragraph(TEXT)];
    let mut found = String::new();
    for width in [260.0, 400.0, 560.0] {
        let (pages, chapter) = set(blocks.clone(), &Format { width, height: 420.0, ..format() });
        for (index, page) in pages.iter().enumerate() {
            found += &format!("== width {width}, page {}\n", index + 1);
            for line in lines(page) {
                let words: Vec<String> = line.iter().map(|run| says(run, &chapter)).collect();
                let hyphen = if line.iter().any(|run| run.hyphenated) { "-" } else { "" };
                found += &format!("{:>4} {:>5.1} {}{hyphen}\n", line[0].baseline, line[0].x, words.join(" "));
            }
        }
    }
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/saved.txt");
    if std::env::var_os("SAVE_PAGES").is_some() {
        std::fs::write(path, &found).unwrap();
    }
    let saved = std::fs::read_to_string(path).unwrap().replace('\r', "");
    let first = found.lines().zip(saved.lines()).find(|(a, b)| a != b);
    assert!(first.is_none() && found.len() == saved.len(), "pages changed, first at {first:?}");
}

#[test]
fn points_and_places_agree() {
    let text = "“Fine office,” said the traveller, and the affair was settled. ".repeat(4) + "שלום לכולם";
    let mut chapter = Chapter::default();
    let length = text.encode_utf16().count() as u32;
    chapter.blocks.push(paragraph(&text));
    chapter.length = length;
    let format = Format { width: 260.0, height: 900.0, size: 18.0, line: 1.5, justify: true, book_style: true, family: "Literata".into(), language: "en".into() };
    let pages = Typesetter::new([include_bytes!("../../app/fonts/literata.ttf").as_slice()]).pages(&chapter, &format, |_| None);
    let page = &pages[0];
    let mut letters = 0;
    for run in &page.runs {
        for letter in &run.letters {
            // Marks that share a glyph may have no width of their own.
            if letter.width < 1.0 {
                continue;
            }
            letters += 1;
            let (x, y) = (letter.x + letter.width / 2.0, run.baseline - 4.0);
            assert!(page.letter_at(x, y).is_some());
            let near = [page.offset_near(x - letter.width * 0.3, y).unwrap(), page.offset_near(x + letter.width * 0.3, y).unwrap()];
            assert_eq!((near[0].min(near[1]), near[0].max(near[1])), (letter.start, letter.start + letter.units));
            let areas = page.areas(letter.start, letter.start + letter.units);
            assert_eq!(areas.len(), 1);
            assert!((areas[0].x - letter.x).abs() < 0.01 && (areas[0].width - letter.width).abs() < 0.01);
        }
    }
    assert!(letters > 200, "{letters}");
    let all = page.areas(0, length);
    let lines: std::collections::BTreeSet<i32> = page.runs.iter().map(|run| run.baseline as i32).collect();
    assert_eq!(all.len(), lines.len());
    assert!(page.areas(5, 5).is_empty());
    assert_eq!(page.letter_at(-50.0, -50.0), None);
    assert_eq!(page.offset_near(-50.0, -50.0), Some(0));
    assert_eq!(Page::default().offset_near(1.0, 1.0), None);
}
