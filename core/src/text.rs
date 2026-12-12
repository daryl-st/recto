//! Decoding bytes of unknown encoding.

use encoding_rs::{Encoding, UTF_8};

pub fn utf16_len(s: &str) -> u32 {
    s.chars().map(|c| c.len_utf16() as u32).sum()
}

/// A byte order mark wins, then the declared encoding, then UTF-8 if valid,
/// then detection.
pub fn decode(bytes: &[u8], declared: Option<&str>) -> String {
    if let Some((encoding, bom)) = Encoding::for_bom(bytes) {
        return encoding.decode_without_bom_handling(&bytes[bom..]).0.into_owned();
    }
    if let Some(encoding) = declared.and_then(|l| Encoding::for_label(l.as_bytes())) {
        let (text, bad) = encoding.decode_without_bom_handling(bytes);
        if !bad {
            return text.into_owned();
        }
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_owned();
    }
    detect(bytes).decode_without_bom_handling(bytes).0.into_owned()
}

fn detect(bytes: &[u8]) -> &'static Encoding {
    // A sample is plenty to identify an encoding.
    let sample = &bytes[..bytes.len().min(256 * 1024)];
    let mut detector = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
    detector.feed(sample, sample.len() == bytes.len());
    let guess = detector.guess(None, chardetng::Utf8Detection::Allow);
    // Mostly valid UTF-8 with a few broken bytes is still UTF-8.
    if guess == UTF_8 || mostly_utf8(sample) { UTF_8 } else { guess }
}

fn mostly_utf8(bytes: &[u8]) -> bool {
    let (mut good, mut bad) = (0usize, 0usize);
    for chunk in bytes.utf8_chunks() {
        good += chunk.valid().chars().filter(|c| !c.is_ascii()).count();
        bad += usize::from(!chunk.invalid().is_empty());
    }
    good > bad * 20
}

/// Reads `encoding="..."` from an XML declaration.
pub fn xml_encoding(bytes: &[u8]) -> Option<String> {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(200)]);
    let declaration = head.trim_start().strip_prefix("<?xml")?.split("?>").next()?;
    let value = declaration.split_once("encoding")?.1.trim_start().strip_prefix('=')?.trim_start();
    let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    Some(value[1..].split(quote).next()?.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_common_encodings() {
        assert_eq!(decode("naïve".as_bytes(), None), "naïve");
        assert_eq!(decode(b"\xEF\xBB\xBFabc", None), "abc");
        assert_eq!(decode(b"\xFF\xFEa\0b\0", None), "ab");
        assert_eq!(decode(b"caf\xE9", Some("iso-8859-1")), "café");
        let russian = "Все счастливые семьи похожи друг на друга, каждая несчастлива по-своему.";
        let (bytes, _, _) = encoding_rs::WINDOWS_1251.encode(russian);
        assert_eq!(decode(&bytes, None), russian);
    }

    #[test]
    fn reads_xml_declaration() {
        assert_eq!(xml_encoding(b"<?xml version='1.0' encoding='koi8-r'?><a/>").as_deref(), Some("koi8-r"));
        assert_eq!(xml_encoding(b"<?xml version='1.0'?><a encoding='x'/>"), None);
    }
}
