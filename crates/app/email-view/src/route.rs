//! Where in Email a reader is, as its links write it, and which mail its list holds.
use email_contract::{MailId, MailboxId, ThreadId};
use serde::{Deserialize, Serialize};

/// What a new letter is known by, of which there is one at a time.
pub(crate) const NEW: &str = "new";

/// Which mail a list holds: that of every address its reader reads, or of one alone, and whether it is
/// what was archived.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Listed {
    pub(crate) of: Option<MailboxId>,
    pub(crate) archived: bool,
}

impl Listed {
    pub(crate) fn inbox(of: Option<MailboxId>) -> Listed {
        let archived = false;
        Listed { of, archived }
    }

    pub(crate) fn route(self) -> Route {
        match (self.of, self.archived) {
            (None, false) => Route::All,
            (None, true) => Route::AllArchive,
            (Some(mailbox), false) => Route::Inbox(mailbox),
            (Some(mailbox), true) => Route::Archive(mailbox),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Route {
    /// The inboxes of every address its reader reads, as one.
    #[default]
    #[serde(alias = "First")]
    All,
    AllArchive,
    /// Every address an owner of the network may say something about.
    Manage,
    /// Who reads one of those.
    ManageOne(MailboxId),
    /// An app that mails from one of those.
    ManageApp(MailboxId, String),
    AddAddress,
    Inbox(MailboxId),
    Archive(MailboxId),
    Thread(MailboxId, ThreadId),
    /// A new letter, or the one written over a letter that did not go out.
    Write(MailboxId, Option<MailId>),
    People(MailboxId),
    /// An app that mails from it, by its program's id.
    App(MailboxId, String),
}

impl Route {
    pub(crate) fn of(path: &str) -> Option<Route> {
        let number = |written: &str| written.parse::<u64>().ok();
        let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
        match parts.as_slice() {
            [""] => Some(Route::All),
            ["archive"] => Some(Route::AllArchive),
            ["add"] => Some(Route::AddAddress),
            ["manage"] => Some(Route::Manage),
            ["manage", mailbox] => number(mailbox).map(Route::ManageOne),
            ["manage", mailbox, "apps", app @ ..] if !app.is_empty() => {
                number(mailbox).map(|mailbox| Route::ManageApp(mailbox, app.join("/")))
            }
            [mailbox] => number(mailbox).map(Route::Inbox),
            [mailbox, "archive"] => number(mailbox).map(Route::Archive),
            [mailbox, "people"] => number(mailbox).map(Route::People),
            [mailbox, "apps", app @ ..] if !app.is_empty() => {
                number(mailbox).map(|mailbox| Route::App(mailbox, app.join("/")))
            }
            [mailbox, "new"] => number(mailbox).map(|mailbox| Route::Write(mailbox, None)),
            [mailbox, "new", over] => number(mailbox)
                .zip(number(over))
                .map(|(mailbox, over)| Route::Write(mailbox, Some(over))),
            [mailbox, thread] => number(mailbox)
                .zip(number(thread))
                .map(|(mailbox, thread)| Route::Thread(mailbox, thread)),
            _ => None,
        }
    }

    pub(crate) fn path(&self) -> String {
        match self {
            Route::All => String::new(),
            Route::AllArchive => "archive".to_owned(),
            Route::AddAddress => "add".to_owned(),
            Route::Manage => "manage".to_owned(),
            Route::ManageOne(mailbox) => format!("manage/{mailbox}"),
            Route::ManageApp(mailbox, app) => format!("manage/{mailbox}/apps/{app}"),
            Route::Inbox(mailbox) => mailbox.to_string(),
            Route::Archive(mailbox) => format!("{mailbox}/archive"),
            Route::Thread(mailbox, thread) => format!("{mailbox}/{thread}"),
            Route::Write(mailbox, None) => format!("{mailbox}/new"),
            Route::Write(mailbox, Some(over)) => format!("{mailbox}/new/{over}"),
            Route::People(mailbox) => format!("{mailbox}/people"),
            Route::App(mailbox, app) => format!("{mailbox}/apps/{app}"),
        }
    }

    /// The list it is, where it is one.
    pub(crate) fn listed(&self) -> Option<Listed> {
        let (of, archived) = match self {
            Route::All => (None, false),
            Route::AllArchive => (None, true),
            Route::Inbox(mailbox) => (Some(*mailbox), false),
            Route::Archive(mailbox) => (Some(*mailbox), true),
            _ => return None,
        };
        Some(Listed { of, archived })
    }

    /// The address it is about.
    pub(crate) fn mailbox(&self) -> Option<MailboxId> {
        match self {
            Route::All | Route::AllArchive => None,
            Route::AddAddress | Route::Manage => None,
            Route::ManageOne(_) | Route::ManageApp(..) => None,
            Route::Inbox(mailbox)
            | Route::Archive(mailbox)
            | Route::Thread(mailbox, _)
            | Route::Write(mailbox, _)
            | Route::People(mailbox)
            | Route::App(mailbox, _) => Some(*mailbox),
        }
    }

    pub(crate) fn app(&self) -> Option<&str> {
        match self {
            Route::App(_, app) | Route::ManageApp(_, app) => Some(app),
            _ => None,
        }
    }

    /// The page of an app that mails from the address whose details it is.
    pub(crate) fn of_app(&self, app: String) -> Option<Route> {
        match self {
            Route::People(mailbox) => Some(Route::App(*mailbox, app)),
            Route::ManageOne(mailbox) => Some(Route::ManageApp(*mailbox, app)),
            _ => None,
        }
    }

    pub(crate) fn thread(&self) -> Option<ThreadId> {
        match self {
            Route::Thread(_, thread) => Some(*thread),
            _ => None,
        }
    }

    /// What the letter written there is known by: a new one is the same whichever address it goes out
    /// from.
    pub(crate) fn letter(&self) -> String {
        match self {
            Route::Write(_, None) => NEW.to_owned(),
            _ => self.path(),
        }
    }

    /// Whether it tells of the network's addresses to who owns it.
    pub(crate) fn manages(&self) -> bool {
        matches!(
            self,
            Route::Manage | Route::ManageOne(_) | Route::ManageApp(..) | Route::AddAddress
        )
    }

    /// Whether a letter is written there.
    pub(crate) fn writes(&self) -> bool {
        matches!(self, Route::Thread(..) | Route::Write(..))
    }
}

#[test]
fn a_route_is_read_back_from_its_path_and_anything_else_is_none() {
    let routes = [
        Route::All,
        Route::AllArchive,
        Route::AddAddress,
        Route::Manage,
        Route::ManageOne(3),
        Route::ManageApp(3, "example/bookings".to_owned()),
        Route::Inbox(3),
        Route::Archive(3),
        Route::Thread(3, 41),
        Route::Write(3, None),
        Route::Write(3, Some(44)),
        Route::People(3),
        Route::App(3, "example/bookings".to_owned()),
        Route::App(3, "bookings".to_owned()),
    ];
    for route in routes {
        assert_eq!(Route::of(&route.path()), Some(route.clone()));
        assert_eq!(
            Route::of(&format!("/{}", route.path())),
            Some(route.clone())
        );
        let listed = route.listed();
        assert!(listed.is_none_or(|listed| listed.route() == route));
    }
    for wrong in [
        "mail",
        "3/what",
        "3/41/2",
        "3/new/x",
        "3/apps",
        "manage/x",
        "manage/3/apps",
    ] {
        assert_eq!(Route::of(wrong), None, "{wrong}");
    }
}
