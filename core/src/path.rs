//! Paths inside an archive.

/// Splits `path#fragment`.
pub fn split_fragment(href: &str) -> (&str, Option<&str>) {
    match href.split_once('#') {
        Some((path, fragment)) => (path, Some(fragment).filter(|f| !f.is_empty())),
        None => (href, None),
    }
}

pub fn is_external(href: &str) -> bool {
    href.split_once(':').is_some_and(|(scheme, _)| {
        scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    })
}

/// Resolves `href` against the file that contains it. Never escapes the root.
pub fn resolve(base_file: &str, href: &str) -> String {
    let (path, fragment) = split_fragment(href);
    let path = percent_decode(path);
    let mut parts: Vec<&str> = Vec::new();
    if path.is_empty() {
        parts.extend(base_file.split('/'));
    } else {
        if !path.starts_with('/') {
            parts.extend(base_file.split('/'));
            parts.pop();
        }
        for part in path.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop();
                }
                part => parts.push(part),
            }
        }
    }
    let mut out = parts.join("/");
    if let Some(fragment) = fragment {
        out.push('#');
        out.push_str(&percent_decode(fragment));
    }
    out
}

pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: Option<&u8>| b.and_then(|b| (*b as char).to_digit(16));
        if bytes[i] == b'%'
            && let (Some(hi), Some(lo)) = (hex(bytes.get(i + 1)), hex(bytes.get(i + 2)))
        {
            out.push((hi * 16 + lo) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_relative_paths() {
        assert_eq!(resolve("OEBPS/text/a.xhtml", "../img/b%20c.png"), "OEBPS/img/b c.png");
        assert_eq!(resolve("OEBPS/a.xhtml", "#note"), "OEBPS/a.xhtml#note");
        assert_eq!(resolve("a.xhtml", "../../../etc/passwd"), "etc/passwd");
        assert_eq!(resolve("x/a.xhtml", "/b.xhtml#c"), "b.xhtml#c");
    }

    #[test]
    fn survives_bad_percent_encoding() {
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz%é"), "%zz%é");
        assert_eq!(percent_decode("%ff"), "%ff");
    }

    #[test]
    fn detects_external_links() {
        assert!(is_external("https://example.org"));
        assert!(is_external("mailto:a@b"));
        assert!(!is_external("chapter1.xhtml#a:b"));
    }
}
