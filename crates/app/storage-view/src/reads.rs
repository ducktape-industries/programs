//! The one read of all the screen shows but what the connected node says: blobs' list, what each storage's program answers,
//! the reader's computers, and who approves a change.
use blobs_contract::storage::{Storage, Storages};
use blobs_contract::{Contract as Blobs, Query as Asked, Reply as Told};
use futures::future::{join_all, try_join_all};
use halo_role::{Capability, Computer, Permitted, Which, ask, over_a_computer, unheld};
use identity_role::Reference;
use storage_words::{Form, Place, Query, Reply};
use validators_role::Voter;
use view::methods::{self, Call, NamedQuery};
use view::prelude::*;
use vote_view::{open, voters};

use crate::kept::{Kept, Kind, Listed, Own, There};

pub(crate) fn unexpected() -> Error {
    Error::new("unexpected_reply", say!(blobs_answered_another_question))
}

fn not_a_storage(program: &str) -> Error {
    let sentence = say!(program_does_not_answer_as, program);
    Error::new("unexpected_reply", sentence)
}

async fn asked(host: &Host, program: &str, query: Query) -> Result<Reply, Error> {
    let call = Call {
        target: program.to_owned(),
        body: abi::encode(&query),
    };
    let bytes = host.ask::<NamedQuery>(call).await?;
    abi::decode(&bytes).map_err(|_| not_a_storage(program))
}

async fn form(host: &Host, program: &str) -> Result<Form, Error> {
    let form = match asked(host, program, Query::Form).await? {
        Reply::Form(form) => form.read(),
        Reply::Place(_) => None,
    };
    form.ok_or_else(|| not_a_storage(program))
}

pub(crate) async fn place(host: &Host, program: &str, node: &[u8]) -> Result<Option<Place>, Error> {
    let node = node.to_vec();
    let place = match asked(host, program, Query::Place { node }).await? {
        Reply::Place(None) => return Ok(None),
        Reply::Place(Some(place)) => place.read(),
        Reply::Form(_) => None,
    };
    place.map(Some).ok_or_else(|| not_a_storage(program))
}

async fn storages(host: &Host) -> Result<Storages, Error> {
    match host.ask::<methods::Query<Blobs>>(Asked::Storages).await? {
        Told::Storages(storages) => storages.read().ok_or_else(unexpected),
        _ => Err(unexpected()),
    }
}

async fn offers(host: &Host) -> Result<Vec<(String, String)>, Error> {
    let Told::Offers(offers) = host.ask::<methods::Query<Blobs>>(Asked::Offers).await? else {
        return Err(unexpected());
    };
    let offers = offers.into_iter().filter_map(|offer| offer.read());
    Ok(offers.map(|offer| (offer.program, offer.title)).collect())
}

/// The programs that would lose the files with a first storage, which nobody has to know once there is one.
async fn readers(host: &Host, network: &Storages) -> Result<Vec<String>, Error> {
    if network.pass().is_some() {
        return Ok(Vec::new());
    }
    match host.ask::<methods::Query<Blobs>>(Asked::Readers).await? {
        Told::Readers(readers) => Ok(readers.read().ok_or_else(unexpected)?.programs),
        _ => Err(unexpected()),
    }
}

async fn computers(host: &Host, owner: u64) -> Result<Vec<Computer>, Error> {
    let (mut computers, mut after) = (Vec::new(), None);
    loop {
        let asked = ask::Computers {
            which: Which::Of(owner),
            after,
            limit: None,
        };
        let Some((page, next)) = host.query_where_offered(asked).await? else {
            return Ok(computers);
        };
        computers.extend(page.iter().filter_map(|computer| computer.read()));
        after = next;
        if after.is_none() {
            return Ok(computers);
        }
    }
}

async fn names(host: &Host, computers: &[Computer]) -> Result<Vec<Option<String>>, Error> {
    if computers.is_empty() {
        return Ok(Vec::new());
    }
    let keys = computers.iter().map(|computer| computer.key.clone());
    let are = keys.map(Reference::Key).collect();
    let known = host.query(identity_role::ask::Who { are }).await?;
    let names = known.into_iter().map(|known| Some(known?.read()?.name));
    Ok(names.collect())
}

async fn mine(host: &Host, reader: Option<u64>, voters: &[Voter]) -> Result<Vec<Own>, Error> {
    let Some(owner) = reader else {
        return Ok(Vec::new());
    };
    let computers = computers(host, owner).await?;
    let names = names(host, &computers).await?;
    let is_shared = |name: &String| {
        let same = names.iter().flatten().filter(|other| *other == name);
        same.count() > 1
    };
    let mine = computers.into_iter().zip(&names).map(|(computer, name)| {
        let Computer { key, beside, .. } = computer;
        let own = Own {
            key,
            beside,
            name: name.clone().filter(|name| !is_shared(name)),
            validates: false,
        };
        let validates = voters.iter().any(|voter| own.is(&voter.key));
        Own { validates, ..own }
    });
    Ok(mine.collect())
}

/// What an `Op::Place` has to name for a program to do there all it may; none where it does.
fn placing(there: Permitted) -> Option<Vec<Capability>> {
    let Permitted {
        grants,
        optional,
        does,
        placed,
    } = there;
    let may = grants.grants.into_iter().chain(optional);
    let powers = may.filter(|power| over_a_computer(*power)).collect();
    let beside = unheld(&does, powers);
    let is_whole = placed & beside.is_empty();
    (!is_whole).then(|| [does, beside].concat())
}

async fn there(host: &Host, program: &str, key: Vec<u8>) -> Result<There, Error> {
    let asked = ask::Permits {
        programs: vec![program.to_owned()],
        node: Some(key.clone()),
    };
    let (permits, place) = futures::try_join!(host.query(asked), place(host, program, &key))?;
    let permitted = permits.into_iter().flatten().find_map(|there| there.read());
    let permitted = permitted.unwrap_or_default();
    Ok(There {
        key,
        place,
        runs: permitted.placed,
        placing: placing(permitted),
    })
}

/// How a storage of the kind `program` offers is added; none where it doesn't say.
async fn kind(host: &Host, program: &str, mine: &[Own]) -> Result<Option<Kind>, Error> {
    let live = programs_role::ask::Program(program.to_owned());
    let (_, live) = host.query(live).await?;
    let (Some(live), Ok(form)) = (live, form(host, program).await) else {
        return Ok(None);
    };
    let code = schedule_view::code_id(&live.code);
    let each = mine.iter().map(|own| there(host, program, own.key.clone()));
    let row = computers_view::row(host, program, &code);
    let (row, there) = futures::try_join!(row, try_join_all(each))?;
    Ok(Some(Kind {
        program: program.to_owned(),
        form,
        waits: row.lacks_a_need(),
        there,
    }))
}

async fn listed(host: &Host, storage: Storage, stopped: Option<String>) -> Listed {
    let form = form(host, &storage.program);
    let place = place(host, &storage.program, &storage.node);
    let (form, place) = futures::join!(form, place);
    Listed {
        form: form.ok(),
        place: place.ok().flatten(),
        storage,
        stopped,
    }
}

pub(crate) async fn kept(host: Host, reader: Option<u64>) -> Result<Kept, Error> {
    let (network, titles, voters, asks_somebody) = futures::try_join!(
        storages(&host),
        offers(&host),
        voters::each(&host),
        open::asks_somebody(&host),
    )?;
    let voters = voters.unwrap_or_default();
    let (readers, mine) =
        futures::try_join!(readers(&host, &network), mine(&host, reader, &voters))?;
    let kinds = titles
        .iter()
        .map(|(program, _)| kind(&host, program, &mine));
    let each = network.listed().into_iter().map(|(storage, standing)| {
        let stopped = standing.and_then(|standing| standing.stopped);
        listed(&host, storage, stopped)
    });
    let (kinds, each) = futures::join!(try_join_all(kinds), join_all(each));
    let kinds = kinds?;
    let votes = voters.iter().filter_map(|voter| voter.votes);
    Ok(Kept {
        copies: network.copies,
        stowing: network.pass(),
        each,
        titles,
        kinds: kinds.into_iter().flatten().collect(),
        readers,
        is_asked: votes.map(Some).any(|account| account == reader),
        mine,
        asks_somebody,
    })
}
