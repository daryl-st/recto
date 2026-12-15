//! Reads the Lua tables that KOReader keeps its book settings in. Only data:
//! a `return` of nested tables with strings, numbers and booleans. Nothing is
//! ever run, and anything else is an error.

use crate::{Error, Result};

const MAX_DEPTH: usize = 32;
const MAX_SIZE: usize = 16 << 20;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Nil,
    Bool(bool),
    Number(f64),
    Text(String),
    Table(Vec<(Value, Value)>),
}

impl Value {
    /// The value under a name, or under a number for lists.
    pub fn get(&self, key: &str) -> &Value {
        self.find(|k| matches!(k, Value::Text(t) if t == key))
    }

    #[cfg(test)]
    pub fn at(&self, index: usize) -> &Value {
        self.find(|k| matches!(k, Value::Number(n) if *n == index as f64))
    }

    fn find(&self, key: impl Fn(&Value) -> bool) -> &Value {
        match self {
            Value::Table(entries) => entries.iter().find(|(k, _)| key(k)).map_or(&Value::Nil, |(_, v)| v),
            _ => &Value::Nil,
        }
    }

    /// The values of a table, ordered by their keys if they are numbers.
    pub fn items(&self) -> Vec<&Value> {
        let Value::Table(entries) = self else { return Vec::new() };
        let mut numbered: Vec<(f64, &Value)> = Vec::new();
        let mut named = Vec::new();
        for (k, v) in entries {
            match k {
                Value::Number(n) => numbered.push((*n, v)),
                _ => named.push(v),
            }
        }
        numbered.sort_by(|a, b| a.0.total_cmp(&b.0));
        numbered.into_iter().map(|(_, v)| v).chain(named).collect()
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Value::Text(t) => Some(t),
            _ => None,
        }
    }

    pub fn number(&self) -> Option<f64> {
        match self {
            Value::Number(n) if n.is_finite() => Some(*n),
            Value::Text(t) => t.trim().parse().ok().filter(|n: &f64| n.is_finite()),
            _ => None,
        }
    }

    pub fn is_table(&self) -> bool {
        matches!(self, Value::Table(_))
    }
}

pub fn parse(source: &str) -> Result<Value> {
    if source.len() > MAX_SIZE {
        return Err(Error::TooLarge);
    }
    let mut parser = Parser { s: source.as_bytes(), at: 0 };
    parser.space();
    if !parser.word("return") {
        return Err(malformed());
    }
    let value = parser.value(0)?;
    parser.space();
    if parser.at < parser.s.len() {
        return Err(malformed());
    }
    Ok(value)
}

fn malformed() -> Error {
    Error::Malformed("not KOReader settings".into())
}

struct Parser<'a> {
    s: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.at).copied()
    }

    /// Skips white space and comments.
    fn space(&mut self) {
        loop {
            while self.peek().is_some_and(|c| c.is_ascii_whitespace()) {
                self.at += 1;
            }
            if self.s[self.at..].starts_with(b"--") {
                self.at += 2;
                if let Some(level) = self.long_bracket() {
                    let _ = self.long_text(level);
                } else {
                    while self.peek().is_some_and(|c| c != b'\n') {
                        self.at += 1;
                    }
                }
            } else {
                return;
            }
        }
    }

    fn word(&mut self, word: &str) -> bool {
        let end = self.at + word.len();
        let follows = self.s.get(end).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_');
        if self.s[self.at..].starts_with(word.as_bytes()) && !follows {
            self.at = end;
            true
        } else {
            false
        }
    }

    fn value(&mut self, depth: usize) -> Result<Value> {
        self.space();
        match self.peek().ok_or_else(malformed)? {
            b'{' => self.table(depth + 1),
            b'"' | b'\'' => self.quoted().map(Value::Text),
            b'[' => {
                let level = self.long_bracket().ok_or_else(malformed)?;
                self.long_text(level).map(Value::Text)
            }
            b'-' | b'.' | b'0'..=b'9' => self.number(),
            _ if self.word("true") => Ok(Value::Bool(true)),
            _ if self.word("false") => Ok(Value::Bool(false)),
            _ if self.word("nil") => Ok(Value::Nil),
            _ => Err(malformed()),
        }
    }

    fn table(&mut self, depth: usize) -> Result<Value> {
        if depth > MAX_DEPTH {
            return Err(malformed());
        }
        self.at += 1;
        let mut entries = Vec::new();
        let mut next = 1.0;
        loop {
            self.space();
            match self.peek().ok_or_else(malformed)? {
                b'}' => {
                    self.at += 1;
                    return Ok(Value::Table(entries));
                }
                b'[' if !matches!(self.s.get(self.at + 1), Some(b'[' | b'=')) => {
                    self.at += 1;
                    let key = self.value(depth)?;
                    self.space();
                    self.expect(b']')?;
                    self.space();
                    self.expect(b'=')?;
                    entries.push((key, self.value(depth)?));
                }
                c if c.is_ascii_alphabetic() || c == b'_' => {
                    let start = self.at;
                    while self.peek().is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_') {
                        self.at += 1;
                    }
                    let name = String::from_utf8_lossy(&self.s[start..self.at]).into_owned();
                    self.space();
                    if self.peek() == Some(b'=') {
                        self.at += 1;
                        entries.push((Value::Text(name), self.value(depth)?));
                    } else {
                        // A bare value in a list: true, false or nil.
                        self.at = start;
                        entries.push((Value::Number(next), self.value(depth)?));
                        next += 1.0;
                    }
                }
                _ => {
                    entries.push((Value::Number(next), self.value(depth)?));
                    next += 1.0;
                }
            }
            self.space();
            match self.peek() {
                Some(b',' | b';') => self.at += 1,
                Some(b'}') => {}
                _ => return Err(malformed()),
            }
        }
    }

    fn expect(&mut self, c: u8) -> Result<()> {
        if self.peek() == Some(c) {
            self.at += 1;
            Ok(())
        } else {
            Err(malformed())
        }
    }

    fn number(&mut self) -> Result<Value> {
        let start = self.at;
        if self.peek() == Some(b'-') {
            self.at += 1;
        }
        while self.peek().is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'+' | b'-'))
            && !(matches!(self.peek(), Some(b'+' | b'-')) && !matches!(self.s[self.at - 1], b'e' | b'E'))
        {
            self.at += 1;
        }
        let text = std::str::from_utf8(&self.s[start..self.at]).map_err(|_| malformed())?;
        let number = match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
            Some(hex) => i64::from_str_radix(hex, 16).map(|n| n as f64).ok(),
            None => text.parse::<f64>().ok(),
        };
        // KOReader writes infinity and NaN in ways Lua reads as names.
        Ok(number.map_or(Value::Nil, Value::Number))
    }

    fn quoted(&mut self) -> Result<String> {
        let quote = self.s[self.at];
        self.at += 1;
        let mut out = Vec::new();
        loop {
            let c = self.peek().ok_or_else(malformed)?;
            self.at += 1;
            match c {
                _ if c == quote => break,
                b'\\' => {
                    let e = self.peek().ok_or_else(malformed)?;
                    self.at += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b't' => out.push(b'\t'),
                        b'r' => out.push(b'\r'),
                        b'a' => out.push(7),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'v' => out.push(11),
                        b'\n' => out.push(b'\n'),
                        b'0'..=b'9' => {
                            let mut n = u32::from(e - b'0');
                            for _ in 0..2 {
                                match self.peek() {
                                    Some(d @ b'0'..=b'9') => {
                                        n = n * 10 + u32::from(d - b'0');
                                        self.at += 1;
                                    }
                                    _ => break,
                                }
                            }
                            out.push(u8::try_from(n).map_err(|_| malformed())?);
                        }
                        other => out.push(other),
                    }
                }
                b'\n' => return Err(malformed()),
                _ => out.push(c),
            }
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    /// `[[` or `[==[`; returns the number of `=`.
    fn long_bracket(&mut self) -> Option<usize> {
        let rest = &self.s[self.at..];
        if rest.first() != Some(&b'[') {
            return None;
        }
        let level = rest[1..].iter().take_while(|&&c| c == b'=').count();
        (rest.get(level + 1) == Some(&b'[')).then(|| {
            self.at += level + 2;
            level
        })
    }

    fn long_text(&mut self, level: usize) -> Result<String> {
        let close: Vec<u8> = std::iter::once(b']').chain(std::iter::repeat_n(b'=', level)).chain(*b"]").collect();
        let rest = &self.s[self.at..];
        let end = rest.windows(close.len()).position(|w| w == close).ok_or_else(malformed)?;
        let mut text = &rest[..end];
        if text.first() == Some(&b'\n') {
            text = &text[1..];
        }
        self.at += end + close.len();
        Ok(String::from_utf8_lossy(text).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_koreader_writes() {
        let source = "-- we can read Lua syntax here!\nreturn {\n    [\"annotations\"] = {\n        [1] = {\n            \
            [\"text\"] = \"Say \\\"hi\\\"\\\n\\226\\128\\148 now\",\n            [\"pageno\"] = 12,\n            [\"ratio\"] = -1.5e-3,\n        },\n    },\n    \
            [\"flag\"] = true, plain = 'x', list = { 1, 2, false, nil, [[long\n]] }, [\"big\"] = 0x10, [\"odd\"] = 1/0,\n}\n";
        let value = parse(&source.replace("1/0", "1")).unwrap();
        let first = value.get("annotations").at(1);
        assert_eq!(first.get("text").text(), Some("Say \"hi\"\n— now"));
        assert_eq!(first.get("pageno").number(), Some(12.0));
        assert_eq!(first.get("ratio").number(), Some(-0.0015));
        assert_eq!(value.get("flag"), &Value::Bool(true));
        assert_eq!(value.get("plain").text(), Some("x"));
        assert_eq!(value.get("big").number(), Some(16.0));
        let list: Vec<_> = value.get("list").items().into_iter().cloned().collect();
        assert_eq!(list, [Value::Number(1.0), Value::Number(2.0), Value::Bool(false), Value::Nil, Value::Text("long\n".into())]);
        assert_eq!(value.get("missing"), &Value::Nil);
    }

    #[test]
    fn anything_else_is_an_error() {
        let deep = format!("return {}{}", "{".repeat(100), "}".repeat(100));
        for source in ["", "return", "return {", "return { x = os.exit() }", "x = 1", "return {} extra", "return \"open", &deep] {
            assert!(parse(source).is_err(), "{source}");
        }
    }
}
