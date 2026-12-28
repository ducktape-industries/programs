//! The link somebody typed, as every reader of typed words takes it. A duck:// address has one
//! spelling, ducklink's, and what people and agents type is often not it, so a typed one is written
//! into its link as ducklink spells it: `chat/pond@3` as `chat/pond%403`.
pub const DUCK: &str = "duck://";
pub const SCHEMES: [&str; 3] = ["https://", "http://", DUCK];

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
    spelled(typed).unwrap_or_else(|| typed.to_owned())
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
