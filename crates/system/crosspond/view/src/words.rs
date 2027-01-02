//! What an app another network can use is called here. crosspond says that, in English (its
//! contract's `IN_WORDS`); those read in the reader's language here, and any other stands as it is said.
use crosspond_contract::Usable;
use view::prelude::*;

use crate::reads::{MESSAGES, REPOSITORIES};
use crate::sentences;

struct App {
    role: &'static str,
    icon: &'static str,
    title: Words,
    says: Words,
}

/// In the order they are shown, before every other.
const APPS: [App; 5] = [
    App {
        role: MESSAGES,
        icon: "messages-square",
        title: sentences::messages,
        says: sentences::messages_say,
    },
    App {
        role: REPOSITORIES,
        icon: "git-branch",
        title: sentences::repositories,
        says: sentences::repositories_say,
    },
    App {
        role: "crosspond/release",
        icon: "download",
        title: sentences::app_updates,
        says: sentences::app_updates_say,
    },
    App {
        role: "push",
        icon: "bell",
        title: sentences::phone_notifications,
        says: sentences::phone_notifications_say,
    },
    App {
        role: "crosspond/profile",
        icon: "image",
        title: sentences::logo,
        says: sentences::logo_says,
    },
];

fn read(words: &str, known: impl Fn(&App) -> Words) -> String {
    let known = APPS
        .iter()
        .map(known)
        .find(|known| known.english() == words);
    known.map_or_else(|| words.to_owned(), |known| known.said().to_owned())
}

pub(crate) fn title(app: &Usable) -> String {
    read(&app.title, |known| known.title)
}

pub(crate) fn says(app: &Usable) -> String {
    read(&app.says, |known| known.says)
}

pub(crate) fn order(role: &str) -> usize {
    let at = APPS.iter().position(|app| app.role == role);
    at.unwrap_or(APPS.len())
}

pub(crate) fn icon(role: &str) -> &'static str {
    APPS.get(order(role)).map_or("blocks", |app| app.icon)
}

fn lowered(title: String) -> String {
    let mut letters = title.chars();
    let Some(first) = letters.next() else {
        return title;
    };
    first.to_lowercase().chain(letters).collect()
}

/// The apps of `roles` in one line, as `apps` name them.
pub(crate) fn titles<'a>(roles: impl IntoIterator<Item = &'a str>, apps: &[Usable]) -> String {
    let mut roles: Vec<&str> = roles.into_iter().collect();
    roles.sort_by_key(|role| (order(role), role.to_owned()));
    let titles = roles.into_iter().enumerate().map(|(at, role)| {
        let app = apps.iter().find(|app| app.role == role);
        let title = app.map_or_else(|| role.to_owned(), title);
        match at {
            0 => title,
            _ => lowered(title),
        }
    });
    design::listed(&titles.collect::<Vec<_>>())
}

/// A network's whole id as it is read aloud and compared: four letters at a time.
pub(crate) fn in_fours(id: &[u8]) -> String {
    let hex = abi::hex(id);
    let fours: Vec<&str> = (0..hex.len())
        .step_by(4)
        .filter_map(|at| hex.get(at..(at + 4).min(hex.len())))
        .collect();
    fours.join(" ")
}

/// A whole id by its first letters and its last, as [`in_fours`] writes them.
pub(crate) fn ends_of(id: &[u8]) -> String {
    let whole = in_fours(id);
    let fours: Vec<&str> = whole.split(' ').collect();
    match fours.as_slice() {
        [one, two, three, four, _, .., before, last] => {
            format!("{one} {two} {three} {four} … {before} {last}")
        }
        _ => whole,
    }
}

pub(crate) fn short(id: &[u8]) -> String {
    design::short_hex(&abi::hex(id))
}

#[cfg(test)]
mod tests {
    use crosspond_contract::lets::IN_WORDS;

    use super::*;

    fn app(role: &str, title: &str) -> Usable {
        Usable {
            role: role.into(),
            title: title.into(),
            says: "Something of its own.".into(),
            one_sided: false,
            from_all: false,
        }
    }

    #[test]
    fn an_app_nobody_here_knows_goes_by_its_own_words_after_the_ones_that_are_known() {
        let apps = [app(MESSAGES, "Messages"), app("board/shared", "Boards")];
        assert_eq!(icon("board/shared"), "blocks");
        assert_eq!(says(&apps[1]), "Something of its own.");
        assert_eq!(
            titles(["board/shared", MESSAGES], &apps),
            "Messages and boards"
        );
        assert_eq!(titles(["gone/role"], &apps), "gone/role");
    }

    #[test]
    fn an_id_is_read_four_letters_at_a_time() {
        assert_eq!(in_fours(&[0x5b, 0x82, 0xd9, 0x75, 0xa0]), "5b82 d975 a0");
        let whole: Vec<u8> = (0..32).collect();
        assert_eq!(ends_of(&whole), "0001 0203 0405 0607 … 1c1d 1e1f");
    }

    #[test]
    fn every_role_crosspond_has_words_for_is_read_here_in_the_readers_language() {
        let ours = APPS.map(|app| (app.role, app.title.english(), app.says.english()));
        let theirs = IN_WORDS.map(|words| (words.role, words.title, words.says));
        assert_eq!(ours, theirs);
    }
}
