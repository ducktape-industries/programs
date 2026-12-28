//! What a manifest shows a reader, in each language the view's pack brings it in: its `says` line, which
//! `wire::manifest::says` reads. The other lines stay English, which is what an app and the views ask and keep things by.
use crate::line::{Line, is_same};
use crate::sentence::Line as Sentence;
use crate::{HelpSection, Manifested, Words};

impl Manifested {
    /// Each text of the manifest a reader is shown, in turn; some stand in more than one place, and some are empty.
    const fn shown(&self, at: usize) -> Option<&'static str> {
        const LISTED_FROM: usize = 3;
        let placed_from = LISTED_FROM + self.creates.len();
        let menus_from = placed_from + self.places.len();
        let help_from = menus_from + 2 * self.menus.len();
        match at {
            0 => Some(self.name),
            1 => Some(self.description),
            2 => Some(self.group),
            at if at < placed_from => Some(self.creates[at - LISTED_FROM]),
            at if at < menus_from => Some(self.places[at - placed_from].name),
            at if at < help_from => {
                let row = &self.menus[(at - menus_from) / 2];
                Some([row.name, row.about][(at - menus_from) % 2])
            }
            _ => said_in(self.help, at - help_from),
        }
    }

    const fn is_shown_before(&self, text: &str, at: usize) -> bool {
        let mut i = 0;
        while i < at {
            if let Some(before) = self.shown(i)
                && is_same(before.as_bytes(), text.as_bytes())
            {
                return true;
            }
            i += 1;
        }
        false
    }
}

/// The text at `at` of all the sections say, each after its title.
const fn said_in(help: &[HelpSection], mut at: usize) -> Option<&'static str> {
    let mut i = 0;
    while i < help.len() {
        let section = &help[i];
        if at == 0 {
            return Some(section.title);
        }
        if at <= section.says.len() {
            return Some(section.says[at - 1]);
        }
        at -= section.says.len() + 1;
        i += 1;
    }
    None
}

/// The sentence of the view's pack that is `text` in English.
const fn sentence(says: &[Sentence], text: &str) -> Sentence {
    let mut i = 0;
    while i < says.len() {
        if is_same(says[i].english().as_bytes(), text.as_bytes()) {
            return says[i];
        }
        i += 1;
    }
    panic!(
        "a view that has a pack writes NAME, DESCRIPTION, GROUP, CREATES, the names of PLACES and the texts of MENUS and HELP as crate::sentences::<name>.english(), each a sentence under the_manifest_says in pack/en.json"
    )
}

impl Line<'_> {
    pub(crate) const fn says(mut self, manifested: &Manifested) -> usize {
        let Some(pack) = manifested.pack else {
            return self.at;
        };
        self.put(b"{");
        self.member("of");
        self.quoted(sentence(pack.manifest, manifested.name).pack.of);
        self.put(b",");
        self.member("texts");
        self.put(b"[");
        let mut at = 0;
        while let Some(text) = manifested.shown(at) {
            if !text.is_empty() && !manifested.is_shown_before(text, at) {
                let sentence = sentence(pack.manifest, text);
                if at > 0 {
                    self.put(b",");
                }
                self.put(b"{");
                self.member("name");
                self.quoted(sentence.name);
                self.put(b",");
                self.member("lines");
                self.in_each_language(Words::of(sentence));
                self.put(b"}");
            }
            at += 1;
        }
        self.put(b"]}");
        self.at
    }
}

#[cfg(test)]
mod tests {
    use serde::{Deserialize, Serialize};

    use crate::line::Line;
    use crate::prelude::*;
    use crate::sentence::Pack;
    use crate::tests::speech::{IN_THE_MANIFEST, OURS, line};
    use crate::{HelpSection, Manifested, Menu, MenuRow, Place, wire};

    const CHAT: Words = Words::of(line(&IN_THE_MANIFEST, "chat", &["Chat", "채팅"], true));
    const SHOWN: Pack = Pack {
        manifest: &[
            line(&IN_THE_MANIFEST, "chat", &["Chat", "채팅"], true),
            line(
                &IN_THE_MANIFEST,
                "rooms",
                &["Rooms, and \"calls\"", "방과 \"통화\""],
                true,
            ),
            line(&IN_THE_MANIFEST, "desk", &["Desk", "데스크"], true),
            line(
                &IN_THE_MANIFEST,
                "yours",
                &["What is yours.", "내 것입니다."],
                true,
            ),
            line(
                &IN_THE_MANIFEST,
                "first",
                &["The newest is first.", "새것이 맨 위입니다."],
                true,
            ),
            line(
                &IN_THE_MANIFEST,
                "next",
                &["Then the rest.", "그다음이 나머지입니다."],
                true,
            ),
        ],
        ..OURS
    };

    #[derive(Default, Serialize, Deserialize)]
    struct Rooms;
    impl View for Rooms {
        const NAME: &'static str = CHAT.english();
        const DESCRIPTION: &'static str = "Rooms, and \"calls\"";
        const CREATES: &'static [&'static str] = &[CHAT.english()];
        const PLACES: &'static [Place] = &[Place {
            route: "desk",
            icon: "icons/house.svg",
            name: "Desk",
        }];
        const MENUS: &'static [MenuRow] = &[
            MenuRow {
                menu: Menu::Account,
                route: "",
                icon: "icons/house.svg",
                name: "Chat",
                about: "",
            },
            MenuRow {
                menu: Menu::Account,
                route: "desk",
                icon: "icons/house.svg",
                name: "Desk",
                about: "What is yours.",
            },
        ];
        const HELP: &'static [HelpSection] = &[
            HelpSection {
                title: "Desk",
                says: &["The newest is first."],
            },
            HelpSection {
                title: "Chat",
                says: &["The newest is first.", "Then the rest."],
            },
        ];
        const PACK: Option<&'static Pack> = Some(&SHOWN);
    }
    impl Render for Rooms {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    #[test]
    fn a_manifest_says_each_text_it_shows_once_in_every_language_its_view_brings() {
        const LEN: usize = crate::manifest_len::<Rooms>();
        let bytes = crate::manifest_bytes::<Rooms, LEN>();
        let text = std::str::from_utf8(&bytes).unwrap();
        let says = wire::manifest::says(text);
        assert_eq!(says.of, "letters-view/manifest");
        let said: Vec<_> = (says.texts.iter())
            .map(|text| (&*text.name, text.line("en"), text.line("ko")))
            .collect();
        assert_eq!(
            said,
            [
                ("chat", Some("Chat"), Some("채팅")),
                ("rooms", Some("Rooms, and \"calls\""), Some("방과 \"통화\"")),
                ("desk", Some("Desk"), Some("데스크")),
                ("yours", Some("What is yours."), Some("내 것입니다.")),
                (
                    "first",
                    Some("The newest is first."),
                    Some("새것이 맨 위입니다.")
                ),
                (
                    "next",
                    Some("Then the rest."),
                    Some("그다음이 나머지입니다.")
                ),
            ]
        );
        assert_eq!(wire::manifest::creates(text), ["Chat"]);
        assert_eq!(wire::manifest::Manifest::parse(text).unwrap().name, "Chat");
    }

    #[test]
    fn a_view_with_no_pack_says_nothing_more() {
        let manifested = Manifested {
            pack: None,
            ..Manifested::of_view::<Rooms>()
        };
        assert_eq!(Line { out: None, at: 7 }.says(&manifested), 7);
    }

    #[test]
    #[should_panic(expected = "each a sentence under the_manifest_says")]
    fn a_text_that_is_no_sentence_of_the_pack_is_not_built() {
        let manifested = Manifested {
            group: "Monitor",
            ..Manifested::of_view::<Rooms>()
        };
        Line { out: None, at: 0 }.says(&manifested);
    }
}
