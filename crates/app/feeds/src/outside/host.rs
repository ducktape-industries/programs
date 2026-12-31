//! A host as every browser asks for it: in small letters, and one with letters beyond ASCII in punycode
//! (RFC 3492), a label at a time.

const BASE: u32 = 36;
const LEAST: u32 = 1;
const MOST: u32 = 26;
const SKEW: u32 = 38;
const DAMP: u32 = 700;
const FIRST_BIAS: u32 = 72;
const FIRST_LETTER: u32 = 0x80;

/// A host whose label is longer than any there can be stands as it was given.
pub(crate) fn host_in_ascii(host: &str) -> String {
    let host = words::fold(host);
    let label = |label: &str| match label.is_ascii() {
        true => label.to_owned(),
        false => punycode(label).map_or(label.to_owned(), |code| format!("xn--{code}")),
    };
    host.split('.').map(label).collect::<Vec<_>>().join(".")
}

fn digit(value: u32) -> char {
    let of = b"abcdefghijklmnopqrstuvwxyz0123456789";
    char::from(of[value as usize % of.len()])
}

fn adapted(delta: u32, letters: u32, is_first: bool) -> u32 {
    let mut delta = delta / if is_first { DAMP } else { 2 };
    delta += delta / letters;
    let mut bias = 0;
    while delta > ((BASE - LEAST) * MOST) / 2 {
        delta /= BASE - LEAST;
        bias += BASE;
    }
    bias + (BASE - LEAST + 1) * delta / (delta + SKEW)
}

fn punycode(label: &str) -> Option<String> {
    let letters: Vec<u32> = label.chars().map(u32::from).collect();
    let mut code: String = label.chars().filter(char::is_ascii).collect();
    let plain = u32::try_from(code.len()).ok()?;
    if plain > 0 {
        code.push('-');
    }
    let (mut next, mut delta, mut bias) = (FIRST_LETTER, 0u32, FIRST_BIAS);
    let mut written = plain;
    while (written as usize) < letters.len() {
        let least = { letters.iter() }.filter(|letter| **letter >= next).min()?;
        delta = delta.checked_add((least - next).checked_mul(written + 1)?)?;
        next = *least;
        for letter in &letters {
            if *letter < next {
                delta = delta.checked_add(1)?;
            }
            if *letter != next {
                continue;
            }
            let mut left = delta;
            let mut at = BASE;
            loop {
                let from = at.saturating_sub(bias).clamp(LEAST, MOST);
                if left < from {
                    break;
                }
                code.push(digit(from + (left - from) % (BASE - from)));
                left = (left - from) / (BASE - from);
                at += BASE;
            }
            code.push(digit(left));
            bias = adapted(delta, written + 1, written == plain);
            delta = 0;
            written += 1;
        }
        delta = delta.checked_add(1)?;
        next += 1;
    }
    Some(code)
}

#[test]
fn a_host_is_asked_for_in_ascii() {
    let hosts = [
        ("Example.ORG", "example.org"),
        ("bücher.example.org", "xn--bcher-kva.example.org"),
        ("例え.テスト", "xn--r8jz45g.xn--zckzah"),
        ("한국.example.org", "xn--3e0b707e.example.org"),
    ];
    for (given, asked_for) in hosts {
        assert_eq!(host_in_ascii(given), asked_for);
    }
}
