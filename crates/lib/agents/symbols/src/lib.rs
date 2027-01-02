//! Rust items of a text, found by a token scanner rather than a parser: each `fn`, `struct`, `enum`,
//! `union`, `trait`, `type`, `const`, `static`, `mod`, `macro_rules!` and `impl` with its lines, at the
//! top, in inline modules and in impl and trait blocks; and the names on each line, keywords left out.
use std::ops::Range;

/// One item: its path of names, what declares it, and its lines, counted from 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    pub kind: Kind,
    pub first: u64,
    pub keyword_line: u64,
    pub last: u64,
}

/// The keyword an item is declared with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Fn,
    Struct,
    Enum,
    Union,
    Trait,
    Type,
    Const,
    Static,
    Mod,
    Macro,
    Impl,
}

impl Kind {
    fn of(word: &str) -> Option<Kind> {
        Some(match word {
            "fn" => Kind::Fn,
            "struct" => Kind::Struct,
            "enum" => Kind::Enum,
            "union" => Kind::Union,
            "trait" => Kind::Trait,
            "type" => Kind::Type,
            "const" => Kind::Const,
            "static" => Kind::Static,
            "mod" => Kind::Mod,
            "macro_rules" => Kind::Macro,
            "impl" => Kind::Impl,
            _ => return None,
        })
    }

    pub fn keyword(self) -> &'static str {
        match self {
            Kind::Fn => "fn",
            Kind::Struct => "struct",
            Kind::Enum => "enum",
            Kind::Union => "union",
            Kind::Trait => "trait",
            Kind::Type => "type",
            Kind::Const => "const",
            Kind::Static => "static",
            Kind::Mod => "mod",
            Kind::Macro => "macro_rules!",
            Kind::Impl => "impl",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Lexeme {
    Word(String),
    Mark(char),
    Doc,
}

struct Token {
    lexeme: Lexeme,
    line: u64,
    at: usize,
}

const KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while",
];

fn word_char(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

fn string(chars: &[char], mut at: usize, raw: Option<usize>, line: &mut u64) -> usize {
    while let Some(&c) = chars.get(at) {
        if c == '\n' {
            *line += 1;
        }
        match (c, raw) {
            ('\\', None) => {
                if chars.get(at + 1) == Some(&'\n') {
                    *line += 1;
                }
                at += 2;
                continue;
            }
            ('"', None) => return at + 1,
            ('"', Some(hashes)) if (1..=hashes).all(|n| chars.get(at + n) == Some(&'#')) => {
                return at + 1 + hashes;
            }
            _ => {}
        }
        at += 1;
    }
    at
}

fn quote(chars: &[char], at: usize) -> usize {
    match (chars.get(at + 1), chars.get(at + 2)) {
        (Some('\\'), _) => {
            let mut end = at + 3;
            while chars.get(end).is_some_and(|&c| c != '\'' && c != '\n') {
                end += 1;
            }
            end + 1
        }
        (Some(_), Some('\'')) => at + 3,
        _ => {
            let mut end = at + 1;
            while chars.get(end).copied().is_some_and(word_char) {
                end += 1;
            }
            end
        }
    }
}

fn comment(chars: &[char], mut at: usize, line: &mut u64) -> usize {
    let mut depth = 0usize;
    while let Some(&c) = chars.get(at) {
        match (c, chars.get(at + 1)) {
            ('/', Some('*')) => {
                depth += 1;
                at += 2;
            }
            ('*', Some('/')) => {
                depth -= 1;
                at += 2;
                if depth == 0 {
                    return at;
                }
            }
            ('\n', _) => {
                *line += 1;
                at += 1;
            }
            _ => at += 1,
        }
    }
    at
}

fn tokens(text: &str) -> Vec<Token> {
    let chars: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    let mut line = 1;
    let mut at = 0;
    while let Some(&c) = chars.get(at) {
        let next = chars.get(at + 1).copied();
        match c {
            '\n' => {
                line += 1;
                at += 1;
            }
            c if c.is_whitespace() => at += 1,
            '/' if next == Some('/') => {
                let doc = chars.get(at + 2) == Some(&'/') && chars.get(at + 3) != Some(&'/');
                if doc {
                    found.push(Token {
                        lexeme: Lexeme::Doc,
                        line,
                        at,
                    });
                }
                while chars.get(at).is_some_and(|&c| c != '\n') {
                    at += 1;
                }
            }
            '/' if next == Some('*') => {
                let doc = chars.get(at + 2) == Some(&'*')
                    && !matches!(chars.get(at + 3), Some('*' | '/'));
                if doc {
                    found.push(Token {
                        lexeme: Lexeme::Doc,
                        line,
                        at,
                    });
                }
                at = comment(&chars, at, &mut line);
            }
            '"' => at = string(&chars, at + 1, None, &mut line),
            '\'' => at = quote(&chars, at),
            c if word_char(c) => {
                let start = at;
                while chars.get(at).copied().is_some_and(word_char) {
                    at += 1;
                }
                let word: String = chars[start..at].iter().collect();
                let raw = matches!(word.as_str(), "r" | "br" | "cr");
                let hashes = chars[at..].iter().take_while(|&&c| c == '#').count();
                let prefixed_string = hashes == 0 && matches!(word.as_str(), "b" | "c");
                let byte_char = hashes == 0 && word == "b";
                let raw_identifier = |c: char| word == "r" && hashes == 1 && word_char(c);
                match chars.get(at + hashes) {
                    Some('"') if raw => {
                        at = string(&chars, at + hashes + 1, Some(hashes), &mut line);
                    }
                    Some('"') if prefixed_string => {
                        at = string(&chars, at + 1, None, &mut line);
                    }
                    Some('\'') if byte_char => at = quote(&chars, at),
                    Some(&c) if raw_identifier(c) => {
                        let start = at + 1;
                        at = start;
                        while chars.get(at).copied().is_some_and(word_char) {
                            at += 1;
                        }
                        found.push(Token {
                            lexeme: Lexeme::Word(chars[start..at].iter().collect()),
                            line,
                            at: start,
                        });
                    }
                    _ => found.push(Token {
                        lexeme: Lexeme::Word(word),
                        line,
                        at: start,
                    }),
                }
            }
            c => {
                found.push(Token {
                    lexeme: Lexeme::Mark(c),
                    line,
                    at,
                });
                at += 1;
            }
        }
    }
    found
}

struct Scan<'a> {
    tokens: &'a [Token],
    at: usize,
    items: Vec<Item>,
}

impl<'a> Scan<'a> {
    fn word(&self, at: usize) -> Option<&'a str> {
        let tokens: &'a [Token] = self.tokens;
        match &tokens.get(at)?.lexeme {
            Lexeme::Word(word) => Some(word),
            _ => None,
        }
    }

    fn mark(&self, at: usize) -> Option<char> {
        match self.tokens.get(at)?.lexeme {
            Lexeme::Mark(mark) => Some(mark),
            _ => None,
        }
    }

    fn group(&self, mut at: usize) -> usize {
        let mut depth = 0usize;
        while at < self.tokens.len() {
            match self.mark(at) {
                Some('(' | '[' | '{') => depth += 1,
                Some(')' | ']' | '}') => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return at + 1;
                    }
                }
                _ => {}
            }
            at += 1;
        }
        at
    }

    fn level(&mut self, prefix: &str) {
        let tokens = self.tokens;
        while let Some(token) = tokens.get(self.at) {
            if token.lexeme == Lexeme::Mark('}') {
                self.at += 1;
                return;
            }
            self.statement(prefix);
        }
    }

    fn statement(&mut self, prefix: &str) {
        let tokens = self.tokens;
        let mut first = None;
        while let Some(token) = tokens.get(self.at) {
            let line = token.line;
            match &token.lexeme {
                Lexeme::Mark('}') => return,
                Lexeme::Mark(';') => {
                    self.at += 1;
                    return;
                }
                Lexeme::Mark('#') if self.mark(self.at + 1) == Some('!') => {
                    self.at += 2;
                    if self.mark(self.at) == Some('[') {
                        self.at = self.group(self.at);
                    }
                    return;
                }
                Lexeme::Mark('#') => {
                    first.get_or_insert(line);
                    self.at += 1;
                    if self.mark(self.at) == Some('[') {
                        self.at = self.group(self.at);
                    }
                }
                Lexeme::Mark('{') => {
                    self.at = self.group(self.at);
                    return;
                }
                Lexeme::Mark('(' | '[') => {
                    first.get_or_insert(line);
                    self.at = self.group(self.at);
                }
                Lexeme::Word(word) => {
                    let first = *first.get_or_insert(line);
                    if self.item(word, prefix, first) {
                        return;
                    }
                    self.at += 1;
                }
                Lexeme::Doc | Lexeme::Mark(_) => {
                    first.get_or_insert(line);
                    self.at += 1;
                }
            }
        }
    }

    fn named(&self, word: &str) -> Option<(String, Option<String>)> {
        let at = self.at;
        match word {
            "impl" => {
                let (head, outer) = self.impl_head(at + 1);
                Some((format!("impl {head}"), Some(outer)))
            }
            "macro_rules" if self.mark(at + 1) == Some('!') => {
                Some((self.word(at + 2)?.to_owned(), None))
            }
            "const"
                if matches!(
                    self.word(at + 1),
                    Some("fn" | "unsafe" | "async" | "extern")
                ) =>
            {
                None
            }
            "union" if !matches!(self.mark(at + 2), Some('{' | '<')) => None,
            "fn" | "struct" | "enum" | "union" | "trait" | "type" | "const" | "static" | "mod" => {
                let skip = usize::from(word == "static" && self.word(at + 1) == Some("mut"));
                let name = self.word(at + 1 + skip)?.to_owned();
                let inner = matches!(word, "trait" | "mod").then(|| name.clone());
                Some((name, inner))
            }
            _ => None,
        }
    }

    fn item(&mut self, word: &str, prefix: &str, first: u64) -> bool {
        let Some((kind, (name, inner))) = Kind::of(word).zip(self.named(word)) else {
            return false;
        };
        let to_semicolon = matches!(word, "const" | "static" | "type");
        let index = self.items.len();
        self.items.push(Item {
            name: format!("{prefix}{name}"),
            kind,
            first,
            keyword_line: self.tokens[self.at].line,
            last: first,
        });
        let mut at = self.at + 1;
        let mut angle = 0usize;
        while at < self.tokens.len() {
            let opens_body = !to_semicolon && angle == 0;
            match self.mark(at) {
                Some(';') => {
                    at += 1;
                    break;
                }
                Some('<') => {
                    angle += 1;
                    at += 1;
                }
                Some('>') => {
                    if !self.arrow(at) {
                        angle = angle.saturating_sub(1);
                    }
                    at += 1;
                }
                Some('{') if opens_body => {
                    at = match &inner {
                        Some(outer) => {
                            self.at = at + 1;
                            self.level(&format!("{prefix}{outer}::"));
                            self.at
                        }
                        None => self.group(at),
                    };
                    break;
                }
                Some('(' | '[' | '{') => at = self.group(at),
                _ => at += 1,
            }
        }
        self.at = at;
        if let Some(end) = at.checked_sub(1).and_then(|end| self.tokens.get(end)) {
            self.items[index].last = end.line;
        }
        true
    }

    fn arrow(&self, at: usize) -> bool {
        at.checked_sub(1).and_then(|at| self.mark(at)) == Some('-')
    }

    fn spelled_group(&self, from: usize, to: usize) -> String {
        let mut text = String::new();
        let mut spaced = false;
        for token in &self.tokens[from..to] {
            match &token.lexeme {
                Lexeme::Word(word) => {
                    let apart = spaced || text.ends_with(word_char);
                    if apart {
                        text.push(' ');
                    }
                    text.push_str(word);
                    spaced = false;
                }
                Lexeme::Mark(mark @ (',' | ';')) => {
                    text.push(*mark);
                    spaced = true;
                }
                Lexeme::Mark(mark) => {
                    let opens_apart = spaced && matches!(*mark, '(' | '[' | '&');
                    if opens_apart {
                        text.push(' ');
                    }
                    text.push(*mark);
                    spaced = false;
                }
                Lexeme::Doc => {}
            }
        }
        text
    }

    fn impl_head(&self, mut at: usize) -> (String, String) {
        let mut angle = 0usize;
        let mut head = String::new();
        let mut outer = String::new();
        while let Some(token) = self.tokens.get(at) {
            let outside_angles = angle == 0;
            let at_where = outside_angles && self.word(at) == Some("where");
            let at_path = outside_angles && self.mark(at + 1) == Some(':');
            let joins_head = !head.is_empty() && !head.ends_with("::");
            match &token.lexeme {
                Lexeme::Mark('{' | ';') if outside_angles => break,
                _ if at_where => break,
                Lexeme::Mark('<') => angle += 1,
                Lexeme::Mark('>') if !self.arrow(at) => angle = angle.saturating_sub(1),
                Lexeme::Mark('(' | '[') if angle == 0 => {
                    let end = self.group(at);
                    let group = self.spelled_group(at, end);
                    if joins_head {
                        head.push(' ');
                    }
                    head.push_str(&group);
                    outer = group;
                    at = end;
                    continue;
                }
                Lexeme::Mark('(' | '[') => {
                    at = self.group(at);
                    continue;
                }
                Lexeme::Mark(':') if at_path => {
                    head.push_str("::");
                    at += 2;
                    continue;
                }
                Lexeme::Mark('!') if angle == 0 => {
                    if !head.is_empty() {
                        head.push(' ');
                    }
                    head.push('!');
                }
                Lexeme::Word(word) if outside_angles => {
                    let spaced_word = joins_head && !head.ends_with('!');
                    if spaced_word {
                        head.push(' ');
                    }
                    head.push_str(word);
                    outer = word.clone();
                }
                _ => {}
            }
            at += 1;
        }
        (head, outer)
    }
}

pub fn items(text: &str) -> Vec<Item> {
    let tokens = tokens(text);
    let mut scan = Scan {
        tokens: &tokens,
        at: 0,
        items: Vec::new(),
    };
    while scan.at < tokens.len() {
        scan.level("");
    }
    scan.items
}

pub fn names(text: &str) -> Vec<Vec<Range<usize>>> {
    let bytes: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
    let starts: Vec<usize> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    let mut lines = vec![Vec::new(); starts.len()];
    for token in tokens(text) {
        let Lexeme::Word(word) = token.lexeme else {
            continue;
        };
        let named = word.chars().any(char::is_alphanumeric)
            && !word.starts_with(|c: char| c.is_ascii_digit())
            && !KEYWORDS.contains(&word.as_str());
        let line = usize::try_from(token.line - 1).unwrap_or(usize::MAX);
        let (Some(row), Some(&from), Some(&start)) =
            (lines.get_mut(line), bytes.get(token.at), starts.get(line))
        else {
            continue;
        };
        if named && from >= start {
            row.push(from - start..from - start + word.len());
        }
    }
    lines
}

pub fn spelled(name: &str) -> String {
    let mut angle = 0usize;
    let mut kept = String::new();
    let mut before = ' ';
    for c in name.chars() {
        match c {
            '<' => angle += 1,
            '>' if before != '-' => angle = angle.saturating_sub(1),
            c if angle == 0 => kept.push(c),
            _ => {}
        }
        before = c;
    }
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn canon(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut kept = String::new();
    for (at, &c) in chars.iter().enumerate() {
        let between_words = at > 0
            && chars.get(at + 1).copied().is_some_and(word_char)
            && kept.ends_with(word_char);
        let one_space = between_words && !kept.ends_with(' ');
        if !c.is_whitespace() {
            kept.push(c);
        } else if one_space {
            kept.push(' ');
        }
    }
    kept
}

/// What a name finds among a text's items.
#[derive(Debug, PartialEq, Eq)]
pub enum Lookup<'a> {
    /// the name spells nothing once generics and spaces are left out
    Unnamed,
    /// the items the whole name names, one or several
    Named(Vec<&'a Item>),
    /// no item has the whole name: the items whose last part it is
    Ending(Vec<&'a Item>),
}

pub fn lookup<'a>(items: &'a [Item], name: &str) -> Lookup<'a> {
    let wanted = canon(&spelled(name));
    if wanted.is_empty() {
        return Lookup::Unnamed;
    }
    let named: Vec<&Item> = items
        .iter()
        .filter(|item| canon(&item.name) == wanted)
        .collect();
    if !named.is_empty() {
        return Lookup::Named(named);
    }
    let tail = wanted.rsplit("::").next().unwrap_or(&wanted);
    Lookup::Ending(
        items
            .iter()
            .filter(|item| canon(&item.name).rsplit("::").next() == Some(tail))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r##"//! A header.
#![allow(dead_code)]
use std::fmt;

/** The config. */
#[derive(Debug)]
pub struct Config {
    name: String,
}

pub struct Pair(u8, u8);

impl Config {
    pub fn new(name: &str) -> Config {
        let brace = "}";
        let raw = r#"} "{ "#;
        let open = '{';
        Config { name: name.into() }
    }

    fn named<'a>(&'a self) -> &'a str {
        /* a } in /* a nested */ comment */
        &self.name
    }
}

impl<T: fmt::Debug> fmt::Display for Wrap<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.0)
    }
}

const LIMIT: [u8; 2] = [1, 2];

macro_rules! twice {
    ($e:expr) => { $e; $e };
}

#[cfg(test)]
mod tests {
    fn new() {}
}

#[cfg(unix)]
fn native() {}
#[cfg(not(unix))]
fn native() {}
"##;

    fn outline(text: &str) -> Vec<(String, u64, u64)> {
        items(text)
            .into_iter()
            .map(|item| (item.name, item.first, item.last))
            .collect()
    }

    #[test]
    fn every_item_kind_is_found_with_its_attributes_and_its_end_past_strings_chars_and_comments() {
        let expected = [
            ("Config", 5, 9),
            ("Pair", 11, 11),
            ("impl Config", 13, 25),
            ("Config::new", 14, 19),
            ("Config::named", 21, 24),
            ("impl fmt::Display for Wrap", 27, 31),
            ("Wrap::fmt", 28, 30),
            ("LIMIT", 33, 33),
            ("twice", 35, 37),
            ("tests", 39, 42),
            ("tests::new", 41, 41),
            ("native", 44, 45),
            ("native", 46, 47),
        ];
        let expected: Vec<(String, u64, u64)> = expected
            .into_iter()
            .map(|(name, first, last)| (name.to_owned(), first, last))
            .collect();
        assert_eq!(outline(FIXTURE), expected);
    }

    fn names(found: &[&Item]) -> Vec<(String, u64)> {
        found
            .iter()
            .map(|item| (item.name.clone(), item.first))
            .collect()
    }

    #[test]
    fn each_item_says_its_keyword_and_the_line_it_is_on() {
        let all = items(FIXTURE);
        let seen: Vec<(&str, Kind, u64)> = all
            .iter()
            .map(|item| (item.name.as_str(), item.kind, item.keyword_line))
            .collect();
        assert_eq!(seen[0], ("Config", Kind::Struct, 7));
        assert_eq!(seen[2], ("impl Config", Kind::Impl, 13));
        assert_eq!(seen[3], ("Config::new", Kind::Fn, 14));
        assert_eq!(seen[7], ("LIMIT", Kind::Const, 33));
        assert_eq!(seen[8], ("twice", Kind::Macro, 35));
        assert_eq!(seen[9], ("tests", Kind::Mod, 40));
    }

    #[test]
    fn a_name_finds_its_items_with_generics_left_out_else_those_it_ends() {
        let all = items(FIXTURE);
        let Lookup::Named(display) = lookup(&all, " impl  fmt::Display for Wrap<T> ") else {
            panic!("impl Display is named");
        };
        assert_eq!(
            names(&display),
            [("impl fmt::Display for Wrap".to_owned(), 27)]
        );
        let Lookup::Named(twice) = lookup(&all, "native") else {
            panic!("native is named twice");
        };
        assert_eq!(
            names(&twice),
            [("native".to_owned(), 44), ("native".to_owned(), 46)]
        );
        let Lookup::Ending(near) = lookup(&all, "new") else {
            panic!("no item is named new alone");
        };
        assert_eq!(
            names(&near),
            [
                ("Config::new".to_owned(), 14),
                ("tests::new".to_owned(), 41)
            ]
        );
        assert_eq!(lookup(&all, "missing"), Lookup::Ending(Vec::new()));
        assert_eq!(lookup(&all, "<T>"), Lookup::Unnamed);
    }

    #[test]
    fn a_const_generic_block_opens_no_body_and_a_grouped_self_type_names_its_impl() {
        let text = "impl<const N: usize> G<{ N }> {\n    fn n() -> usize {\n        N\n    }\n}\nfn f<const N: usize>() -> Foo<{ N }> {\n    Foo\n}\nimpl Described for () {\n    fn tools() {}\n}\nimpl<const N: usize> KeyCodec for [u8; N] {}\nimpl KeyCodec for () {}\nimpl Pair for (u8, &str) {}\n";
        let expected: Vec<(String, u64, u64)> = [
            ("impl G", 1, 5),
            ("G::n", 2, 4),
            ("f", 6, 8),
            ("impl Described for ()", 9, 11),
            ("()::tools", 10, 10),
            ("impl KeyCodec for [u8; N]", 12, 12),
            ("impl KeyCodec for ()", 13, 13),
            ("impl Pair for (u8, &str)", 14, 14),
        ]
        .into_iter()
        .map(|(name, first, last)| (name.to_owned(), first, last))
        .collect();
        assert_eq!(outline(text), expected);
        let all = items(text);
        let Lookup::Named(array) = lookup(&all, "impl KeyCodec for [u8;N]") else {
            panic!("the array's impl is named");
        };
        assert_eq!((array[0].first, array[0].last), (12, 12));
        let Lookup::Named(grouped) = lookup(&all, "impl G<{ N }>") else {
            panic!("impl G is named");
        };
        assert_eq!(grouped[0].last, 5);
    }

    #[test]
    fn names_are_the_identifiers_outside_strings_comments_and_keywords() {
        let text = "let s = \"in string\"; call(2x, _y, _) // note\nlet café = r#naïve; /* one\nmore */ done(b\"x\", 'c', 'a)";
        let rows: Vec<&str> = text.split('\n').collect();
        let named: Vec<Vec<&str>> = super::names(text)
            .into_iter()
            .zip(&rows)
            .map(|(ranges, row)| ranges.into_iter().map(|range| &row[range]).collect())
            .collect();
        assert_eq!(
            named,
            [vec!["s", "call", "_y"], vec!["café", "naïve"], vec!["done"]]
        );
    }

    #[test]
    fn raw_identifiers_byte_strings_and_lifetimes_do_not_open_or_close_an_item() {
        let text = "fn r#match() {}\nconst B: &[u8] = b\"}\";\nstatic C: &str = br#\"{\"#;\nstruct L<'a>(&'a u8, char);\nconst Q: u8 = b'{';\nfn last() {}\n";
        let expected: Vec<(String, u64, u64)> = [
            ("match", 1, 1),
            ("B", 2, 2),
            ("C", 3, 3),
            ("L", 4, 4),
            ("Q", 5, 5),
            ("last", 6, 6),
        ]
        .into_iter()
        .map(|(name, first, last)| (name.to_owned(), first, last))
        .collect();
        assert_eq!(outline(text), expected);
    }
}
