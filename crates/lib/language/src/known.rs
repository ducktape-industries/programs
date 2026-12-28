//! Every language Unicode's CLDR writes rules for, in known.tsv, which tools/known-languages.py writes.
use crate::Written;

const KNOWN: &str = include_str!("../known.tsv");

fn row(tag: &str) -> Option<Written<'static>> {
    let row = KNOWN
        .lines()
        .find_map(|line| line.strip_prefix(tag)?.strip_prefix('\t'))?;
    let mut fields = row.split('\t');
    let mut next = || fields.next();
    Some(Written {
        between: next()?,
        zero: next()?.parse().ok()?,
        last: next()?.parse().ok()?,
        others: next()?.parse().ok()?,
        least: next()?.parse().ok()?,
        plurals: next()?,
    })
}

/// What the language of `tag` does to a number, its own or that of the wider one it is a part of.
pub fn written(tag: &str) -> Option<Written<'static>> {
    let mut wider = tag;
    loop {
        if let Some(written) = row(wider) {
            return Some(written);
        }
        wider = wider.rsplit_once('-')?.0;
    }
}

/// The one way the tag of a known language is written: `KO_kr` is `ko-KR`. None for a language nobody wrote rules for.
pub fn tag(given: &str) -> Option<String> {
    let mut parts = given.split(['-', '_']);
    let language = parts.next()?.to_ascii_lowercase();
    row(&language)?;
    let written = parts.map(|part| {
        let is_letters = part.bytes().all(|byte| byte.is_ascii_alphabetic());
        let is_a_place = matches!((part.len(), is_letters), (2, true) | (3, false));
        let is_a_part = part.bytes().all(|byte| byte.is_ascii_alphanumeric());
        match (part.len(), is_letters) {
            (4, true) => Some(part[..1].to_ascii_uppercase() + &part[1..].to_ascii_lowercase()),
            _ if is_a_place & is_a_part => Some(part.to_ascii_uppercase()),
            (4..=8, _) if is_a_part => Some(part.to_ascii_lowercase()),
            _ => None,
        }
    });
    let parts: Option<Vec<String>> = std::iter::once(Some(language)).chain(written).collect();
    Some(parts?.join("-"))
}

#[cfg(test)]
mod tests {
    use super::{KNOWN, tag, written};
    use crate::Rules;

    #[test]
    fn every_language_reads_and_gives_each_number_the_form_unicode_gives_it() {
        for line in KNOWN.lines() {
            let tag = line.split('\t').next().unwrap();
            assert!(Rules::read(written(tag).unwrap()).is_ok(), "{line}");
        }
        for line in include_str!("../known-samples.tsv").lines() {
            let [language, form, numbers] = line.split('\t').collect::<Vec<_>>()[..] else {
                panic!("{line}");
            };
            let rules = Rules::read(written(language).unwrap()).unwrap();
            for range in numbers.split(' ') {
                let (from, to) = range.split_once('~').unwrap_or((range, range));
                for number in from.parse::<u64>().unwrap()..=to.parse().unwrap() {
                    let given = format!("{:?}", rules.of_a(number)).to_lowercase();
                    assert_eq!(given, form, "{number} in {language}");
                }
            }
        }
    }

    #[test]
    fn a_language_is_written_one_way() {
        let tags = [
            "ja",
            "KO_kr",
            "zh-hant-tw",
            "es-419",
            "PT-br",
            "ca-valencia",
        ];
        let read = [
            "ja",
            "ko-KR",
            "zh-Hant-TW",
            "es-419",
            "pt-BR",
            "ca-valencia",
        ];
        assert_eq!(tags.map(|given| tag(given).unwrap()), read);
        assert!(
            ["", "xx", "japanese", "ja-", "ja-a b", "ja-한국"]
                .iter()
                .all(|given| tag(given).is_none())
        );
    }

    #[test]
    fn a_place_writes_numbers_its_own_way_and_a_script_as_its_language_does() {
        let said = |tag: &str, number| Rules::read(written(tag).unwrap()).unwrap().written(number);
        assert_eq!(said("en", 1_234_567), "1,234,567");
        assert_eq!(said("en-IN", 1_234_567), "12,34,567");
        assert_eq!(said("es", 1_234), "1234");
        assert_eq!(said("es", 12_345), "12.345");
        assert_eq!(said("es-MX", 1_234), "1,234");
        assert_eq!(said("zh-Hant-TW", 1_234), "1,234");
        assert_eq!(said("fa", 1_204), "۱٬۲۰۴");
    }
}
