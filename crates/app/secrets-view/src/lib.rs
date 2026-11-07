//! The vault, for people: your secrets and the ones shared with you, each opened to reveal,
//! copy, rotate, share and read who used it. Refs and access are the secrets program's ops;
//! values pass only between this view and the vault gateway (`vault.call`).
mod actions;
mod render;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};
use view::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Permission {
    Read,
    Sign,
    Inject,
}

impl Permission {
    const ALL: [Permission; 3] = [Permission::Read, Permission::Sign, Permission::Inject];

    fn said(self) -> &'static str {
        match self {
            Permission::Read => "read",
            Permission::Sign => "sign",
            Permission::Inject => "inject",
        }
    }

    fn of(self, access: &secrets::Access) -> Option<u64> {
        match self {
            Permission::Read => access.read,
            Permission::Sign => access.sign,
            Permission::Inject => access.inject,
        }
    }

    fn set(self, access: &mut secrets::Access, policy: Option<u64>) {
        match self {
            Permission::Read => access.read = policy,
            Permission::Sign => access.sign = policy,
            Permission::Inject => access.inject = policy,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Secret {
    owner: u64,
    name: String,
    label: String,
    key: bool,
    read: Option<u64>,
    sign: Option<u64>,
    inject: Option<u64>,
    may: Vec<String>,
}

impl Secret {
    fn access(&self) -> secrets::Access {
        secrets::Access {
            read: self.read,
            sign: self.sign,
            inject: self.inject,
        }
    }

    fn id(&self) -> String {
        format!("{}-{}", self.owner, self.name)
    }

    fn found(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        let named = [&self.label, &self.name]
            .iter()
            .any(|said| said.to_lowercase().contains(&query));
        query.is_empty() || named || self.owner.to_string() == query
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Used {
    time: u64,
    account: u64,
    route: String,
    outcome: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Version {
    version: u64,
    created: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Opened {
    owner: u64,
    name: String,
    revealed: Option<String>,
    versions: Vec<Version>,
    used: Vec<Used>,
    failed: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Sheet {
    Add,
    Rotate,
    Share,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Secrets {
    me: Option<u64>,
    mine: Reread<Vec<Secret>>,
    shared: Reread<Vec<Secret>>,
    opened: Option<Opened>,
    sheet: Option<Sheet>,
    name: TextField,
    label: TextField,
    value: TextField,
    account: TextField,
    #[serde(skip)]
    query: TextField,
    sharing: Vec<Permission>,
    failed: Option<String>,
    #[serde(skip)]
    busy: Option<Task<()>>,
}

impl View for Secrets {
    const NAME: &'static str = "Secrets";
    const DESCRIPTION: &'static str =
        "Your passwords, tokens and keys, and the ones shared with you.";
    const ICON: &'static str = "icons/key-round.svg";
    const TINT: Tint = Tint::Amber;
    const GROUP: &'static str = "Settings";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Program,
        Capability::Op,
        Capability::Clipboard,
        Capability::Vault,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) if session.account != view.me => {
                view.me = session.account;
                *view.mine = Loadable::Idle;
                *view.shared = Loadable::Idle;
                view.opened = None;
                view.reread(cx);
            }
            Ok(_) => view.reread(cx),
            Err(refusal) => {
                *view.mine = Loadable::Failed(refusal);
                cx.notify();
            }
        })
        .detach();
        cx.follow::<Changes<secrets::Secrets>>((), |view, change, cx| match change {
            Ok(Some(change)) => {
                let moved_mine = view
                    .me
                    .is_some_and(|me| secrets::touches_account(me, &change.keys));
                if moved_mine {
                    view.reread(cx);
                }
            }
            Ok(None) => view.reread(cx),
            Err(refusal) => cx.log_refused("the changes", &refusal),
        })
        .detach();
    }
}

export_view!(Secrets);
