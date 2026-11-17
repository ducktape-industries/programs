//! An exit's page: its link opens the file the exit publishes, and a device the exit admits copies
//! a sing-box profile that goes out through it, the address opened on this device alone.
use base64::Engine as _;
use delivery::age;
use exit::published::{Public, Reach};
use view::prelude::*;

use crate::{Chat, words};

/// An exit by its owner and name, as its route names it: `exit/<owner>/<name>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct At {
    pub(crate) owner: String,
    pub(crate) name: String,
}

impl At {
    pub(crate) fn of_route(route: &str) -> Option<At> {
        let parts: Vec<&str> = route.split('/').collect();
        let [kind, owner, name] = parts.as_slice() else {
            return None;
        };
        let names_an_exit = *kind == "exit" && !owner.is_empty() && !name.is_empty();
        names_an_exit.then(|| At {
            owner: (*owner).to_owned(),
            name: (*name).to_owned(),
        })
    }

    pub(crate) fn path(&self) -> String {
        format!("/home/{}/exit/{}.json", self.owner, self.name)
    }
}

/// What the exit page shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    Reading,
    Unpublished,
    NotListed { region: String },
    NotInGroup { region: String },
    Ready { region: String, profile: String },
    Refused(String),
}

/// The open exit page: which exit, what it shows, and whether a read is in flight.
#[derive(Clone, Debug)]
pub(crate) struct ExitPage {
    pub(crate) at: At,
    pub(crate) shown: Shown,
    pub(crate) reading: bool,
}

fn unreadable(why: impl std::fmt::Display) -> Error {
    Error::new(
        "invalid_input",
        format!("{}: {why}", words::EXIT_UNREADABLE),
    )
}

pub(crate) fn opened(
    public: &Public,
    device_secret: &[u8; 32],
    sealed: &str,
) -> Result<(Reach, exit::Credential), Error> {
    let exit_key = public.exit_key().ok_or_else(|| unreadable("no exit key"))?;
    let shared = exit::shared(device_secret, &exit_key)
        .map_err(|refused| unreadable(format!("{refused:?}")))?;
    let sealed = (base64::engine::general_purpose::STANDARD.decode(sealed)).map_err(unreadable)?;
    let plain = age::open(&exit::sealing(&shared), &sealed).map_err(unreadable)?;
    let reach: Reach = serde_json::from_slice(&plain).map_err(unreadable)?;
    Ok((reach, exit::credential(&shared)))
}

async fn published(host: &Host, path: &str) -> Result<Option<Vec<u8>>, Error> {
    let mut bytes = Vec::new();
    loop {
        let read = files::ask::Read {
            path: path.to_owned(),
            at: None,
            offset: bytes.len() as u64,
            len: files::CHUNK_SIZE,
        };
        let contents = match host.query(read).await {
            Ok(contents) => contents,
            Err(refusal) if refusal.code == "not_found" => return Ok(None),
            Err(refusal) => return Err(refusal),
        };
        bytes.extend(contents.bytes);
        if contents.eof {
            return Ok(Some(bytes));
        }
    }
}

async fn shown(host: Host, slot: crate::sealing::Slot, at: At, me: u64) -> Result<Shown, Error> {
    let Some(text) = published(&host, &at.path()).await? else {
        return Ok(Shown::Unpublished);
    };
    let public: Public = serde_json::from_slice(&text).map_err(unreadable)?;
    let region = public.region.clone();
    let device = mls_view::agreement::<crate::sealing::Rooms>(&host, &slot).await?;
    let Some(phone) = public.phone(&device.public) else {
        let asked = ownership::ask::InGroup {
            group: public.group,
            account: me,
        };
        return Ok(match host.query(asked).await? {
            true => Shown::NotListed { region },
            false => Shown::NotInGroup { region },
        });
    };
    let (reach, credential) = opened(&public, &device.secret, &phone.sealed)?;
    let profile = exit::profile::profile(&public, &reach, &credential);
    let profile = serde_json::to_string_pretty(&profile).map_err(unreadable)?;
    Ok(Shown::Ready { region, profile })
}

impl Chat {
    pub(crate) fn open_exit(&mut self, at: At, cx: &mut Context<Self>) {
        self.exit = Some(ExitPage {
            at,
            shown: Shown::Reading,
            reading: false,
        });
        if matches!(self.seals.publication, crate::sealing::Publication::Unread) {
            self.read_device(cx);
        }
        self.read_exit(cx);
    }

    pub(crate) fn close_exit(&mut self) {
        self.exit = None;
    }

    pub(crate) fn read_exit(&mut self, cx: &mut Context<Self>) {
        let me = self.my_account();
        let Some(page) = self.exit.as_mut() else {
            return;
        };
        let Some(me) = me else {
            return;
        };
        if page.reading {
            return;
        }
        page.reading = true;
        let at = page.at.clone();
        let host = cx.host();
        let slot = self.seals.slot.clone();
        cx.land(shown(host, slot, at.clone(), me), move |chat, shown, cx| {
            let Some(page) = chat.exit.as_mut().filter(|page| page.at == at) else {
                return;
            };
            page.reading = false;
            page.shown = shown.unwrap_or_else(|refusal| {
                Shown::Refused(design::failure(&Err(refusal)).unwrap_or_default())
            });
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn exit_head(&mut self, cx: &mut Context<Self>) {
        let waiting = (self.exit.as_ref())
            .is_some_and(|page| !matches!(page.shown, Shown::Ready { .. } | Shown::Refused(_)));
        if waiting {
            self.read_exit(cx);
        }
    }

    pub(crate) fn copy_exit_profile(&mut self, cx: &mut Context<Self>) {
        let profile = self.exit.as_ref().and_then(|page| match &page.shown {
            Shown::Ready { profile, .. } => Some(profile.clone()),
            _ => None,
        });
        if let Some(profile) = profile {
            self.copy_text(profile, words::EXIT_COPIED, cx);
        }
    }
}

#[cfg(test)]
mod tests;
