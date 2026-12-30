//! Making a link and ending one: the password is drawn here and stays on its maker's devices, and
//! identity gets the key it signs with, from the reader's account or by the validators' vote.
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ed25519_dalek::{Signer, SigningKey};
use files_sealed::settings::{self, Shared, Write};
use identity_contract::{Contract, EphemeralUse, Op, ResourceAddress, Rights};
use valset_contract::{Contract as Valset, Motion, Op as Vote};
use view::host::Ended;
use view::methods::{HostRandom, Submit};
use view::prelude::*;

use crate::{Act, Acting, SHEET, Shares, Thing, Ways, password_at};

const DUCK: &str = "duck://";
const SECRET_BYTES: u32 = 32;

/// What `password` opens at `page`: all of it stands after the `#`, which no browser sends to the page's
/// own server. It names the program and the last part of the thing's id, never a folder.
pub(crate) fn link(
    page: &str,
    chain: &str,
    place: &ResourceAddress,
    password: &str,
) -> Option<String> {
    let last = |path: &str| path.rsplit('/').next().unwrap_or_default().to_owned();
    let (program, name) = (last(&place.program), last(&place.id));
    let named = ducklink::mint(chain, &program, &[&name]);
    let at = named.or_else(|| ducklink::mint(chain, &program, &[]))?;
    let at = at.strip_prefix(DUCK)?;
    let page = page.trim_end_matches('/');
    Some(format!("{page}/#{at}?access={password}"))
}

/// The link that opens the thing at `place` here, with this sheet over it.
pub(crate) fn leads_here(chain: &str, place: &ResourceAddress) -> Option<String> {
    let parts = place.id.split('/').filter(|part| !part.is_empty());
    let tail: Vec<&str> = parts.chain([SHEET]).collect();
    ducklink::mint(chain, &place.program, &tail)
}

/// What the validators' people are told beside an op they are asked for, and the link that whoever asked
/// is brought back to once it ended, where they are told of that.
struct Asked {
    note: String,
    from: Option<String>,
}

impl Asked {
    fn about(thing: &Thing, chain: &str, ways: &Ways, note: String) -> Asked {
        let from = leads_here(chain, &thing.place).filter(|_| ways.tells);
        Asked { note, from }
    }

    fn votes(self, motion: Motion) -> Vote {
        let Asked { note, from } = self;
        match from {
            Some(from) => Vote::AskFrom { motion, note, from },
            None => Vote::Ask { motion, note },
        }
    }
}

/// Whether this network's valset tells whoever asks how it ended.
pub(crate) async fn tells(host: &Host) -> bool {
    let asked = Asked {
        note: String::new(),
        from: Some(String::new()),
    };
    let op = abi::encode(&asked.votes(Motion::Door { open: true }));
    vote_view::reads(host, valset_contract::PROGRAM, op).await
}

fn begins<V: Shares>(view: &mut V, act: Act, sending: Task<()>, cx: &mut Context<V>) {
    let links = view.links();
    links.refused = None;
    links.acting = Some(Acting {
        act,
        has_landed: false,
        _sending: sending,
    });
    cx.notify();
}

fn comes_to<V: Shares>(view: &mut V, refused: Option<String>, cx: &mut Context<V>) {
    let links = view.links();
    links.acting = None;
    links.ends = None;
    links.refused = refused;
    cx.notify();
}

/// Holds the press until the sheet has read what it did, so that nobody sends the same twice; one that did
/// nothing is let go of at once, with why. Only the sheet reads again, never the page or file it stands over.
fn lands<V: Shares>(view: &mut V, ended: &Ended, cx: &mut Context<V>) {
    let why = design::ended(ended);
    if why.is_some() {
        return comes_to(view, why.filter(|_| !ended.is_declined()), cx);
    }
    let links = view.links();
    if let Some(acting) = &mut links.acting {
        acting.has_landed = true;
    }
    links.listed.ask_anew();
    let thing = links.thing.as_ref().filter(|_| links.is_shown);
    if let Some(place) = thing.map(|thing| thing.place.clone()) {
        crate::list(view, place, cx);
    }
}

/// Lets go of a press that landed, once nothing the sheet shows was read before it did.
pub(crate) fn shows_what_came<V: Shares>(view: &mut V, cx: &mut Context<V>) {
    let links = view.links();
    let acting = links.acting.as_ref();
    let has_landed = acting.is_some_and(|acting| acting.has_landed);
    let is_behind = links.listed.is_behind() | links.ways.is_behind();
    if has_landed & !is_behind {
        links.makes_another = false;
        comes_to(view, None, cx);
    }
}

pub(crate) fn make<V: Shares>(view: &mut V, cx: &mut Context<V>) {
    if view.links().acting.is_some() {
        return;
    }
    let drawn = cx.host().ask::<HostRandom>(SECRET_BYTES);
    let drawing = cx.land(drawn, |view: &mut V, drawn, cx| {
        let secret = drawn.map(<[u8; SECRET_BYTES as usize]>::try_from);
        match secret {
            Ok(Ok(secret)) => sends(view, secret, cx),
            Ok(Err(_)) => comes_to(view, Some(say!(no_password_was_made).to_owned()), cx),
            Err(refused) => comes_to(view, Some(design::sentence(&refused)), cx),
        }
    });
    begins(view, Act::Makes, drawing, cx);
}

/// Keeps the password before the op leaves, so that a link that opens is never one nobody can give.
fn sends<V: Shares>(view: &mut V, secret: [u8; SECRET_BYTES as usize], cx: &mut Context<V>) {
    let (chain, reader) = (view.chain().to_owned(), view.reader());
    let links = view.links();
    let Some((thing, ways)) = links.thing.clone().zip(links.ways.ready()) else {
        return comes_to(view, None, cx);
    };
    let until = links.until(ways.now);
    let by_the_vote = ways.is_closed;
    let network = design::network_called(&chain);
    let note = opening_note(&thing, until, ways.leads_home.then_some(network));
    let asked = by_the_vote.then(|| Asked::about(&thing, &chain, ways, note));
    let secret = SigningKey::from_bytes(&secret);
    let key = secret.verifying_key().to_bytes().to_vec();
    let bound = EphemeralUse {
        network: mls_view::network(&chain).into_bytes(),
        place: thing.place.clone(),
        rights: Rights::Read,
        until,
        by: reader.filter(|_| !by_the_vote),
    };
    let op = Op::AddEphemeralKey {
        key: key.clone(),
        place: thing.place.clone(),
        rights: bound.rights,
        until,
        proof: secret.sign(&bound.signed()).to_bytes().to_vec(),
    };
    let password = URL_SAFE_NO_PAD.encode(secret.to_bytes());
    if let Err(refused) = keeps(view, &key, Some(password), cx) {
        return comes_to(view, Some(design::sentence(&refused)), cx);
    }
    let sent = send(cx.host(), op, asked);
    let sending = cx.hear(sent, move |view: &mut V, ended, cx| {
        let has_no_link = matches!(ended, Ended::Refused(_) | Ended::Unsent(_) | Ended::Lost);
        if has_no_link {
            forgets(view, &key, cx);
        }
        lands(view, &ended, cx);
    });
    begins(view, Act::Makes, sending, cx);
}

pub(crate) fn end<V: Shares>(view: &mut V, key: Vec<u8>, cx: &mut Context<V>) {
    let (chain, reader) = (view.chain().to_owned(), view.reader());
    let links = view.links();
    let link = links.links().iter().find(|link| link.key.key == key);
    let thing = links.thing.clone().filter(|_| links.acting.is_none());
    let Some(((link, ways), thing)) = link.zip(links.ways.ready()).zip(thing) else {
        return;
    };
    let ends_it_herself = ways.ends(&link.key, reader);
    let note = ending_note(&thing);
    let asked = (!ends_it_herself).then(|| Asked::about(&thing, &chain, ways, note));
    let sent = send(
        cx.host(),
        Op::RemoveEphemeralKey { key: key.clone() },
        asked,
    );
    let ended = key.clone();
    let sending = cx.hear(sent, move |view: &mut V, answer, cx| {
        if ends_it_herself & matches!(answer, Ended::Applied(_)) {
            forgets(view, &ended, cx);
        }
        lands(view, &answer, cx);
    });
    begins(view, Act::Ends(key), sending, cx);
}

/// From the reader's own account, or as what the validators' people are asked for.
async fn send(host: Host, op: Op, asked: Option<Asked>) -> Ended {
    let Some(asked) = asked else {
        let sent = host.ask::<Submit<Contract>>(op).await;
        return host.ended(identity_contract::PROGRAM, sent).await;
    };
    let motion = Motion::Role {
        role: abi::role::IDENTITY.to_owned(),
        op: abi::encode(&op),
    };
    let sent = host.ask::<Submit<Valset>>(asked.votes(motion)).await;
    host.ended(valset_contract::PROGRAM, sent).await
}

/// `leads_to` is the network whose computer a link leads to, where one does.
pub(crate) fn opening_note(thing: &Thing, until: u64, leads_to: Option<&str>) -> String {
    let name = thing.name.as_str();
    let day = design::day(until);
    let address = leads_to.map(|network| say!(they_see_its_address, network));
    let lines = [
        Some(say!(note_opens, name)),
        Some(say!(open_until, day)),
        Some(say!(note_shows).to_owned()),
        address,
        Some(say!(note_declined).to_owned()),
    ];
    let lines: Vec<String> = lines.into_iter().flatten().collect();
    lines.join("\n")
}

pub(crate) fn ending_note(thing: &Thing) -> String {
    let name = thing.name.as_str();
    let ends = say!(note_ends, name);
    let stays = say!(what_was_read_stays);
    format!("{ends}\n{stays}")
}

fn keeps<V: Shares>(
    view: &mut V,
    key: &[u8],
    password: Option<String>,
    cx: &mut Context<V>,
) -> Result<(), Error> {
    let value = password.map(|password| settings::encode(&password));
    Shared::edit(view, Write::Edit, vec![(password_at(key), value)], cx)
}

fn forgets<V: Shares>(view: &mut V, key: &[u8], cx: &mut Context<V>) {
    if let Err(refused) = keeps(view, key, None, cx) {
        cx.log_refused("forgetting a link's password", &refused);
    }
}
