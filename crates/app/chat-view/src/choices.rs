//! What a reader chose to hear of each room (all of it, mentions or nothing), read from
//! conversations' listening and notices tables, and the op that sets it for one or many.
use crate::heard::Heard;
use chat_contract::PageRequest;
use conversations_contract::Notices;
use std::collections::BTreeMap;
use view::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Choice {
    All,
    #[default]
    Mentions,
    Off,
}

impl Choice {
    pub(crate) fn listening_and_cut(self) -> (bool, Option<Notices>) {
        match self {
            Choice::All => (true, None),
            Choice::Mentions => (false, Some(Notices::Mentions)),
            Choice::Off => (false, Some(Notices::Off)),
        }
    }

    pub(crate) fn op(self, channel_id: String) -> conversations_contract::Op {
        match self.listening_and_cut() {
            (true, _) => conversations_contract::Op::Listen {
                resource: crate::place::resource(&channel_id),
                listening: true,
            },
            (false, notices) => conversations_contract::Op::SetNotices {
                resource: crate::place::resource(&channel_id),
                notices,
            },
        }
    }

    pub(crate) fn op_for(
        self,
        accounts: Vec<u64>,
        channel_id: String,
    ) -> conversations_contract::Op {
        let (listening, notices) = self.listening_and_cut();
        conversations_contract::Op::ChooseForMany {
            accounts,
            resource: crate::place::resource(&channel_id),
            listening,
            notices,
        }
    }

    pub(crate) fn of(listening: bool, notices: Option<Notices>) -> Choice {
        match (listening, notices) {
            (true, _) => Choice::All,
            (false, Some(Notices::Off)) => Choice::Off,
            (false, Some(Notices::Mentions) | None) => Choice::Mentions,
        }
    }
}

pub(crate) async fn choices(host: Host, me: u64) -> Result<BTreeMap<String, Choice>, Error> {
    let page = |after| PageRequest {
        after,
        ..PageRequest::every()
    };
    let every = host
        .query_all(|after| conversations_contract::ask::Listening {
            account: me,
            page: page(after),
        })
        .await?;
    let cut = host
        .query_all(|after| conversations_contract::ask::Notices {
            account: me,
            page: page(after),
        })
        .await?;
    let room =
        |resource: &conversations_contract::Resource| chat_contract::room_of(&resource.key());
    let every = (every.iter()).filter_map(|resource| Some((room(resource)?, Choice::All)));
    let cut = (cut.iter()).filter_map(|(resource, notices)| {
        Some((room(resource)?, Choice::of(false, Some(*notices))))
    });
    Ok(every.chain(cut).collect())
}

pub(crate) fn choices_moved(heard: Heard<'_>, me: u64) -> bool {
    let mine = [
        conversations_contract::tables::LISTENING.key(&me),
        conversations_contract::tables::NOTICES.key(&me),
    ];
    heard.talk_missed()
        || (heard.talk_keys().iter()).any(|key| mine.iter().any(|head| key.starts_with(head)))
}
