//! What the card of whoever has to agree says of an op of halo's that the network votes on (the `confirming`
//! trait). What a computer's owner signs alone keeps the card of `warning/`, so it gets no words here.
use ::program::{Error, QueryCtx};
use confirming_trait::{Confirming, Fact, Said, Sending, Words, in_each};
use identity_role::CallsAccount as _;

use crate::coordinators::coordinators;
use crate::logs::its_title;
use crate::placements::account_of;
use crate::sentences::PACK;
use crate::{Capability, Coordinator, Given, Grants, Halo, Op};

impl Confirming for Halo {
    fn words(ctx: &QueryCtx, sending: Sending) -> Result<Vec<Said>, Error> {
        let Ok(op) = abi::decode::<Op>(&sending.op) else {
            return Ok(Vec::new());
        };
        match &op {
            Op::SendWork {
                node,
                program,
                sends,
            } => sent(ctx, node, program, *sends),
            Op::Permit {
                program,
                add,
                optional,
            } => permitted(ctx, program, add, optional),
            Op::ChangeCoordinators { add, remove } => meeting(ctx, add, remove),
            Op::OpenByLink { through } => found_by_link(ctx, through),
            _ => Ok(Vec::new()),
        }
    }
}

fn sent(ctx: &QueryCtx, node: &[u8], program: &str, sends: bool) -> Result<Vec<Said>, Error> {
    let account = account_of(ctx, node)?;
    let named = account
        .map(|account| ctx.called_apart(account))
        .transpose()?;
    let app = its_title(ctx, program)?;
    Ok(in_each(&PACK, || {
        let computer = match &named {
            Some(name) => name.clone(),
            None => say!(computer_of_key, key = first_digits(node)),
        };
        match sends {
            true => Words::of(say!(computer_also_gets_the_work_of_app, app, computer))
                .follows(say!(whoever_runs_it_reads_that_work)),
            false => Words::of(say!(computer_no_longer_gets_the_work_of_app, app, computer))
                .follows(say!(work_aimed_at_it_still_goes_there)),
        }
    }))
}

fn permitted(
    ctx: &QueryCtx,
    program: &str,
    add: &Grants,
    optional: &[Capability],
) -> Result<Vec<Said>, Error> {
    let app = its_title(ctx, program)?;
    let more = optional.iter().filter(|power| !add.grants.contains(power));
    let may = Given {
        powers: add.grants.iter().chain(more).copied().collect(),
        targets: add.targets.clone(),
        ..Given::default()
    };
    Ok(in_each(&PACK, || {
        Words::of(say!(app_may_do_more_on_computers, app))
            .fact(say!(it_may), design::powers(&may))
            .follows(say!(only_where_the_owner_allows_it))
    }))
}

fn meeting(ctx: &QueryCtx, add: &[Coordinator], remove: &[Vec<u8>]) -> Result<Vec<Said>, Error> {
    let added: Vec<String> = add.iter().map(|server| server.at.clone()).collect();
    let removed = addresses(&coordinators(ctx)?.list, remove);
    Ok(in_each(&PACK, || {
        let rows = [(say!(added), &added), (say!(removed), &removed)];
        let rows = rows.into_iter().filter(|(_, servers)| !servers.is_empty());
        let rows = rows.map(|(label, servers)| Fact::new(label, servers.join(", ")));
        Words::of(say!(meeting_servers_change)).facts(rows)
    }))
}

/// valset asks for this card while it answers, so it can't be asked back whether its computers still show
/// their address: the sentence says that condition itself.
fn found_by_link(ctx: &QueryCtx, through: &[Vec<u8>]) -> Result<Vec<Said>, Error> {
    if through.is_empty() {
        return Ok(in_each(&PACK, || {
            Words::of(say!(network_no_longer_found_by_link)).follows(say!(servers_forget_it))
        }));
    }
    let servers = addresses(&coordinators(ctx)?.list, through);
    Ok(in_each(&PACK, || {
        let told = design::agreed_to_with_a_short_link(&servers, false);
        let words = Words::of(say!(network_is_found_by_link));
        let words = told.into_iter().fold(words, Words::follows);
        words.follows(say!(public_links_may_show_the_address))
    }))
}

/// Each server's address by its key, and a key listed nowhere by its first digits.
fn addresses(listed: &[Coordinator], keys: &[Vec<u8>]) -> Vec<String> {
    let address = |key: &Vec<u8>| {
        let server = listed.iter().find(|server| server.key == *key);
        server.map_or_else(|| first_digits(key), |server| server.at.clone())
    };
    keys.iter().map(address).collect()
}

fn first_digits(key: &[u8]) -> String {
    abi::hex(key).chars().take(8).collect()
}
