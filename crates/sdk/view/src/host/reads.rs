//! The reads a view waits on, asked again where the connection one went over gave way to another
//! (`stale_connection`). No node answered such a read, and asking it again changes nothing, so the view
//! hears nothing of the refusal and the read goes out once more as it was. The connection there is now
//! answers it. An app may keep a view on the old one for a while after the new one came, and then refuses
//! the second too: that read waits until the app tells the view something or the person does something, and
//! no clock asks it. What writes is not in [`READS`]: its sender hears the refusal and decides.
use std::collections::BTreeMap;

use super::Answer;
use crate::methods::{self, CHAIN_ASK, Method, PROGRAM_WATCH, refusal};
use crate::wire::Request;

const READS: &[&str] = &[
    CHAIN_ASK.name,
    PROGRAM_WATCH.name,
    methods::BlobGet::KIND,
    methods::BlobManifest::KIND,
    methods::BlobSection::KIND,
    methods::ChainBlock::KIND,
    methods::ChainBlocks::KIND,
    methods::ChainDoor::KIND,
    methods::ChainFacts::KIND,
    methods::ChainHeads::KIND,
    methods::ChainStatus::KIND,
    methods::ChainTx::KIND,
    methods::ChainTxs::KIND,
    methods::LinkRead::KIND,
    methods::NamedChanges::KIND,
    methods::NamedQuery::KIND,
    methods::OpHeld::KIND,
    methods::ProgramDescribe::KIND,
    methods::SlotOldestUnread::KIND,
    methods::StoreGet::KIND,
    methods::StoreList::KIND,
    methods::StoreSecretGet::KIND,
    methods::WatchNoticeCounts::KIND,
    methods::WatchReadParts::KIND,
    methods::WatchReadPlaces::KIND,
];

enum Stands {
    Asked,
    AskedAgain,
    Waits,
}

struct Read {
    request: Request,
    stands: Stands,
}

/// Each read nothing was answered to yet, by its request.
#[derive(Default)]
pub(super) struct Reads(BTreeMap<u64, Read>);

impl Reads {
    pub(super) fn asks(&mut self, request: &Request) {
        if READS.contains(&request.kind.as_str()) {
            let read = Read {
                request: request.clone(),
                stands: Stands::Asked,
            };
            self.0.insert(request.id, read);
        }
    }

    /// The host knows the read by this name alone.
    pub(super) fn goes_by(&mut self, request: &Request) {
        if let Some(read) = self.0.get_mut(&request.id) {
            read.request = request.clone();
        }
    }

    /// Whether `answer` is no answer to read `id`: it is asked again, or waits.
    pub(super) fn holds_back(
        &mut self,
        id: u64,
        answer: &Answer,
        outbox: &mut Vec<Request>,
    ) -> bool {
        match answer.as_ref().map_err(|refused| refused.code.as_str()) {
            Err(refusal::STALE_CONNECTION) => {}
            Err(refusal::UNKNOWN_REQUEST) => return false,
            _ => {
                self.0.remove(&id);
                return false;
            }
        }
        let Some(read) = self.0.get_mut(&id) else {
            return false;
        };
        read.stands = match read.stands {
            Stands::Asked => {
                outbox.push(read.request.clone());
                Stands::AskedAgain
            }
            Stands::AskedAgain | Stands::Waits => Stands::Waits,
        };
        true
    }

    /// The view may be on the new connection by now.
    pub(super) fn asks_what_waits(&mut self, outbox: &mut Vec<Request>) {
        for read in self.0.values_mut() {
            if let Stands::Waits = read.stands {
                outbox.push(read.request.clone());
                read.stands = Stands::AskedAgain;
            }
        }
    }

    pub(super) fn waits(&self, id: u64) -> bool {
        let read = self.0.get(&id);
        read.is_some_and(|read| matches!(read.stands, Stands::Waits))
    }

    pub(super) fn let_go(&mut self, id: u64) {
        self.0.remove(&id);
    }
}
