//! A room's rules, its `rules` meta: the text itself, or a files path whose file holds them. The
//! details show them, following a path's file while they are open, and set and clear them; the
//! composer says the room has some.
use view::prelude::*;
use view::{Host, Task};

use crate::Chat;
use crate::channel_meta::Text;

#[derive(Default)]
pub(crate) struct Rules {
    path: String,
    read: Option<Result<Read, String>>,
    _following: Option<Task<()>>,
}

#[derive(Clone, PartialEq, Debug)]
enum Read {
    File(String),
    NotAFile,
}

pub(crate) enum Said<'a> {
    Text(&'a str),
    Reading(&'a str),
    File { path: &'a str, text: &'a str },
    Failed { path: &'a str, why: &'a str },
}

impl Chat {
    pub(crate) fn room_rules(&self) -> Option<&str> {
        let rules = self.room_info()?.meta.get(chat_contract::RULES)?.trim();
        (!rules.is_empty()).then_some(rules)
    }

    pub(crate) fn rules_said(&self) -> Option<Said<'_>> {
        let rules = self.room_rules()?;
        if !rules.starts_with('/') {
            return Some(Said::Text(rules));
        }
        let read = self
            .rules
            .read
            .as_ref()
            .filter(|_| self.rules.path == rules);
        Some(match read {
            None => Said::Reading(rules),
            Some(Ok(Read::File(text))) => Said::File { path: rules, text },
            Some(Ok(Read::NotAFile)) => Said::Text(rules),
            Some(Err(why)) => Said::Failed { path: rules, why },
        })
    }

    pub(crate) fn are_rules_in_a_file(&self, text: Text) -> bool {
        let in_place = matches!(self.rules_said(), None | Some(Said::Text(_)));
        matches!(text, Text::Instructions) & !in_place
    }

    pub(crate) fn open_details(&mut self, cx: &mut Context<Self>) {
        if self.details.is_none() {
            self.toggle_details(cx);
        }
    }

    pub(crate) fn settle_rules(&mut self, cx: &mut Context<Self>) {
        let named = self.details.as_ref().and(self.room_rules());
        let Some(path) = named
            .filter(|rules| rules.starts_with('/'))
            .map(str::to_owned)
        else {
            self.rules = Rules::default();
            return;
        };
        if self.rules.path == path {
            return;
        }
        let asked = path.clone();
        let following = cx.keep(
            move |_, reading| read(reading.host(), asked.clone()),
            |chat, read, cx| {
                let held = matches!(chat.rules.read, Some(Ok(_)));
                let kept = held && read.is_err();
                if kept {
                    return;
                }
                chat.rules.read = Some(read.map_err(|refusal| design::sentence(&refusal)));
                cx.notify();
            },
        );
        self.rules = Rules {
            path,
            read: None,
            _following: Some(following),
        };
    }
}

async fn read(host: Host, path: String) -> Result<Read, Error> {
    let asked = files_contract::ask::Entries { paths: vec![path] };
    let entry = host.query(asked).await?.into_iter().flatten().next();
    let Some(files_contract::NodeRow::File { file, .. }) = entry.map(|entry| entry.node) else {
        return Ok(Read::NotAFile);
    };
    let bytes = file_reads::bytes(&host, &file).await?;
    Ok(Read::File(String::from_utf8_lossy(&bytes).into_owned()))
}
