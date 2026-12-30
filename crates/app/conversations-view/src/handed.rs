//! The message a thread stands under, from the frame that asked for the thread to the thread's own:
//! `ThreadOpen::root_row` there and `Given::root_row` here, bytes their embedder reads nothing of.
use std::collections::BTreeSet;

use borsh::io::{Read, Result};
use borsh::{BorshDeserialize, BorshSerialize};
use conversations_contract::{MsgRow, Principal, frame};
use identity_role::{AccountNumber, Kind, Known};
use program::abi::open::Open;

use crate::message::accounts_tagged;
use crate::{Conversation, Pane};

/// The message as the frame that asked draws it: its row, the accounts it names and the day it is.
#[derive(BorshSerialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct Handed {
    pub(crate) row: MsgRow,
    pub(crate) faces: Vec<Open<Known>>,
    pub(crate) today: Option<u64>,
}

impl BorshDeserialize for Handed {
    fn deserialize_reader<R: Read>(reader: &mut R) -> Result<Self> {
        let row = MsgRow::deserialize_reader(reader)?;
        let mut rest = Vec::new();
        reader.read_to_end(&mut rest)?;
        let mut rest = rest.as_slice();
        let faces = Vec::<Open<Known>>::deserialize(&mut rest).unwrap_or_default();
        let today = Option::<u64>::deserialize(&mut rest).ok().flatten();
        Ok(Handed { row, faces, today })
    }
}

impl Conversation {
    pub(crate) fn hands_root(&self, root: u64) -> Vec<u8> {
        let shown = self.shown(Pane::Timeline);
        let Some(row) = shown.row(root) else {
            return Vec::new();
        };
        frame::encode(&Handed {
            row: row.clone(),
            faces: self.faces_drawn_in(row),
            today: self.today,
        })
    }

    fn faces_drawn_in(&self, row: &MsgRow) -> Vec<Open<Known>> {
        let names = self.names();
        let author = row.author.account();
        let named: Vec<AccountNumber> = author
            .into_iter()
            .chain(accounts_tagged(&row.blocks))
            .collect();
        let manager_of = |account: &AccountNumber| {
            let Kind::Program { manager, .. } = names.kind(&Principal::Account(*account))? else {
                return None;
            };
            Some(*manager)
        };
        let managers = named.iter().filter_map(manager_of);
        let drawn: BTreeSet<AccountNumber> = managers.chain(named.iter().copied()).collect();
        let faces = drawn
            .into_iter()
            .filter_map(|account| names.face(&Principal::Account(account)));
        faces.map(Open::of).collect()
    }

    pub(crate) fn take_handed_root(&mut self, handed: &[u8]) {
        let handed = frame::decode::<Handed>(handed);
        if let Some(handed) = &handed {
            self.accounts
                .meet(handed.faces.iter().filter_map(Open::read));
            self.today = self.today.or(handed.today);
        }
        self.root_handed = handed.map(|handed| handed.row);
        let Some((room, row)) = self.room.as_ref().zip(self.root_handed.as_ref()) else {
            return;
        };
        let Some(mut thread) = room.threads.get_mut(row.seq).filter(|_| room.is_of(row)) else {
            return;
        };
        let waits_for_it = thread.replies.is_loading() & thread.root_row.is_none();
        if waits_for_it {
            thread.answered(Some(row.clone()));
        }
    }
}
