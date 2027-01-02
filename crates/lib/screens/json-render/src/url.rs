//! A link's address as json-render's `sanitizeUrl` (`@json-render/core`, url.ts) admits it: the
//! address when its scheme is safe to open or it names none, with `duck` beside upstream's.
const SCHEMES: [&str; 5] = ["http", "https", "mailto", "tel", "duck"];

fn named(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        "colon" => ':',
        "sol" => '/',
        "period" => '.',
        "plus" => '+',
        "num" => '#',
        "Tab" => '\t',
        "NewLine" => '\n',
        _ => return None,
    })
}

pub(crate) fn safe(href: &str) -> Option<String> {
    let trimmed = href.trim();
    if trimmed.is_empty() {
        return None;
    }
    let normalized = decoded(trimmed)
        .chars()
        .filter(|letter| !(letter.is_control() || *letter == ' '))
        .collect::<String>()
        .to_lowercase();
    let scheme = normalized
        .split_once(':')
        .map(|(scheme, _)| scheme)
        .filter(|scheme| is_scheme(scheme));
    match scheme {
        Some(scheme) if !SCHEMES.contains(&scheme) => None,
        _ => Some(trimmed.to_owned()),
    }
}

fn is_scheme(word: &str) -> bool {
    let mut letters = word.chars();
    let starts = letters
        .next()
        .is_some_and(|letter| letter.is_ascii_lowercase());
    starts
        && letters.all(|letter| {
            letter.is_ascii_lowercase() || letter.is_ascii_digit() || "+.-".contains(letter)
        })
}

fn decoded(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        match entity(after) {
            Some((letter, used)) => {
                out.push(letter);
                rest = &after[used..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn entity(after: &str) -> Option<(char, usize)> {
    if let Some(number) = after.strip_prefix('#') {
        let (digits, radix, mark) = match number.strip_prefix(['x', 'X']) {
            Some(hex) => (hex, 16, 2),
            None => (number, 10, 1),
        };
        let length = digits.chars().take_while(|c| c.is_digit(radix)).count();
        let code = u32::from_str_radix(digits.get(..length).filter(|d| !d.is_empty())?, radix);
        let letter = char::from_u32(code.ok()?)?;
        let closed = usize::from(digits[length..].starts_with(';'));
        return Some((letter, mark + length + closed));
    }
    let length = after
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .count();
    let name = &after[..length];
    let letter = named(name)?;
    after[length..]
        .starts_with(';')
        .then_some((letter, length + 1))
}
