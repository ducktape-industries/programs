//! The domains the network's owners connect and the addresses they open: who reads each, and the
//! key its mail is sealed to, which ends when somebody or some device that held it leaves.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx, already_exists, invalid, not_found, stale};
use ::program::{unauthorized, unexpected_reply, wrong_state};
use abi::open::{Later, Open};
use identity_contract::{Query as Identity, Reply as Known};
use ownership_contract::{
    Adopted, GroupId, Party, Rule, acts_for, adopt, network_owners, recorded_owner,
};
use store::Kind as _;

use crate::closing::{is_closed, known_by, stays_known};
use crate::discussed::{carried, follow};
use crate::later::{self, PAGE};
use crate::state::{
    CARRIERS, CLOSED, MAILBOXES, MailboxRow, NAMES, NEXT_MAIL, NEXT_MAILBOX, READING,
};
use crate::{
    ADDRESSES, AccountNumber, Address, Carrier, Mailbox, MailboxId, MailboxKey, PageRequest,
    PageResponse, Stamp, Taking, address, address_key, domain,
};
use crate::{names, notices};

pub(crate) const X_WING_KEY: usize = 1216;

pub(crate) fn now(ctx: &QueryCtx) -> Stamp {
    let env = ctx.env();
    Stamp {
        height: env.height,
        time: env.time,
    }
}

/// The network's owners group, once the sender is one of it.
fn by_an_owner(ctx: &ExecCtx) -> Result<GroupId, Error> {
    let account = ctx.sender_account()?;
    if let Some(owners) = network_owners(ctx)?
        && acts_for(ctx, &Party::Group(owners), account)?
    {
        return Ok(owners);
    }
    Err(unauthorized(
        "a member of the network's owners group connects a domain, opens an address and says who reads it: ask one of them (ownership's Owners) to sign this, through approvals",
    ))
}

/// Writes an address's row with no claim, which would make it the account's whose frame this is. The
/// mailbox it had before, closed and not cleared yet, is what its earlier mails are known by.
pub(crate) fn keep_address(ctx: &ExecCtx, address: &str, mailbox: MailboxId) -> Result<(), Error> {
    if known_by(ctx, address, mailbox)? != mailbox {
        stays_known(ctx, address, mailbox)?;
    }
    ctx.set(address_key(address), abi::encode(&mailbox));
    Ok(())
}

/// What ownership is told of an address as it opens: it is every owner's of the network, till one hands
/// it on.
fn theirs(address: &str, owners: GroupId) -> Adopted {
    Adopted {
        key: address_key(address),
        owner: Party::Group(owners),
        kind: Some(Address::KIND.to_owned()),
        rule: Rule::OwnerOnly,
    }
}

/// Tells ownership of a page of the addresses opened before it was told of any: a walk over older rows.
pub(crate) fn tell_ownership_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
) -> Result<Option<Vec<u8>>, Error> {
    let Some(owners) = network_owners(ctx)? else {
        return Ok(None);
    };
    let page = PageRequest {
        after,
        limit: Some(PAGE),
    };
    let page = MAILBOXES.range(ctx, &page)?;
    let opened = page.items.iter();
    let opened = opened.map(|(_, row)| theirs(&row.address, owners));
    adopt(ctx, opened.collect())?;
    Ok(page.next)
}

/// Refused while ownership has no record of an address: it judges no write of such a row, so anybody's
/// would do.
fn is_judged(ctx: &QueryCtx, address: &str) -> Result<(), Error> {
    match recorded_owner(ctx, address_key(address))? {
        Some(_) => Ok(()),
        None => Err(wrong_state(format!(
            "ownership has not been told of {address} yet, so nobody decides about it: that is done within a few blocks of an upgrade, and where it isn't, CarryOn goes on with it or says what refuses it"
        ))),
    }
}

/// Refused unless the sender decides about an address: its row is written again, and ownership judges
/// that write.
pub(crate) fn decided_by_the_sender(
    ctx: &ExecCtx,
    address: &str,
    mailbox: MailboxId,
) -> Result<(), Error> {
    is_judged(ctx, address)?;
    keep_address(ctx, address, mailbox)
}

/// Takes an address's row out, which ownership judges too.
pub(crate) fn given_up(ctx: &ExecCtx, address: String) -> Result<(), Error> {
    is_judged(ctx, &address)?;
    ADDRESSES.remove(ctx, &address);
    Ok(())
}

/// The mailbox an address has, unless it was closed and only waits to be cleared.
pub(crate) fn mailbox_at(ctx: &QueryCtx, address: &str) -> Result<Option<MailboxId>, Error> {
    let Some(mailbox) = ADDRESSES.get(ctx, &address.to_owned())? else {
        return Ok(None);
    };
    Ok((!is_closed(ctx, mailbox)?).then_some(mailbox))
}

/// A mailbox by its number: one that appeared under an ending has the readers and the key of that one.
pub(crate) fn found(ctx: &QueryCtx, mailbox: MailboxId) -> Result<Option<MailboxRow>, Error> {
    let Some(name) = NAMES.get(ctx, &mailbox)? else {
        return MAILBOXES.get(ctx, &mailbox);
    };
    if CLOSED.has(ctx, &mailbox) {
        return Ok(None);
    }
    let within = MAILBOXES.get(ctx, &name.within)?;
    Ok(within.map(|within| MailboxRow {
        address: name.address,
        opened: name.opened,
        ..within
    }))
}

pub(crate) fn row(ctx: &QueryCtx, mailbox: MailboxId) -> Result<MailboxRow, Error> {
    found(ctx, mailbox)?.ok_or_else(|| not_found(format!("there is no mailbox {mailbox}")))
}

/// Who reads a mailbox: nobody, once it is closed.
pub(crate) fn readers_of(ctx: &QueryCtx, mailbox: MailboxId) -> Result<Vec<AccountNumber>, Error> {
    let home = MAILBOXES.get(ctx, &names::home(ctx, mailbox)?)?;
    Ok(home.map(|home| home.readers).unwrap_or_default())
}

pub(crate) fn next_number(ctx: &ExecCtx) -> Result<MailboxId, Error> {
    let mailbox = NEXT_MAILBOX.get(ctx)?.unwrap_or(1);
    NEXT_MAILBOX.put(ctx, &(mailbox + 1));
    Ok(mailbox)
}

pub(crate) fn read_by_the_sender(
    ctx: &ExecCtx,
    mailbox: MailboxId,
) -> Result<(AccountNumber, MailboxRow), Error> {
    let account = ctx.sender_account()?;
    let row = row(ctx, mailbox)?;
    match row.readers.contains(&account) {
        true => Ok((account, row)),
        false => Err(unauthorized(format!(
            "account {account} is no reader of {}",
            row.address
        ))),
    }
}

pub(crate) fn carrier_of(ctx: &QueryCtx, address: &str) -> Result<Carrier, Error> {
    let domain = domain(address).to_owned();
    (CARRIERS.get(ctx, &domain)?)
        .ok_or_else(|| wrong_state(format!("{domain} has no carrier: connect it first")))
}

pub(crate) fn connect(ctx: &ExecCtx, carrier: Carrier) -> Result<(), Error> {
    by_an_owner(ctx)?;
    let named = address(&format!("any@{}", carrier.domain));
    let Some(domain) = named.as_deref().map(domain).map(str::to_owned) else {
        return Err(invalid(format!(
            "{:?} is no domain: write it as in example.org",
            carrier.domain
        )));
    };
    if carrier.opens.len() != X_WING_KEY {
        return Err(invalid(format!(
            "a carrier's opening key is {X_WING_KEY} bytes, the X-Wing key it printed"
        )));
    }
    let carrier = Carrier {
        domain: domain.clone(),
        ..carrier
    };
    CARRIERS.put(ctx, &domain, &carrier);
    Ok(())
}

fn people(ctx: &QueryCtx, readers: Vec<AccountNumber>) -> Result<Vec<AccountNumber>, Error> {
    let readers: BTreeSet<_> = readers.into_iter().collect();
    if readers.is_empty() {
        return Err(invalid(
            "readers is empty: name at least one person who reads this address",
        ));
    }
    for reader in &readers {
        let is_a_person = conversations_contract::foreign::is_a_person(ctx, *reader)?;
        if !is_a_person {
            return Err(invalid(format!(
                "account {reader} is no person of this network, and only people read an address: its mail is sealed to its readers' own devices"
            )));
        }
    }
    Ok(readers.into_iter().collect())
}

fn begins_to_read(ctx: &ExecCtx, mailbox: MailboxId, reader: AccountNumber) -> Result<(), Error> {
    let newest = NEXT_MAIL.get(ctx)?.unwrap_or(1) - 1;
    READING.put(ctx, &(reader, mailbox), &newest);
    follow(ctx, mailbox, reader, true);
    Ok(())
}

pub(crate) fn open(ctx: &ExecCtx, written: &str, readers: Vec<AccountNumber>) -> Result<(), Error> {
    let owners = by_an_owner(ctx)?;
    let address = address(written).ok_or_else(|| {
        invalid(format!(
            "{written:?} is no address: write it as in support@example.org"
        ))
    })?;
    carrier_of(ctx, &address)?;
    if let Some(there) = mailbox_at(ctx, &address)? {
        return Err(already_exists(match names::within(ctx, there)? {
            Some(ending) => format!(
                "{address} appeared under mailbox {ending} with its first mail: whoever reads that one reads it"
            ),
            None => format!("{address} is open already: SetReaders changes who reads it"),
        }));
    }
    let readers = people(ctx, readers)?;
    let mailbox = next_number(ctx)?;
    keep_address(ctx, &address, mailbox)?;
    adopt(ctx, vec![theirs(&address, owners)])?;
    let row = MailboxRow {
        address,
        readers,
        key: None,
        holders: Vec::new(),
        opened: now(ctx),
    };
    MAILBOXES.put(ctx, &mailbox, &row);
    for reader in row.readers {
        begins_to_read(ctx, mailbox, reader)?;
    }
    ctx.set_return_data(abi::encode(&mailbox));
    Ok(())
}

pub(crate) fn set_readers(
    ctx: &ExecCtx,
    mailbox: MailboxId,
    readers: Vec<AccountNumber>,
) -> Result<(), Error> {
    let mut row = row(ctx, mailbox)?;
    names::has_its_own_readers(ctx, mailbox)?;
    decided_by_the_sender(ctx, &row.address, mailbox)?;
    let readers = people(ctx, readers)?;
    let (stay, left): (Vec<_>, Vec<_>) =
        (row.readers.iter().copied()).partition(|reader| readers.contains(reader));
    for reader in &left {
        READING.remove(ctx, &(*reader, mailbox));
        follow(ctx, mailbox, *reader, false);
    }
    let joined = readers.iter().filter(|reader| !stay.contains(reader));
    for reader in joined {
        begins_to_read(ctx, mailbox, *reader)?;
    }
    row.readers = readers;
    MAILBOXES.put(ctx, &mailbox, &row);
    if left.is_empty() {
        return Ok(());
    }
    for reader in left {
        notices::tell_over(ctx, (reader, mailbox), (0, 0))?;
    }
    later::go_on(ctx)
}

fn departed(ctx: &QueryCtx, accounts: Vec<AccountNumber>) -> Result<Vec<u64>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    match ctx.query(&identity, &Identity::Departures { accounts })? {
        Known::Departures(counts) => Ok(counts),
        other => Err(unexpected_reply(&identity, "Departures", &other)),
    }
}

pub(crate) fn taking(ctx: &QueryCtx, row: &MailboxRow) -> Result<Taking, Error> {
    if row.key.is_none() {
        return Ok(Taking::NotYet);
    }
    let (accounts, then): (Vec<_>, Vec<_>) = row.holders.iter().copied().unzip();
    let all_read_it = accounts.iter().all(|holder| row.readers.contains(holder));
    let nobody_went = all_read_it && departed(ctx, accounts)? == then;
    Ok(match nobody_went {
        true => Taking::Mail,
        false => Taking::NewKeyOwed,
    })
}

pub(crate) fn takes_mail_under(ctx: &QueryCtx, row: &MailboxRow, key: u32) -> Result<(), Error> {
    let taking = taking(ctx, row)?;
    if taking != Taking::Mail {
        return Err(wrong_state(format!(
            "{} takes no mail yet: one of its readers opens Email once, and their app makes its key",
            row.address
        )));
    }
    let newest = row.key.as_ref().map(|key| key.n);
    match newest == Some(key) {
        true => Ok(()),
        false => Err(stale(format!(
            "{} has key {newest:?} now, not {key}: seal it again",
            row.address
        ))),
    }
}

pub(crate) fn set_key(
    ctx: &ExecCtx,
    mailbox: MailboxId,
    public: Vec<u8>,
    post: u64,
) -> Result<(), Error> {
    names::has_its_own_readers(ctx, mailbox)?;
    let (by, mut row) = read_by_the_sender(ctx, mailbox)?;
    if public.len() != X_WING_KEY {
        return Err(invalid(format!("an X-Wing key is {X_WING_KEY} bytes")));
    }
    let carried = carried(ctx, mailbox, by, post)?;
    let stands = taking(ctx, &row)? == Taking::Mail;
    let same = (row.key.as_ref()).is_some_and(|key| key.public == public);
    let mut holders: BTreeSet<_> = carried.holders.into_iter().collect();
    let n = match (&row.key, stands, same) {
        (None, _, _) => 1,
        (Some(key), true, true) => {
            holders.extend(row.holders.iter().map(|(holder, _)| *holder));
            key.n
        }
        (Some(key), false, false) => key.n + 1,
        (Some(key), true, false) => {
            return Err(stale(format!(
                "{}'s key {} stands: read it from message {}",
                row.address, key.n, key.post
            )));
        }
        (Some(_), false, true) => {
            return Err(wrong_state(format!(
                "a device that held this key left {}: make another",
                row.address
            )));
        }
    };
    let holders: Vec<_> = holders.into_iter().collect();
    let counts = departed(ctx, holders.clone())?;
    row.holders = holders.into_iter().zip(counts).collect();
    row.key = Some(MailboxKey {
        n,
        public,
        post,
        generation: carried.generation,
        epoch: carried.epoch,
        by,
    });
    MAILBOXES.put(ctx, &mailbox, &row);
    Ok(())
}

fn view(ctx: &QueryCtx, id: MailboxId, row: MailboxRow) -> Result<Open<Mailbox>, Error> {
    let taking = taking(ctx, &row)?;
    Ok(Open::from(Mailbox {
        id,
        address: row.address,
        readers: row.readers,
        key: row.key,
        taking,
        opened: row.opened,
        within: Later(names::within(ctx, id)?),
    }))
}

pub(crate) fn shown(ctx: &QueryCtx, mailbox: MailboxId) -> Result<Option<Open<Mailbox>>, Error> {
    let row = found(ctx, mailbox)?;
    row.map(|row| view(ctx, mailbox, row)).transpose()
}

pub(crate) fn at(ctx: &QueryCtx, written: &str) -> Result<Option<Open<Mailbox>>, Error> {
    let Some(address) = address(written) else {
        return Ok(None);
    };
    match mailbox_at(ctx, &address)? {
        Some(mailbox) => shown(ctx, mailbox),
        None => Ok(None),
    }
}

pub(crate) fn takes(ctx: &QueryCtx, written: &str) -> Result<Option<Open<Mailbox>>, Error> {
    let Some(address) = address(written) else {
        return Ok(None);
    };
    match names::taker(ctx, &address)? {
        Some(mailbox) => shown(ctx, mailbox),
        None => Ok(None),
    }
}

pub(crate) fn listed(
    ctx: &QueryCtx,
    reader: Option<AccountNumber>,
    page: &PageRequest,
) -> Result<PageResponse<Open<Mailbox>>, Error> {
    let numbers = match reader {
        Some(reader) => READING
            .range_of(ctx, &reader, page)?
            .map(|((_, mailbox), _)| mailbox),
        None => MAILBOXES.range(ctx, page)?.map(|(mailbox, _)| mailbox),
    };
    numbers.try_map(|mailbox| view(ctx, mailbox, row(ctx, mailbox)?))
}

pub(crate) fn carriers(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<Open<Carrier>>, Error> {
    Ok(CARRIERS
        .range(ctx, page)?
        .map(|(_, carrier)| Open::from(carrier)))
}
