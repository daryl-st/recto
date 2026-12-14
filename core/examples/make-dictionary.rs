//! Makes the English dictionary from the files of Open English WordNet:
//!
//!     make-dictionary <folder with data.noun and others> <cntlist> <small-words.txt> <out>
//!
//! Newer editions come without `cntlist`, which counts how often senses are
//! used; the one of the 2024 edition serves for all.

use recto_core::dictionary::{Dictionary, Part, Sense, Word, key, write};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// A spelling: how often it is used, as what, and where its senses are.
type Found = (u32, String, Part, Vec<(Part, String)>);

const PARTS: [(&str, Part); 4] = [("noun", Part::Noun), ("verb", Part::Verb), ("adj", Part::Adjective), ("adv", Part::Adverb)];

fn main() {
    let [_, folder, counts, small, out] = &std::env::args().collect::<Vec<_>>()[..] else {
        panic!("usage: make-dictionary <wordnet folder> <cntlist> <small-words.txt> <out>");
    };
    let read = |name: &str| std::fs::read_to_string(Path::new(folder).join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    let uses = uses(&std::fs::read_to_string(counts).expect("cntlist"));
    let mut words: BTreeMap<String, Word> = BTreeMap::new();
    let mut all = HashMap::new();
    // Entries by word, with the parts of speech people use most first.
    let mut entries: BTreeMap<String, Vec<Found>> = BTreeMap::new();
    for (name, part) in PARTS {
        for line in read(&format!("data.{name}")).lines().filter(|l| l.as_bytes().first().is_some_and(u8::is_ascii_digit)) {
            let (id, sense) = read_sense(line);
            all.insert((part, id), sense);
        }
        for line in read(&format!("index.{name}")).lines().filter(|l| !l.starts_with(' ')) {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let count: usize = fields[2].parse().unwrap();
            let places: Vec<_> = fields[fields.len() - count..].iter().map(|id| (part, id.to_string())).collect();
            let plain = fields[0].replace('_', " ");
            // The index has no capitals, but the senses do.
            let spelled = |p: &(Part, String)| all[p].words.iter().find(|w| w.to_lowercase() == plain).cloned();
            let mut spellings: Vec<(String, Vec<_>)> = Vec::new();
            for place in places {
                let word = spelled(&place).unwrap_or_else(|| plain.clone());
                match spellings.iter_mut().find(|s| s.0 == word) {
                    Some(s) => s.1.push(place),
                    None => spellings.push((word, vec![place])),
                }
            }
            let used = uses.get(&(plain.clone(), part)).copied().unwrap_or(0);
            for (word, places) in spellings {
                entries.entry(key(&word)).or_default().push((used, word, part, places));
            }
        }
        for line in read(&format!("{name}.exc")).lines() {
            let mut forms = line.split_whitespace().map(|w| key(&w.replace('_', " ")));
            let Some(form) = forms.next() else { continue };
            words.entry(form).or_default().bases.extend(forms.map(|base| (base, part)));
        }
    }
    let mut senses: Vec<Sense> = Vec::new();
    for line in std::fs::read_to_string(small).expect("small words").lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        if let Some((word, base)) = line.split_once(" > ") {
            words.entry(key(word)).or_default().bases.push((key(base), Part::Verb));
            // Without its own entry, "was" would also be taken for a plural.
            continue;
        }
        let (word, meanings) = line.split_once(" = ").unwrap_or_else(|| panic!("no meaning: {line}"));
        let ids = meanings.split(" | ").map(|meaning| {
            let (meaning, examples) = match meaning.split_once(": \"") {
                Some((meaning, examples)) => (meaning, examples.trim_end_matches('"').split("\", \"").map(str::to_owned).collect()),
                None => (meaning, Vec::new()),
            };
            senses.push(Sense { meaning: meaning.trim().to_owned(), examples, words: Vec::new() });
            senses.len() as u32 - 1
        });
        let ids = ids.collect();
        let shown = if word == "i" { "I" } else { word };
        words.entry(key(word)).or_default().entries.push((shown.to_owned(), Part::Other, ids));
    }
    // Senses are numbered as the words need them, so one block has most of a word.
    let mut numbers = HashMap::new();
    for (key, mut list) in entries {
        list.sort_by_key(|e| std::cmp::Reverse(e.0));
        for (_, word, part, places) in list {
            let ids = places.into_iter().map(|place| {
                *numbers.entry(place).or_insert_with_key(|place| {
                    senses.push(all[place].clone());
                    senses.len() as u32 - 1
                })
            });
            let ids = ids.collect();
            words.entry(key.clone()).or_default().entries.push((word, part, ids));
        }
    }
    let words: Vec<_> = words.into_iter().collect();
    let mut file = Vec::new();
    write(&words, &senses, &mut file).unwrap();
    std::fs::write(out, &file).unwrap();
    println!("{} words, {} senses, {} bytes", words.len(), senses.len(), file.len());

    let started = std::time::Instant::now();
    let mut dictionary = Dictionary::open(std::io::Cursor::new(file)).unwrap();
    println!("opened in {:?}", started.elapsed());
    for word in ["run", "went", "his", "was", "although", "houses", "Running", "left", "turkey", "ineffable", "hath", "Dickens", "cloud", "mice", "ran", "better", "quay", "London", "don’t", "hat", "I", "in"] {
        let started = std::time::Instant::now();
        let found = dictionary.look_up(word).unwrap();
        println!("{word} in {:?}", started.elapsed());
        for entry in found {
            let first = &entry.senses[0];
            println!("    {} {:?} ({}): {} {:?} {:?}", entry.word, entry.part, entry.senses.len(), first.meaning, first.examples, first.words);
        }
    }
}

/// How often each word is used as each part of speech.
fn uses(list: &str) -> HashMap<(String, Part), u32> {
    let mut out = HashMap::new();
    for line in list.lines() {
        let mut fields = line.split_whitespace();
        let (Some(a), Some(b)) = (fields.next(), fields.next()) else { continue };
        let (sense, count) = if a.contains('%') { (a, b) } else { (b, a) };
        let Some((word, rest)) = sense.split_once('%') else { continue };
        let part = match rest.as_bytes().first() {
            Some(b'1') => Part::Noun,
            Some(b'2') => Part::Verb,
            Some(b'4') => Part::Adverb,
            _ => Part::Adjective,
        };
        *out.entry((word.replace('_', " "), part)).or_default() += count.parse::<u32>().unwrap_or(0);
    }
    out
}

fn read_sense(line: &str) -> (String, Sense) {
    let (data, gloss) = line.split_once(" | ").unwrap_or((line, ""));
    let fields: Vec<&str> = data.split(' ').collect();
    let count = usize::from_str_radix(fields[3], 16).unwrap();
    let words = (0..count).map(|i| {
        let word = fields[4 + i * 2];
        // Where an adjective may stand, such as "(p)".
        let word = word.strip_suffix(')').and_then(|w| w.rsplit_once('(')).map_or(word, |w| w.0);
        word.replace('_', " ")
    });
    let words = words.collect();
    let gloss = gloss.trim();
    let start = gloss.find("; \"").or_else(|| gloss.starts_with('"').then_some(0)).unwrap_or(gloss.len());
    let examples = gloss[start..].split('"').skip(1).step_by(2).map(|e| e.trim().to_owned()).filter(|e| !e.is_empty()).collect();
    (fields[0].to_owned(), Sense { meaning: gloss[..start].trim().to_owned(), examples, words })
}
