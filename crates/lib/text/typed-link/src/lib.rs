//! The link somebody typed, as every reader of typed words takes it. A duck:// address has one
//! spelling, ducklink's, and what people and agents type is often not it, so a typed one is written
//! into its link as ducklink spells it: `chat/pond@3` as `chat/pond%403`. An email address is a link
//! too, typed with `mailto:` or without, and leads to `mailto:` and the address alone.
use std::ops::Range;

pub const DUCK: &str = "duck://";
pub const SCHEMES: [&str; 3] = ["https://", "http://", DUCK];
const MAILTO: &str = "mailto:";

/// The link a word that opens with a scheme writes, no brackets round it: as much of the word as is
/// the link, and its address. None where the scheme stands alone.
pub fn bare(word: &str) -> Option<(&str, String)> {
    let run = match word.starts_with(DUCK) {
        true => word.split(ends_an_address).next()?,
        false => word,
    };
    let typed = &run[..ducklink::bare_end(run)];
    (!SCHEMES.contains(&typed)).then(|| (typed, address(typed)))
}

fn ends_an_address(typed: char) -> bool {
    !(typed.is_ascii_alphanumeric() || "-._~%/@:".contains(typed))
}

/// The address a typed link names. One that names none stays as it was typed.
pub fn address(typed: &str) -> String {
    let named = spelled(typed).or_else(|| mail(typed));
    named.unwrap_or_else(|| typed.to_owned())
}

/// The link a typed email address is, less the subject and words a `mailto:` may bring for the letter.
pub fn mail(typed: &str) -> Option<String> {
    let whole = match typed.starts_with(MAILTO) {
        true => typed.split('?').next()?,
        false => typed,
    };
    let is_one = mail_at(None, whole.chars()) == Some(whole.len());
    let address = whole.strip_prefix(MAILTO).unwrap_or(whole);
    is_one.then(|| format!("{MAILTO}{address}"))
}

/// Where the email addresses in a text's words stand, each with the `mailto:` typed before it.
pub fn mails(text: &str) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    let mut before = None;
    for (at, letter) in text.char_indices() {
        let is_past = found.last().is_none_or(|mail| mail.end <= at);
        if let Some(len) = mail_at(before, text[at..].chars()).filter(|_| is_past) {
            found.push(at..at + len);
        }
        before = Some(letter);
    }
    found
}

/// How many letters of `rest`, which follows `before`, are an email address typed there. All of them
/// are ASCII, so it is their bytes too. A path, a handle or a copy's address that only holds an `@`
/// (`chat/pond@3`, `@mina@example.org`, `git@example.org:web`) is none. Neither is a part of one this
/// does not read whole, whose letter would reach another: the end of a name (`d@example.org` of
/// `r&d@example.org`) or the start of a domain (`info@shop.gr` of `info@shop.grün.de`). Words may
/// follow straight after it, as `hong@example.org로` does.
pub fn mail_at(before: Option<char>, rest: impl Iterator<Item = char> + Clone) -> Option<usize> {
    let is_within_a_name = before.is_some_and(may_be_in_a_name);
    if is_within_a_name {
        return None;
    }
    let is_said = rest.clone().take(MAILTO.len()).eq(MAILTO.chars());
    let said = if is_said { MAILTO.len() } else { 0 };
    let typed = rest.skip(said);
    let name = typed.clone().take_while(|letter| names(*letter)).count();
    let mut after = typed.clone().skip(name);
    let opens = typed.clone().next()?.is_ascii_alphanumeric();
    let is_at = after.next()? == '@';
    if !(opens && is_at) {
        return None;
    }
    let run: String = (after.clone())
        .take_while(|letter| letter.is_ascii_alphanumeric() || "-.".contains(*letter))
        .collect();
    let domain = run.trim_end_matches(['-', '.']);
    let stopped_at_a_dot = domain.len() < run.len();
    let mut next = after.skip(run.len());
    let goes_on = match next.next() {
        Some('@' | '/') => true,
        Some(':') => next
            .next()
            .is_some_and(|letter| letter.is_ascii_alphanumeric()),
        Some(letter) if letter.is_alphanumeric() => {
            let mut word_after =
                next.skip_while(|letter| letter.is_alphanumeric() || *letter == '-');
            let is_a_label = word_after.next() == Some('.')
                && word_after.next().is_some_and(char::is_alphanumeric);
            stopped_at_a_dot || is_a_label
        }
        _ => false,
    };
    (is_a_domain(domain) && !goes_on).then(|| said + name + 1 + domain.len())
}

fn names(letter: char) -> bool {
    letter.is_ascii_alphanumeric() || "._+-'".contains(letter)
}

fn may_be_in_a_name(letter: char) -> bool {
    letter.is_alphanumeric() || "@.!#$%&'*+-/=?^_`{|}~".contains(letter)
}

fn is_a_domain(typed: &str) -> bool {
    let Some((under, top)) = typed.rsplit_once('.') else {
        return false;
    };
    let is_named = top.len() > 1 && top.bytes().all(|letter| letter.is_ascii_alphabetic());
    is_named && under.split('.').all(|label| !label.is_empty())
}

fn spelled(typed: &str) -> Option<String> {
    let (chain, path) = typed.strip_prefix(DUCK)?.split_once('/')?;
    let path = path.split(['?', '#']).next()?.trim_end_matches('/');
    let program = ducklink::program_of(path)?;
    let of_the_program = program.split('/').count();
    let names: Option<Vec<String>> = path.split('/').skip(of_the_program).map(name).collect();
    let names = names?;
    let tail: Vec<&str> = names.iter().map(String::as_str).collect();
    ducklink::mint(chain, &program, &tail)
}

fn name(segment: &str) -> Option<String> {
    match ducklink::tail(segment) {
        Ok(mut read) => read.pop(),
        Err(_) => (!segment.contains('%')).then(|| segment.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: &str = "duck://example-0a1b2c3d/@ducktape-industries";

    fn here(tail: &str) -> String {
        format!("{HERE}/{tail}")
    }

    #[test]
    fn a_typed_address_is_written_as_ducklink_spells_it() {
        for (typed, spelled) in [
            ("chat/pond@3/76", "chat/pond%403/76"),
            ("chat/pond%403/76", "chat/pond%403/76"),
            ("chat/forge:web:3/42", "chat/forge%3Aweb%3A3/42"),
            (
                "files/shared/회의 1.md",
                "files/shared/%ED%9A%8C%EC%9D%98%201.md",
            ),
            ("files/shared/a%20b(1).md", "files/shared/a%20b(1).md"),
            ("files/shared/runs/", "files/shared/runs"),
            (
                "forge/web/blob/0a/src/lib.rs#L10-L12",
                "forge/web/blob/0a/src/lib.rs",
            ),
            (
                "forge/web/blob/0a/src/lib.rs?rev=main",
                "forge/web/blob/0a/src/lib.rs",
            ),
            ("files/a//b", "files/a//b"),
        ] {
            assert_eq!(address(&here(typed)), here(spelled));
        }
    }

    #[test]
    fn what_names_no_address_stays_as_it_was_typed() {
        for typed in [
            "https://example.org/pond@3/?q=a#b",
            "duck://files/shared/a.md",
            "duck://<network>/chat/pond@3",
            "duck://example-0a1b2c3d",
            "duck://example-0a1b2c3d/",
            "duck://example-0a1b2c3d/@ducktape-industries",
            "",
        ] {
            assert_eq!(address(typed), typed);
        }
    }

    #[test]
    fn a_bare_link_ends_where_its_address_does() {
        for after in [
            "",
            ".",
            ",",
            ")",
            ")에",
            "에서",
            ")**",
            "\">",
            "#L10",
            "?rev=main",
            ":",
            "…",
        ] {
            let word = format!("{}{after}", here("task/7"));
            assert_eq!(
                bare(&word),
                Some((here("task/7").as_str(), here("task/7"))),
                "{word}"
            );
        }
        let (typed, address) = (here("chat/pond@3/"), here("chat/pond%403"));
        assert_eq!(bare(&typed), Some((typed.as_str(), address)));
        let web = "https://example.org/a_(b)?q=회의";
        assert_eq!(
            bare(&format!("{web}.")),
            Some((format!("{web}.").as_str(), format!("{web}.")))
        );
        assert_eq!(bare(&format!("{web},")), Some((web, web.to_owned())));
    }

    #[test]
    fn an_email_address_leads_to_mailto_with_or_without_it_typed() {
        for (typed, leads) in [
            ("hong@byeongsu.dev", "mailto:hong@byeongsu.dev"),
            ("mailto:hong@byeongsu.dev", "mailto:hong@byeongsu.dev"),
            ("a.b_c+d-e@mail.x-y.co", "mailto:a.b_c+d-e@mail.x-y.co"),
            ("o'brien@example.org", "mailto:o'brien@example.org"),
            ("mailto:a@b.co?subject=Hi&body=x", "mailto:a@b.co"),
        ] {
            assert_eq!(address(typed), leads);
        }
        for typed in [
            "mailto:",
            "mailto:hong",
            "hong@byeongsu",
            "hong@byeongsu.dev.",
            "react@18.2.0",
            "admin@10.0.0.3",
            "@hong@byeongsu.dev",
            "git@example.org:web",
            "a@b.co/x",
            "a@b..co",
            "a b@c.co",
        ] {
            assert_eq!(address(typed), typed);
        }
    }

    #[test]
    fn email_addresses_stand_in_words_without_what_is_around_them() {
        let said = |text: &'static str| -> Vec<&str> {
            let found = mails(text).into_iter();
            found.map(|mail| &text[mail]).collect()
        };
        for (text, found) in [
            ("write hong@byeongsu.dev.", &["hong@byeongsu.dev"][..]),
            ("메일은 hong@byeongsu.dev로", &["hong@byeongsu.dev"]),
            ("이메일:hong@byeongsu.dev", &["hong@byeongsu.dev"]),
            ("(a@b.co), <c@d.co>: yes", &["a@b.co", "c@d.co"]),
            ("a@b.co,c@d.co", &["a@b.co", "c@d.co"]),
            ("mailto:a@b.co now", &["mailto:a@b.co"]),
            ("hong@byeongsu.dev로. 그리고", &["hong@byeongsu.dev"]),
            ("r&d@example.org, joséa@example.org", &[]),
            ("info@shop.grün.de, info@shop.grü-n.de", &[]),
            ("hong@shop.example.한국", &[]),
            ("chat/pond@example.org", &[]),
            ("@mina@example.org @hong", &[]),
            ("git@example.org:web/app", &[]),
            ("ssh://git@example.org/web", &[]),
            ("pond@4 and icon@2x", &[]),
        ] {
            assert_eq!(said(text), found, "{text}");
        }
    }

    #[test]
    fn a_scheme_alone_is_no_link() {
        for word in [
            "duck://",
            "duck://.",
            "duck://…/chat",
            "duck://<network>/chat",
            "https://",
            "http://,",
        ] {
            assert_eq!(bare(word), None, "{word}");
        }
    }
}
