//! Where in Email a reader is, as its links write it.
use email_contract::{MailId, MailboxId, ThreadId};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Route {
    /// The inbox of the reader's first address.
    #[default]
    First,
    AddAddress,
    Inbox(MailboxId),
    Archive(MailboxId),
    Thread(MailboxId, ThreadId),
    /// A new letter, or the one written over a letter that did not go out.
    Write(MailboxId, Option<MailId>),
    People(MailboxId),
}

impl Route {
    pub(crate) fn of(path: &str) -> Route {
        let number = |written: &str| written.parse::<u64>().ok();
        let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
        let read = match parts.as_slice() {
            ["add"] => Some(Route::AddAddress),
            [mailbox] => number(mailbox).map(Route::Inbox),
            [mailbox, "archive"] => number(mailbox).map(Route::Archive),
            [mailbox, "people"] => number(mailbox).map(Route::People),
            [mailbox, "new"] => number(mailbox).map(|mailbox| Route::Write(mailbox, None)),
            [mailbox, "new", over] => number(mailbox)
                .zip(number(over))
                .map(|(mailbox, over)| Route::Write(mailbox, Some(over))),
            [mailbox, thread] => number(mailbox)
                .zip(number(thread))
                .map(|(mailbox, thread)| Route::Thread(mailbox, thread)),
            _ => None,
        };
        read.unwrap_or_default()
    }

    pub(crate) fn path(&self) -> String {
        match self {
            Route::First => String::new(),
            Route::AddAddress => "add".to_owned(),
            Route::Inbox(mailbox) => mailbox.to_string(),
            Route::Archive(mailbox) => format!("{mailbox}/archive"),
            Route::Thread(mailbox, thread) => format!("{mailbox}/{thread}"),
            Route::Write(mailbox, None) => format!("{mailbox}/new"),
            Route::Write(mailbox, Some(over)) => format!("{mailbox}/new/{over}"),
            Route::People(mailbox) => format!("{mailbox}/people"),
        }
    }

    pub(crate) fn mailbox(&self) -> Option<MailboxId> {
        match self {
            Route::First | Route::AddAddress => None,
            Route::Inbox(mailbox)
            | Route::Archive(mailbox)
            | Route::Thread(mailbox, _)
            | Route::Write(mailbox, _)
            | Route::People(mailbox) => Some(*mailbox),
        }
    }

    pub(crate) fn thread(&self) -> Option<ThreadId> {
        match self {
            Route::Thread(_, thread) => Some(*thread),
            _ => None,
        }
    }

    /// Whether a letter is written there.
    pub(crate) fn writes(&self) -> bool {
        matches!(self, Route::Thread(..) | Route::Write(..))
    }
}

#[test]
fn a_route_is_read_back_from_its_path_and_anything_else_is_the_first_inbox() {
    let routes = [
        Route::First,
        Route::AddAddress,
        Route::Inbox(3),
        Route::Archive(3),
        Route::Thread(3, 41),
        Route::Write(3, None),
        Route::Write(3, Some(44)),
        Route::People(3),
    ];
    for route in routes {
        assert_eq!(Route::of(&route.path()), route);
        assert_eq!(Route::of(&format!("/{}", route.path())), route);
    }
    for wrong in ["mail", "3/what", "3/41/2", "3/new/x"] {
        assert_eq!(Route::of(wrong), Route::First, "{wrong}");
    }
}
