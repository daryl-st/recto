//! The small part of CSS that matters for books: alignment, emphasis, indents
//! and spacing. Anything else is ignored on purpose.

use crate::model::Align;
use crate::xml::Element;
use std::collections::HashMap;

/// A property that was not set is `None`, so the reader's defaults apply.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Declarations {
    pub align: Option<Align>,
    pub italic: Option<bool>,
    pub bold: Option<bool>,
    pub small_caps: Option<bool>,
    pub underline: Option<bool>,
    pub strike: Option<bool>,
    pub raised: Option<Raised>,
    pub hidden: Option<bool>,
    pub block: Option<bool>,
    pub page_break: Option<bool>,
    /// Relative to the parent.
    pub scale: Option<f32>,
    /// Lengths are in em.
    pub indent: Option<f32>,
    pub top: Option<f32>,
    pub bottom: Option<f32>,
    pub left: Option<f32>,
    pub right: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Raised {
    No,
    Super,
    Sub,
}

impl Declarations {
    fn overlay(&mut self, other: &Declarations) {
        macro_rules! take {
            ($($field:ident),*) => { $(if other.$field.is_some() { self.$field = other.$field; })* };
        }
        take!(
            align, italic, bold, small_caps, underline, strike, raised, hidden, block, page_break, scale, indent, top,
            bottom, left, right
        );
    }

    pub fn parse(source: &str) -> Self {
        let mut out = Self::default();
        for declaration in strip_comments(source).split(';') {
            if let Some((name, value)) = declaration.split_once(':') {
                let value = value.split('!').next().unwrap_or_default().trim().to_ascii_lowercase();
                out.set(name.trim().to_ascii_lowercase().as_str(), &value);
            }
        }
        out
    }

    fn set(&mut self, name: &str, value: &str) {
        match name {
            "text-align" => {
                self.align = match value {
                    "left" | "start" => Some(Align::Start),
                    "right" | "end" => Some(Align::End),
                    "center" | "-webkit-center" => Some(Align::Center),
                    "justify" => Some(Align::Justify),
                    _ => return,
                }
            }
            "font-style" => self.italic = Some(matches!(value, "italic" | "oblique")),
            "font-weight" => {
                self.bold = Some(matches!(value, "bold" | "bolder") || value.parse::<u32>().is_ok_and(|w| w >= 600));
            }
            "font-variant" | "font-variant-caps" => self.small_caps = Some(value.contains("small-caps")),
            "text-decoration" | "text-decoration-line" => {
                self.underline = Some(value.contains("underline"));
                self.strike = Some(value.contains("line-through"));
            }
            "vertical-align" => {
                self.raised = Some(match value {
                    "super" | "text-top" => Raised::Super,
                    "sub" => Raised::Sub,
                    _ => Raised::No,
                });
            }
            "display" => {
                self.hidden = Some(value == "none");
                self.block = Some(matches!(value, "block" | "list-item" | "table"));
            }
            "page-break-before" | "break-before" => self.page_break = Some(matches!(value, "always" | "page")),
            "font-size" => {
                self.scale = match value {
                    "smaller" | "small" => Some(0.83),
                    "x-small" | "xx-small" => Some(0.7),
                    "larger" | "large" => Some(1.2),
                    "x-large" => Some(1.5),
                    "xx-large" => Some(1.8),
                    // Absolute sizes say nothing once the reader picks a size.
                    _ => relative(value),
                };
            }
            "text-indent" => self.indent = length(value).map(|v| v.clamp(-4.0, 6.0)),
            "margin-top" => self.top = margin(value),
            "margin-bottom" => self.bottom = margin(value),
            "margin-left" | "margin-inline-start" => self.left = margin(value),
            "margin-right" | "margin-inline-end" => self.right = margin(value),
            "margin" => {
                let sides: Vec<_> = value.split_whitespace().map(margin).collect();
                let pick = |i: usize, j: usize, k: usize| *sides.get(i).or(sides.get(j)).or(sides.get(k)).unwrap_or(&None);
                self.top = pick(0, 0, 0);
                self.right = pick(1, 0, 0);
                self.bottom = pick(2, 0, 0);
                self.left = pick(3, 1, 0);
            }
            _ => {}
        }
    }
}

fn number(value: &str, unit: &str) -> Option<f32> {
    value.strip_suffix(unit)?.trim().parse::<f32>().ok().filter(|v| v.is_finite())
}

fn relative(value: &str) -> Option<f32> {
    number(value, "rem").or_else(|| number(value, "em")).or_else(|| number(value, "%").map(|v| v / 100.0))
}

fn length(value: &str) -> Option<f32> {
    if value == "0" {
        return Some(0.0);
    }
    number(value, "rem")
        .or_else(|| number(value, "em"))
        .or_else(|| number(value, "ex").map(|v| v / 2.0))
        .or_else(|| number(value, "px").map(|v| v / 16.0))
        .or_else(|| number(value, "pt").map(|v| v / 12.0))
        // A phone line is roughly twenty em wide.
        .or_else(|| number(value, "%").map(|v| v / 5.0))
}

fn margin(value: &str) -> Option<f32> {
    length(value).map(|v| v.clamp(0.0, 6.0))
}

#[derive(Debug, Default)]
struct Compound {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
    /// The compound to the left must be the direct parent.
    parent_only: bool,
}

impl Compound {
    fn matches(&self, element: &Element) -> bool {
        self.tag.as_ref().is_none_or(|t| *t == element.name)
            && self.id.as_ref().is_none_or(|i| element.attr("id") == Some(i))
            && self.classes.iter().all(|c| element.attr("class").is_some_and(|l| l.split_whitespace().any(|w| w == c)))
    }
}

#[derive(Debug)]
struct Rule {
    /// The element's own compound first, then outward.
    selector: Vec<Compound>,
    specificity: (usize, usize, usize),
    declarations: usize,
}

#[derive(Debug, Default)]
pub struct StyleSheet {
    rules: Vec<Rule>,
    declarations: Vec<Declarations>,
    /// Rules by the rarest thing their last compound names.
    by_key: HashMap<String, Vec<usize>>,
}

const MAX_RULES: usize = 20_000;

impl StyleSheet {
    pub fn parse(source: &str) -> Self {
        let mut sheet = Self::default();
        sheet.read(&strip_comments(source), 0);
        sheet
    }

    fn read(&mut self, source: &str, depth: usize) {
        let mut rest = source;
        while let Some(stop) = rest.find(['{', ';']) {
            let prelude = rest[..stop].trim();
            if rest.as_bytes()[stop] == b';' {
                // `@import` and `@charset`; stray semicolons.
                rest = &rest[stop + 1..];
                continue;
            }
            let body_start = stop + 1;
            let end = block_end(&rest[body_start..]).map_or(rest.len(), |e| body_start + e);
            let body = &rest[body_start..end];
            if let Some(at) = prelude.strip_prefix('@') {
                let at = at.to_ascii_lowercase();
                let is_screen = at.starts_with("media") && (at.contains("screen") || at.contains("all")) && !at.contains("not ");
                if is_screen && depth < 4 {
                    self.read(body, depth + 1);
                }
            } else {
                self.add(prelude, body);
            }
            rest = rest.get(end + 1..).unwrap_or_default();
        }
    }

    fn add(&mut self, selectors: &str, body: &str) {
        let declarations = Declarations::parse(body);
        if declarations == Declarations::default() || self.rules.len() >= MAX_RULES {
            return;
        }
        let index = self.declarations.len();
        self.declarations.push(declarations);
        for selector in selectors.split(',').filter_map(parse_selector) {
            let own = &selector[0];
            let key = own
                .id
                .as_ref()
                .map(|i| format!("#{i}"))
                .or_else(|| own.classes.first().map(|c| format!(".{c}")))
                .or_else(|| own.tag.clone())
                .unwrap_or_else(|| "*".to_owned());
            let specificity = selector.iter().fold((0, 0, 0), |(a, b, c), s| {
                (a + usize::from(s.id.is_some()), b + s.classes.len(), c + usize::from(s.tag.is_some()))
            });
            self.by_key.entry(key).or_default().push(self.rules.len());
            self.rules.push(Rule { selector, specificity, declarations: index });
        }
    }

    /// Rules that apply, as (specificity, order, declarations).
    fn collect<'a>(
        &'a self,
        element: &Element,
        ancestors: &[&Element],
        order: usize,
        out: &mut Vec<((usize, usize, usize), usize, &'a Declarations)>,
    ) {
        if self.rules.is_empty() {
            return;
        }
        let mut consider = |key: &str| {
            for &i in self.by_key.get(key).into_iter().flatten() {
                let rule = &self.rules[i];
                if applies(&rule.selector, element, ancestors) {
                    out.push((rule.specificity, order + i, &self.declarations[rule.declarations]));
                }
            }
        };
        consider("*");
        consider(&element.name);
        if let Some(id) = element.attr("id") {
            consider(&format!("#{id}"));
        }
        for class in element.attr("class").into_iter().flat_map(str::split_whitespace) {
            consider(&format!(".{class}"));
        }
    }
}

/// `ancestors` runs from the root to the parent.
pub fn resolve(sheets: &[std::sync::Arc<StyleSheet>], element: &Element, ancestors: &[&Element]) -> Declarations {
    let mut matched = Vec::new();
    for (i, sheet) in sheets.iter().enumerate() {
        sheet.collect(element, ancestors, i * MAX_RULES * 2, &mut matched);
    }
    matched.sort_by_key(|(specificity, order, _)| (*specificity, *order));
    let mut out = Declarations::default();
    for (_, _, declarations) in matched {
        out.overlay(declarations);
    }
    if let Some(style) = element.attr("style") {
        out.overlay(&Declarations::parse(style));
    }
    out
}

fn applies(selector: &[Compound], element: &Element, ancestors: &[&Element]) -> bool {
    if !selector[0].matches(element) {
        return false;
    }
    let mut remaining = ancestors;
    for i in 1..selector.len() {
        if selector[i - 1].parent_only {
            match remaining.split_last() {
                Some((parent, rest)) if selector[i].matches(parent) => remaining = rest,
                _ => return false,
            }
        } else {
            match remaining.iter().rposition(|a| selector[i].matches(a)) {
                Some(found) => remaining = &remaining[..found],
                None => return false,
            }
        }
    }
    true
}

/// `None` for selectors outside the subset, such as `:hover` or `a + b`.
fn parse_selector(source: &str) -> Option<Vec<Compound>> {
    let spaced = source.replace('>', " > ");
    let mut out: Vec<Compound> = Vec::new();
    let mut child = false;
    for part in spaced.split_whitespace() {
        if part == ">" {
            child = true;
            continue;
        }
        if !part.chars().all(|c| c.is_alphanumeric() || "-_.#*|".contains(c)) {
            return None;
        }
        let mut compound = Compound { parent_only: std::mem::take(&mut child), ..Default::default() };
        let names = part.find(['.', '#']).unwrap_or(part.len());
        let tag = part[..names].rsplit('|').next().unwrap_or_default();
        if !tag.is_empty() && tag != "*" {
            compound.tag = Some(tag.to_ascii_lowercase());
        }
        let mut rest = &part[names..];
        while let Some(kind) = rest.chars().next() {
            let end = rest[1..].find(['.', '#']).map_or(rest.len(), |e| e + 1);
            let name = &rest[1..end];
            if name.is_empty() {
                return None;
            }
            if kind == '.' { compound.classes.push(name.to_owned()) } else { compound.id = Some(name.to_owned()) }
            rest = &rest[end..];
        }
        out.push(compound);
    }
    out.reverse();
    (!out.is_empty()).then_some(out)
}

/// Offset of the brace that closes a block already entered.
fn block_end(source: &str) -> Option<usize> {
    let (mut depth, mut quote) = (0usize, None);
    for (i, b) in source.bytes().enumerate() {
        match (quote, b) {
            (Some(q), b) if q == b => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') => quote = Some(b),
            (None, b'{') => depth += 1,
            (None, b'}') if depth == 0 => return Some(i),
            (None, b'}') => depth -= 1,
            _ => {}
        }
    }
    None
}

fn strip_comments(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        rest = rest[start + 2..].find("*/").map_or("", |end| &rest[start + 2 + end + 2..]);
    }
    out.push_str(rest);
    // Old books hide style blocks from older browsers.
    out.replace("<!--", "").replace("-->", "")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml;
    use std::sync::Arc;

    fn style_of(css: &str, html: &str) -> Declarations {
        let root = xml::parse_html(html.as_bytes());
        fn walk<'a>(e: &'a Element, path: &mut Vec<&'a Element>) -> bool {
            if e.attr("id") == Some("x") {
                return true;
            }
            path.push(e);
            if e.elements().any(|c| walk(c, path)) {
                return true;
            }
            path.pop();
            false
        }
        let mut path = Vec::new();
        assert!(walk(&root, &mut path));
        let target = path.last().unwrap().elements().find(|e| e.attr("id") == Some("x")).unwrap();
        resolve(&[Arc::new(StyleSheet::parse(css))], target, &path)
    }

    #[test]
    fn cascade_follows_specificity_then_order() {
        let css = "p.a{text-align:right} p{text-align:center; text-indent:2em} .a{text-align:left} p{text-indent:1em}";
        let style = style_of(css, "<body><p id='x' class='b a'>t</p></body>");
        assert_eq!((style.align, style.indent), (Some(Align::End), Some(1.0)));
        assert_eq!(style_of(css, "<body><p id='x' class='a' style='text-align:justify'>t</p></body>").align, Some(Align::Justify));
    }

    #[test]
    fn combinators() {
        let html = "<body><div class='t'><section><p id='x'>t</p></section></div></body>";
        assert!(style_of(".t p{font-style:italic}", html).italic == Some(true));
        assert!(style_of(".t > p{font-style:italic}", html).italic.is_none());
        assert!(style_of("section>p{font-style:italic}", html).italic == Some(true));
        assert!(style_of("p:first-child, h1 + p, p[class]{font-style:italic}", html).italic.is_none());
    }

    #[test]
    fn margins_and_units() {
        let style = Declarations::parse("margin: 1em 5% 16px; text-indent: -99em; font-size: 12px; color: red");
        assert_eq!((style.top, style.right, style.bottom, style.left), (Some(1.0), Some(1.0), Some(1.0), Some(1.0)));
        assert_eq!((style.indent, style.scale), (Some(-4.0), None));
        assert_eq!(Declarations::parse("margin: 0 auto").left, None);
        assert_eq!(Declarations::parse("text-indent: NaNem").indent, None);
    }

    #[test]
    fn at_rules_comments_and_damage() {
        let html = "<body><p id='x'>t</p></body>";
        let css = "@charset 'x'; @font-face{src:url('a}b')} /* p{text-align:left} */ @media print{p{text-align:left}} @media screen{p{text-align:center}} p{";
        assert_eq!(style_of(css, html).align, Some(Align::Center));
        for broken in ["}", "{", "p{{}", "@media{", "/*", "p{a:b", ".{}", "#{x:y}", "é{é:é}", "@", ">{}", "p >{text-indent:0}"] {
            style_of(broken, html);
        }
    }
}
