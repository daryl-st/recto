//! An offline dictionary in one compact file, made by `make-dictionary`.
//!
//! Words and their senses are kept apart, as many words share a sense. Both
//! are sorted and compressed in small blocks, so that a lookup reads only a
//! few of them. An index at the start says where each block begins.

use crate::{Error, Result};
use std::collections::{HashMap, hash_map::Entry as Slot};
use std::io::{Read, Seek, SeekFrom, Write};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

const MAGIC: &[u8; 8] = b"RECTOD1\n";
/// Larger blocks compress better, but take longer to read.
const BLOCK: usize = 48 * 1024;
const MAX_BLOCK: u64 = 8 * 1024 * 1024;
const MAX_WORD: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Part {
    Noun,
    Verb,
    Adjective,
    Adverb,
    /// Words that hold a sentence together, such as "although".
    Other,
}

impl Part {
    const ALL: [Part; 5] = [Part::Noun, Part::Verb, Part::Adjective, Part::Adverb, Part::Other];
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sense {
    pub meaning: String,
    pub examples: Vec<String>,
    /// Every word with this sense, including the one looked up.
    pub words: Vec<String>,
}

/// One word as one part of speech.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub word: String,
    pub part: Part,
    pub senses: Vec<Sense>,
}

/// What the file says about one spelling.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Word {
    pub entries: Vec<(String, Part, Vec<u32>)>,
    /// Irregular: the words that this one is a form of, such as "go" for "went".
    pub bases: Vec<(String, Part)>,
}

struct Block {
    /// The first word, or empty for senses.
    word: String,
    /// The first sense, or 0 for words.
    sense: u32,
    at: u64,
    length: u64,
}

pub struct Dictionary<R> {
    source: R,
    words: Vec<Block>,
    senses: Vec<Block>,
}

/// How a word is looked up: without accents and capitals.
pub fn key(word: &str) -> String {
    let plain = word.nfd().filter(|c| !is_combining_mark(*c) && *c != '\u{ad}').map(|c| if c == '’' { '\'' } else { c });
    plain.flat_map(char::to_lowercase).collect()
}

/// Endings of regular forms, and what the word itself ends with instead.
const ENDINGS: [(Part, &str, &str); 23] = [
    (Part::Noun, "s", ""),
    (Part::Noun, "ses", "s"),
    (Part::Noun, "xes", "x"),
    (Part::Noun, "zes", "z"),
    (Part::Noun, "ches", "ch"),
    (Part::Noun, "shes", "sh"),
    (Part::Noun, "men", "man"),
    (Part::Noun, "ies", "y"),
    (Part::Verb, "s", ""),
    (Part::Verb, "ies", "y"),
    (Part::Verb, "es", "e"),
    (Part::Verb, "es", ""),
    (Part::Verb, "ied", "y"),
    (Part::Verb, "ed", "e"),
    (Part::Verb, "ed", ""),
    (Part::Verb, "ing", "e"),
    (Part::Verb, "ing", ""),
    (Part::Adjective, "er", ""),
    (Part::Adjective, "est", ""),
    (Part::Adjective, "er", "e"),
    (Part::Adjective, "est", "e"),
    (Part::Adjective, "ier", "y"),
    (Part::Adjective, "iest", "y"),
];

/// Words that `word` may be a regular form of.
fn bases(word: &str) -> Vec<(String, Part)> {
    let mut out = Vec::new();
    for (part, ending, instead) in ENDINGS {
        let Some(stem) = word.strip_suffix(ending).filter(|s| s.chars().count() >= 2) else { continue };
        if ending == "s" && stem.ends_with('s') {
            continue;
        }
        out.push((format!("{stem}{instead}"), part));
        // Doubled letters, as in "stopped" and "biggest".
        let mut letters = stem.chars().rev();
        let last = letters.next();
        if instead.is_empty() && ending != "s" && last == letters.next() && last.is_some_and(|c| !"aeiouls".contains(c)) {
            out.push((stem[..stem.len() - last.map_or(0, char::len_utf8)].to_owned(), part));
        }
    }
    out
}

impl<R: Read + Seek> Dictionary<R> {
    pub fn open(mut source: R) -> Result<Self> {
        let mut head = [0; 12];
        source.read_exact(&mut head)?;
        if head[..8] != *MAGIC {
            return Err(Error::Unsupported);
        }
        let length = u64::from(u32::from_le_bytes([head[8], head[9], head[10], head[11]]));
        let index = inflate((&mut source).take(length))?;
        let mut index = Reader(&index);
        let mut at = head.len() as u64 + length;
        let mut blocks = |index: &mut Reader| -> Result<Vec<Block>> {
            let mut out = Vec::new();
            for _ in 0..index.number()? {
                let block = Block { word: index.text()?, sense: index.number()?, at, length: u64::from(index.number()?) };
                at += block.length;
                out.push(block);
            }
            Ok(out)
        };
        let words = blocks(&mut index)?;
        let senses = blocks(&mut index)?;
        Ok(Self { source, words, senses })
    }

    /// Everything about a word as it stands in a text: "Went" finds "go".
    pub fn look_up(&mut self, text: &str) -> Result<Vec<Entry>> {
        let text = text.trim_matches(|c: char| !c.is_alphanumeric());
        if text.is_empty() || text.chars().count() > MAX_WORD {
            return Ok(Vec::new());
        }
        let is_name = text.starts_with(char::is_uppercase);
        let mut word = key(&text.split_whitespace().collect::<Vec<_>>().join(" "));
        let mut found = self.word(&word)?;
        if found.is_none()
            && let Some(owner) = word.strip_suffix("'s").or_else(|| word.strip_suffix('\''))
        {
            word = owner.to_owned();
            found = self.word(&word)?;
        }
        let found = found.unwrap_or_default();
        // "His" is not the plural of "hi", nor "was" that of "WA".
        let is_known = !found.bases.is_empty() || found.entries.iter().any(|e| e.1 == Part::Other);
        let mut entries = found.entries;
        for (base, part) in found.bases {
            let word = self.word(&base)?.unwrap_or_default();
            entries.extend(word.entries.into_iter().filter(|e| e.1 == part));
        }
        if !is_known {
            let mut others = HashMap::new();
            for (base, part) in bases(&word) {
                if !others.contains_key(&base) {
                    others.insert(base.clone(), self.word(&base)?.unwrap_or_default());
                }
                entries.extend(others[&base].entries.iter().filter(|e| e.1 == part).cloned());
            }
        }
        let mut out: Vec<Entry> = Vec::new();
        let mut blocks = HashMap::new();
        for (word, part, ids) in entries {
            if out.iter().any(|e| e.word == word && e.part == part) {
                continue;
            }
            let senses = ids.into_iter().map(|id| self.sense(id, &mut blocks)).collect::<Result<_>>()?;
            out.push(Entry { word, part, senses });
        }
        // "Dickens" is the writer, before the exclamation.
        out.sort_by_key(|e| !is_name || e.word != text);
        Ok(out)
    }

    fn word(&mut self, word: &str) -> Result<Option<Word>> {
        let Some(i) = self.words.partition_point(|b| b.word.as_str() <= word).checked_sub(1) else { return Ok(None) };
        let block = read_block(&mut self.source, &self.words[i])?;
        let mut reader = Reader(&block);
        while !reader.0.is_empty() {
            let key = reader.text()?;
            let record = reader.bytes()?;
            if key == word {
                return read_word(&mut Reader(record)).map(Some);
            }
            if key.as_str() > word {
                break;
            }
        }
        Ok(None)
    }

    fn sense(&mut self, id: u32, blocks: &mut HashMap<usize, Vec<u8>>) -> Result<Sense> {
        let bad = || Error::Malformed("bad dictionary".into());
        let i = self.senses.partition_point(|b| b.sense <= id).checked_sub(1).ok_or_else(bad)?;
        let block = match blocks.entry(i) {
            Slot::Occupied(block) => block.into_mut(),
            Slot::Vacant(place) => place.insert(read_block(&mut self.source, &self.senses[i])?),
        };
        let mut reader = Reader(block);
        for _ in self.senses[i].sense..id {
            reader.bytes()?;
        }
        let mut record = Reader(reader.bytes()?);
        Ok(Sense { meaning: record.text()?, examples: record.texts()?, words: record.texts()? })
    }
}

fn read_block(source: &mut (impl Read + Seek), block: &Block) -> Result<Vec<u8>> {
    source.seek(SeekFrom::Start(block.at))?;
    inflate(source.take(block.length))
}

fn read_word(record: &mut Reader) -> Result<Word> {
    let mut word = Word::default();
    for _ in 0..record.number()? {
        let (name, part) = (record.text()?, record.part()?);
        let count = record.number()?;
        let senses = (0..count).map(|_| record.number()).collect::<Result<_>>()?;
        word.entries.push((name, part, senses));
    }
    for _ in 0..record.number()? {
        word.bases.push((record.text()?, record.part()?));
    }
    Ok(word)
}

fn inflate(source: impl Read) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    flate2::read::DeflateDecoder::new(source).take(MAX_BLOCK + 1).read_to_end(&mut out)?;
    if out.len() as u64 > MAX_BLOCK { Err(Error::TooLarge) } else { Ok(out) }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn byte(&mut self) -> Result<u8> {
        let (first, rest) = self.0.split_first().ok_or_else(|| Error::Malformed("bad dictionary".into()))?;
        self.0 = rest;
        Ok(*first)
    }

    /// Seven bits at a time, the lowest first.
    fn number(&mut self) -> Result<u32> {
        let mut out = 0;
        for shift in (0..35).step_by(7) {
            let byte = self.byte()?;
            out |= u32::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                return Ok(out);
            }
        }
        Err(Error::Malformed("bad dictionary".into()))
    }

    fn bytes(&mut self) -> Result<&'a [u8]> {
        let length = self.number()? as usize;
        let (first, rest) = self.0.split_at_checked(length).ok_or_else(|| Error::Malformed("bad dictionary".into()))?;
        self.0 = rest;
        Ok(first)
    }

    fn text(&mut self) -> Result<String> {
        Ok(String::from_utf8_lossy(self.bytes()?).into_owned())
    }

    fn texts(&mut self) -> Result<Vec<String>> {
        (0..self.number()?).map(|_| self.text()).collect()
    }

    fn part(&mut self) -> Result<Part> {
        Part::ALL.get(usize::from(self.byte()?)).copied().ok_or_else(|| Error::Malformed("bad dictionary".into()))
    }
}

// --- Writing --------------------------------------------------------------

#[derive(Default)]
struct Writer(Vec<u8>);

impl Writer {
    fn number(&mut self, mut n: u32) {
        while n >= 0x80 {
            self.0.push(n as u8 | 0x80);
            n >>= 7;
        }
        self.0.push(n as u8);
    }

    fn bytes(&mut self, bytes: &[u8]) {
        self.number(bytes.len() as u32);
        self.0.extend_from_slice(bytes);
    }

    fn texts(&mut self, texts: &[String]) {
        self.number(texts.len() as u32);
        texts.iter().for_each(|t| self.bytes(t.as_bytes()));
    }
}

/// Writes a dictionary. The words must be sorted, and their senses are
/// positions in `senses`.
pub fn write(words: &[(String, Word)], senses: &[Sense], out: &mut impl Write) -> Result<()> {
    let mut index = Writer::default();
    let mut body = Vec::new();
    let mut section = |records: Vec<(String, u32, Writer)>| -> Result<()> {
        let mut blocks = Vec::new();
        let mut records = records.into_iter().peekable();
        while let Some((word, sense, mut block)) = records.next() {
            while let Some((_, _, record)) = records.next_if(|r| block.0.len() + r.2.0.len() <= BLOCK) {
                block.0.extend(record.0);
            }
            blocks.push((word, sense, deflate(&block.0)?));
        }
        index.number(blocks.len() as u32);
        for (word, sense, data) in blocks {
            index.bytes(word.as_bytes());
            index.number(sense);
            index.number(data.len() as u32);
            body.extend(data);
        }
        Ok(())
    };
    let records = words.iter().map(|(key, word)| {
        let mut record = Writer::default();
        record.number(word.entries.len() as u32);
        for (name, part, senses) in &word.entries {
            record.bytes(name.as_bytes());
            record.0.push(*part as u8);
            record.number(senses.len() as u32);
            senses.iter().for_each(|s| record.number(*s));
        }
        record.number(word.bases.len() as u32);
        for (name, part) in &word.bases {
            record.bytes(name.as_bytes());
            record.0.push(*part as u8);
        }
        let mut out = Writer::default();
        out.bytes(key.as_bytes());
        out.bytes(&record.0);
        (key.clone(), 0, out)
    });
    section(records.collect())?;
    let records = senses.iter().enumerate().map(|(i, sense)| {
        let mut record = Writer::default();
        record.bytes(sense.meaning.as_bytes());
        record.texts(&sense.examples);
        record.texts(&sense.words);
        let mut out = Writer::default();
        out.bytes(&record.0);
        (String::new(), i as u32, out)
    });
    section(records.collect())?;
    let index = deflate(&index.0)?;
    out.write_all(MAGIC)?;
    out.write_all(&(index.len() as u32).to_le_bytes())?;
    out.write_all(&index)?;
    out.write_all(&body)?;
    Ok(())
}

fn deflate(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut out = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    out.write_all(bytes)?;
    Ok(out.finish()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn sample() -> Vec<u8> {
        let sense = |meaning: &str| Sense { meaning: meaning.into(), examples: vec!["An example".into()], words: vec!["w".into()] };
        let names = ["big", "café", "dress", "go", "hi", "his", "hope", "run", "stop", "turkey", "Turkey", "well", "woman"];
        let mut senses: Vec<Sense> = names.iter().map(|n| sense(n)).collect();
        let mut words: std::collections::BTreeMap<String, Word> = Default::default();
        for (i, name) in names.iter().enumerate() {
            let part = match *name {
                "go" | "hope" | "run" | "stop" => Part::Verb,
                "big" => Part::Adjective,
                "his" => Part::Other,
                "well" => Part::Adverb,
                _ => Part::Noun,
            };
            words.entry(key(name)).or_default().entries.push((name.to_string(), part, vec![i as u32]));
        }
        words.entry("went".into()).or_default().bases.push(("go".into(), Part::Verb));
        // Enough to need several blocks.
        for i in 0..5000 {
            senses.push(sense(&format!("number {i} {}", "x".repeat(i % 60))));
            words.entry(format!("word{i}")).or_default().entries.push((format!("word{i}"), Part::Noun, vec![senses.len() as u32 - 1, 0]));
        }
        let mut out = Vec::new();
        write(&words.into_iter().collect::<Vec<_>>(), &senses, &mut out).unwrap();
        out
    }

    #[test]
    fn finds_words_in_every_form() {
        let mut dictionary = Dictionary::open(Cursor::new(sample())).unwrap();
        assert!(dictionary.words.len() > 1 && dictionary.senses.len() > 1);
        let mut find = |text: &str| dictionary.look_up(text).unwrap().into_iter().map(|e| e.word).collect::<Vec<_>>();
        for (text, word) in [
            ("run", "run"), ("Running,", "run"), ("“runs”", "run"), ("went", "go"), ("goes", "go"), ("hoped", "hope"), ("hoping", "hope"),
            ("stopped", "stop"), ("biggest", "big"), ("cafe", "café"), ("CAFÉS", "café"), ("dresses", "dress"), ("women", "woman"),
            ("woman’s", "woman"), ("w\u{ad}ell", "well"), ("word4321", "word4321"), ("his", "his"),
        ] {
            assert_eq!(find(text), [word], "{text}");
        }
        assert_eq!(find("turkey"), ["turkey", "Turkey"]);
        assert_eq!(find("Turkey"), ["Turkey", "turkey"]);
        for text in ["", "…", "zebra", "aaa", "words", &"long ".repeat(100)] {
            assert!(find(text).is_empty(), "{text}");
        }
        let entry = dictionary.look_up("word4999").unwrap().remove(0);
        assert_eq!((entry.senses.len(), entry.senses[0].meaning.starts_with("number 4999")), (2, true));
        assert_eq!(entry.senses[1].meaning, "big");
    }

    #[test]
    fn damage_never_panics() {
        let whole = sample();
        for i in 0..400 {
            let mut bytes = whole.clone();
            let at = i * 7919 % bytes.len();
            bytes[at] ^= 0x5A;
            bytes.truncate(bytes.len() - i * 101 % 3000);
            if let Ok(mut dictionary) = Dictionary::open(Cursor::new(bytes)) {
                for word in ["run", "word1", "word4999", "went"] {
                    let _ = dictionary.look_up(word);
                }
            }
        }
        assert!(Dictionary::open(Cursor::new(b"PK\x03\x04 something else".to_vec())).is_err());
    }
}
