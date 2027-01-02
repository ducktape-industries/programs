//! The languages a page is offered in, from languages.tsv: what each is called by who speaks it, and the
//! locales whose readers read it beside its own.
use crate::words;

const OFFERED: &str = include_str!("../languages.tsv");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Named {
    pub(crate) tag: &'static str,
    pub(crate) own: &'static str,
    also: &'static str,
}

impl Named {
    fn names(&self, locale: &str) -> Option<usize> {
        let tags = std::iter::once(self.tag).chain(self.also.split(' '));
        let begins = tags.filter(|tag| is_within(locale, tag));
        begins.map(str::len).max()
    }
}

fn is_within(locale: &str, tag: &str) -> bool {
    let (begins, rest) = match locale.split_at_checked(tag.len()) {
        Some(parts) => parts,
        None => return false,
    };
    let is_whole = rest.is_empty() | rest.starts_with(['-', '_']);
    !tag.is_empty() & is_whole & begins.eq_ignore_ascii_case(tag)
}

pub(crate) fn offered() -> impl Iterator<Item = Named> {
    OFFERED.lines().filter_map(|line| {
        let mut fields = line.split('\t');
        Some(Named {
            tag: fields.next()?,
            own: fields.next()?,
            also: fields.next()?,
        })
    })
}

pub(crate) fn read_by(locales: &[String]) -> Vec<&'static str> {
    let mut read = Vec::new();
    for locale in locales {
        let named = offered().filter_map(|named| Some((named.names(locale)?, named.tag)));
        let Some((_, tag)) = named.max_by_key(|(length, _)| *length) else {
            continue;
        };
        if !read.contains(&tag) {
            read.push(tag);
        }
    }
    read
}

pub(crate) fn called(tag: &str) -> &str {
    let names = words::LANGUAGE_NAMES.said().split(", ");
    let mut said = names.filter_map(|named| named.split_once(' '));
    let said = said.find(|(of, _)| *of == tag).map(|(_, name)| name);
    said.or_else(|| own_name(tag)).unwrap_or(tag)
}

pub(crate) fn written(tag: &str) -> &str {
    let named = offered().find(|named| named.tag.eq_ignore_ascii_case(tag));
    named.map_or(tag, |named| named.tag)
}

pub(crate) fn own_name(tag: &str) -> Option<&'static str> {
    offered()
        .find(|named| named.tag == tag)
        .map(|named| named.own)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_offered_has_a_name_in_each_language_the_view_speaks() {
        for (spoken, names) in words::LANGUAGE_NAMES.in_each() {
            let named: Vec<&str> = (names.split(", "))
                .map(|named| named.split_once(' ').expect("a tag and a name").0)
                .collect();
            let tags: Vec<&str> = offered().map(|named| named.tag).collect();
            assert_eq!(named, tags, "{spoken}");
        }
        for named in offered() {
            let written = language::known::tag(named.tag);
            assert_eq!(written.as_deref(), Some(named.tag), "as pages keeps it");
        }
        assert_eq!(
            offered().count(),
            include_str!("../languages.tsv").lines().count()
        );
    }

    #[test]
    fn a_readers_locales_name_the_languages_they_read_once_each() {
        let read = |locales: &[&str]| {
            let locales: Vec<String> = locales.iter().map(|tag| (*tag).to_owned()).collect();
            read_by(&locales)
        };
        assert_eq!(read(&["ko-KR", "en_US", "en-GB"]), ["ko", "en"]);
        assert_eq!(read(&["zh-TW", "zh-CN"]), ["zh-Hant", "zh-Hans"]);
        assert_eq!(read(&["zh-Hant-HK", "zh"]), ["zh-Hant", "zh-Hans"]);
        assert_eq!(read(&["pt", "pt-PT"]), ["pt-BR", "pt-PT"]);
        assert_eq!(read(&["filx", "xx", ""]), [""; 0]);
    }

    #[test]
    fn a_language_nobody_offers_is_called_by_its_tag() {
        assert_eq!(called("ko"), "Korean");
        assert_eq!(called("gsw"), "gsw");
    }
}
