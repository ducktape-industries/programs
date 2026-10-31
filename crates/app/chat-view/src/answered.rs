//! An ask's notice and the answers it offers on the notice itself, and the thread reply each one
//! posts once the person picks it there: an option's label, their own words, or their words asked
//! back of the asker.
use chat::asking::{self, Ask};
use view::methods::{Answered, NoticeAnswer};

const TAG: &str = "ask/";
const PICK: &str = "pick";
const WORDS: &str = "words";
const BACK: &str = "back";

pub(crate) fn tag(room: &str, seq: u64) -> String {
    format!("{TAG}{room}/{seq}")
}

pub(crate) fn offered(root: u64, asker: &str, ask: &Ask) -> Vec<NoticeAnswer> {
    let picks = ask.options.iter().map(|choice| NoticeAnswer {
        key: format!("{PICK}/{root}/{}", choice.label),
        label: choice.label.clone(),
        typed: false,
    });
    let typed = [
        (format!("{WORDS}/{root}"), crate::words::ANSWER_ON_NOTICE),
        (
            format!("{BACK}/{root}/{asker}"),
            crate::words::ASK_BACK_ON_NOTICE,
        ),
    ]
    .map(|(key, label)| NoticeAnswer {
        key,
        label: label.into(),
        typed: true,
    });
    picks.chain(typed).collect()
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Reply {
    pub(crate) room: String,
    pub(crate) root: u64,
    pub(crate) body: String,
}

pub(crate) fn reply(answered: &Answered) -> Option<Reply> {
    let (room, _) = answered.tag.strip_prefix(TAG)?.rsplit_once('/')?;
    let mut parts = answered.key.splitn(3, '/');
    let kind = parts.next()?;
    let root = parts.next()?.parse().ok()?;
    let rest = parts.next().unwrap_or_default();
    let words = answered
        .text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let body = match kind {
        PICK => rest.to_owned(),
        WORDS => answered.text.trim().to_owned(),
        BACK if words.is_empty() => String::new(),
        BACK => format!("{rest} **{words}** #{}", asking::TAG),
        _ => return None,
    };
    let said = !body.is_empty();
    said.then(|| Reply {
        room: room.to_owned(),
        root,
        body,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chat::asking::Choice;

    fn ask() -> Ask {
        Ask {
            to: vec![18],
            question: "Ship chat now or with the batch?".into(),
            options: ["Now", "With the batch"]
                .map(|label| Choice {
                    label: label.into(),
                    detail: String::new(),
                })
                .to_vec(),
            default: Some(1),
        }
    }

    fn picked(answer: &NoticeAnswer, text: &str) -> Option<Reply> {
        reply(&Answered {
            tag: tag("forge:web:3", 12),
            key: answer.key.clone(),
            text: text.into(),
        })
    }

    fn in_thread(body: &str) -> Option<Reply> {
        Some(Reply {
            room: "forge:web:3".into(),
            root: 7,
            body: body.into(),
        })
    }

    #[test]
    fn each_offered_answer_posts_its_reply_in_the_asks_thread() {
        let offered = offered(7, "<@21>", &ask());
        let labels: Vec<(&str, bool)> = (offered.iter())
            .map(|answer| (answer.label.as_str(), answer.typed))
            .collect();
        assert_eq!(
            labels,
            [
                ("Now", false),
                ("With the batch", false),
                (crate::words::ANSWER_ON_NOTICE, true),
                (crate::words::ASK_BACK_ON_NOTICE, true),
            ]
        );
        assert_eq!(picked(&offered[1], ""), in_thread("With the batch"));
        assert_eq!(picked(&offered[2], "  next week "), in_thread("next week"));
        assert_eq!(
            picked(&offered[3], "which batch?\n"),
            in_thread("<@21> **which batch?** #ask")
        );
    }

    #[test]
    fn no_words_or_a_key_it_never_offered_posts_nothing() {
        let offered = offered(7, "<@21>", &ask());
        assert_eq!(picked(&offered[2], "  "), None);
        assert_eq!(picked(&offered[3], ""), None);
        let unknown = NoticeAnswer {
            key: "vote/7/Now".into(),
            ..NoticeAnswer::default()
        };
        assert_eq!(picked(&unknown, ""), None);
        let elsewhere = Answered {
            tag: "room/general".into(),
            key: offered[0].key.clone(),
            text: String::new(),
        };
        assert_eq!(reply(&elsewhere), None);
    }
}
