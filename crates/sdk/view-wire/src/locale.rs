//! The language a reader is spoken to in: the reader's languages, most wanted first (`Event::Locale`),
//! matched against the ones a speaker is written in, decided here once for every view and host.

pub fn pick<'a>(wanted: &[String], written_in: &'a str, offered: &[&'a str]) -> &'a str {
    let languages = || std::iter::once(written_in).chain(offered.iter().copied());
    for tag in wanted {
        if let Some(same) = languages().find(|language| language.eq_ignore_ascii_case(tag)) {
            return same;
        }
        let wanted_language = primary(tag);
        let same_language =
            languages().find(|language| primary(language).eq_ignore_ascii_case(wanted_language));
        if let Some(near) = same_language {
            return near;
        }
    }
    written_in
}

fn primary(tag: &str) -> &str {
    tag.split(['-', '_']).next().unwrap_or(tag)
}

#[cfg(test)]
mod tests {
    use super::pick;

    fn tags(list: &[&str]) -> Vec<String> {
        list.iter().map(|tag| tag.to_string()).collect()
    }

    #[test]
    fn a_host_that_never_said_reads_the_view_as_written() {
        assert_eq!(pick(&[], "ko", &["en"]), "ko");
    }

    #[test]
    fn the_first_language_of_the_reader_the_view_offers_wins() {
        assert_eq!(pick(&tags(&["fr", "en-US", "ko"]), "ko", &["en"]), "en");
    }

    #[test]
    fn a_region_reads_its_language() {
        assert_eq!(pick(&tags(&["ko-KR"]), "en", &["ko"]), "ko");
        assert_eq!(pick(&tags(&["ko"]), "en", &["ko-KR"]), "ko-KR");
    }

    #[test]
    fn the_same_tag_beats_the_same_language() {
        assert_eq!(pick(&tags(&["pt-BR"]), "en", &["pt-PT", "pt-BR"]), "pt-BR");
        assert_eq!(pick(&tags(&["KO-kr"]), "en", &["ko-KR"]), "ko-KR");
    }

    #[test]
    fn languages_the_view_does_not_offer_read_as_written() {
        assert_eq!(pick(&tags(&["fr", "de"]), "ko", &["en"]), "ko");
    }
}
