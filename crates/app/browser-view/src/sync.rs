//! Sync between this account's devices, end to end: each device's tabs, pages visited and
//! bookmarks sealed under one sync key and kept at an untrusted relay, that key wrapped in
//! `.browser/keys` to each device whose browser entry the account's key signed in identity.
use std::collections::BTreeMap;

use borsh::{BorshDeserialize, BorshSerialize};
use files::{BlobId, Change, Content};
use view::design::{self, Ladder};
use view::methods::{
    BlobBody, HostRandom, KeySign, LinkAsk, LinkContent, LinkPut, LinkRead, LinkWrite, NewBlob,
    PutBlobs, Signing, Submit, Submitted,
};
use view::prelude::*;
use view::{Div, Stateful};

use crate::marks::Bookmark;
use crate::{Browser, Visit};

pub(crate) const DEVICE_SECRET: &str = "sync/device";

pub(crate) const PROGRAM: &str = "ducktape-industries/browser";

const NO_MLS: [u8; 32] = [0; 32];

const PAGE: u64 = 50;

const SEEN: &str = "sync/seen";

const RELAY: &str = "https://browser.ducktape.industries/v1";

const MAILBOX: &str = "ducktape-browser/mailbox/v1";

const EPOCH: u64 = 0;

const KEY_ID: usize = 8;

pub(crate) const WAITING: &str =
    "Open the browser on one of your other devices, and it lets this one in.";
const NO_NAME: &str = "Sync needs your account's name for its home folder.";
const NOT_YOURS: &str =
    "Another account made the .browser folder in your home or its keys file, so sync stays off.";
pub(crate) const OPEN: &str = "Others may write the .browser folder in your home, so sync stays off.";
const UNOPENABLE: &str = "This device can't open the sync key.";
const MALFORMED: &str = "The keys file doesn't read, so sync stays off.";
pub(crate) const JOIN: &str = "Sync this device";
const JOIN_WHY: &str =
    "Your tabs and bookmarks then reach your other devices, sealed so only they read them.";

/// What one device shares: its tabs, the pages visited on it, newest first, and the bookmarks.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Shared {
    pub(crate) tabs: Vec<Visit>,
    pub(crate) recent: Vec<Visit>,
    pub(crate) bookmarks: Vec<Bookmark>,
    pub(crate) stamp: u64,
}

/// A device's state as it sends it: how many states it has sent, this one counted, and the state.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Sent {
    count: u64,
    shared: Shared,
}

/// A device's state as the relay keeps it: the sync key that sealed it, its nonce and its
/// ciphertext.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
struct Sealed {
    key: String,
    nonce: [u8; seal::NONCE],
    body: Vec<u8>,
}

/// The keys file: each sync key's wraps, by the agreement key of the entry each is wrapped to.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Keys {
    wraps: BTreeMap<String, BTreeMap<[u8; seal::KEY], Vec<u8>>>,
}

/// The highest count this device has taken from each device, by sync key and device.
pub(crate) type Seen = BTreeMap<String, u64>;

/// This device's own key pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Device {
    secret: [u8; seal::KEY],
    public: [u8; seal::KEY],
}

impl Device {
    pub(crate) fn of(secret: [u8; seal::KEY]) -> Self {
        Device {
            secret,
            public: seal::device_public(&secret),
        }
    }
}

/// Whose sync it is and where its folder is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    account: u64,
    folder: String,
}

impl Place {
    pub(crate) fn of(account: u64, name: &str) -> Self {
        Place {
            account,
            folder: format!("/home/{name}/.browser"),
        }
    }

    fn keys(&self) -> String {
        format!("{}/keys", self.folder)
    }

    fn sync_file_once_kept_on_chain(&self) -> String {
        format!("{}/sync", self.folder)
    }

    fn channel(&self) -> String {
        format!("browser/{}", self.account)
    }
}

/// Where this device stands with the sync key: the first to make one, holding one still wrapped
/// to a device no longer listed and so making the next, waiting to be let in, unable to open its
/// wrap, or holding the key by its id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Standing {
    First,
    Renew,
    Waiting,
    Unopenable,
    Holds(String, [u8; seal::KEY]),
}

pub(crate) fn standing(
    place: &Place,
    keys: &Keys,
    listed: &[[u8; seal::KEY]],
    device: &Device,
) -> Standing {
    let Some((id, wraps)) = keys.wraps.iter().next() else {
        return Standing::First;
    };
    let Some(wrapped) = wraps.get(&device.public) else {
        return Standing::Waiting;
    };
    let gone = wraps.keys().any(|public| !listed.contains(public));
    let channel = place.channel();
    let at = seal::WrapContext {
        channel_id: &channel,
        epoch: EPOCH,
    };
    match seal::unwrap(&device.secret, wrapped, &at) {
        Ok(_) if gone => Standing::Renew,
        Ok(key) => Standing::Holds(id.clone(), key),
        Err(_) => Standing::Unopenable,
    }
}

pub(crate) fn needed(listed: &[[u8; seal::KEY]]) -> usize {
    seal::NONCE + seal::KEY * listed.len()
}

pub(crate) fn unhex(text: &str) -> Option<Vec<u8>> {
    let digits = text.as_bytes();
    digits.len().is_multiple_of(2).then_some(())?;
    (digits.chunks(2))
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn message_id(id: &str, device: &[u8; seal::KEY]) -> String {
    format!("{id}/{}", hex(device))
}

pub(crate) fn slot(key: &[u8; seal::KEY], device: &[u8; seal::KEY]) -> String {
    let mailbox = seal::derived(key, MAILBOX);
    format!("{RELAY}/{}/{}", hex(&mailbox), hex(device))
}

fn opened(
    place: &Place,
    held: (&str, &[u8; seal::KEY]),
    device: &[u8; seal::KEY],
    kept: &[u8],
) -> Option<Sent> {
    let (id, key) = held;
    let sealed: Sealed = borsh::from_slice(kept).ok()?;
    if sealed.key != id {
        return None;
    }
    let channel = place.channel();
    let message = message_id(id, device);
    let at = seal::BodyContext {
        channel_id: &channel,
        message_id: &message,
        epoch: EPOCH,
        author: place.account,
    };
    let plain = seal::open_body(key, &sealed.nonce, &at, &sealed.body).ok()?;
    borsh::from_slice(&plain).ok()
}

pub(crate) fn sealed(
    place: &Place,
    held: (&str, &[u8; seal::KEY]),
    device: &Device,
    sent: &Sent,
    nonce: &[u8],
) -> Result<Vec<u8>, seal::Refused> {
    let (id, key) = held;
    let nonce = <[u8; seal::NONCE]>::try_from(nonce).map_err(|_| seal::Refused::TooLong)?;
    let channel = place.channel();
    let message = message_id(id, &device.public);
    let at = seal::BodyContext {
        channel_id: &channel,
        message_id: &message,
        epoch: EPOCH,
        author: place.account,
    };
    let plain = borsh::to_vec(sent).map_err(|_| seal::Refused::TooLong)?;
    let body = seal::seal_body(key, &nonce, &at, &plain)?;
    let sealed = Sealed {
        key: id.to_owned(),
        nonce,
        body,
    };
    borsh::to_vec(&sealed).map_err(|_| seal::Refused::TooLong)
}

pub(crate) fn wrapped(
    place: &Place,
    keys: &Keys,
    listed: &[[u8; seal::KEY]],
    held: (&str, &[u8; seal::KEY]),
    seeds: &[u8],
) -> Result<Keys, seal::Refused> {
    let (id, key) = held;
    let channel = place.channel();
    let at = seal::WrapContext {
        channel_id: &channel,
        epoch: EPOCH,
    };
    let mut seeds = seeds.chunks_exact(seal::KEY);
    let mut wraps = keys.wraps.get(id).cloned().unwrap_or_default();
    for public in listed {
        if wraps.contains_key(public) {
            continue;
        }
        let Some(seed) = seeds
            .next()
            .and_then(|seed| <[u8; seal::KEY]>::try_from(seed).ok())
        else {
            break;
        };
        wraps.insert(*public, seal::wrap(public, key, &at, &seed)?);
    }
    Ok(Keys {
        wraps: BTreeMap::from([(id.to_owned(), wraps)]),
    })
}

/// What one sync makes of the slots it read: the other devices' states it takes, the counts seen
/// after it, and this device's next state where the relay does not keep the one it has now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Turn {
    others: Vec<Shared>,
    seen: Seen,
    send: Option<Sent>,
}

pub(crate) fn turn(
    place: &Place,
    device: &Device,
    held: (&str, &[u8; seal::KEY]),
    slots: &BTreeMap<[u8; seal::KEY], Vec<u8>>,
    seen: &Seen,
    shared: &Shared,
) -> Turn {
    let (id, _) = held;
    let mut seen = seen.clone();
    let mut others = Vec::new();
    let mut kept = None;
    for (public, slot) in slots {
        let Some(sent) = opened(place, held, public, slot) else {
            continue;
        };
        if *public == device.public {
            kept = Some(sent);
            continue;
        }
        let highest = seen.entry(message_id(id, public)).or_default();
        if sent.count < *highest {
            continue;
        }
        *highest = sent.count;
        others.push(sent.shared);
    }
    let mine = seen.entry(message_id(id, &device.public)).or_default();
    let is_what_the_relay_keeps = kept.as_ref().is_some_and(|sent| {
        let same = sent.shared == *shared;
        let newest = sent.count >= *mine;
        same & newest
    });
    *mine = (*mine).max(kept.map_or(0, |sent| sent.count));
    let send = match is_what_the_relay_keeps {
        true => None,
        false => {
            *mine += 1;
            Some(Sent {
                count: *mine,
                shared: shared.clone(),
            })
        }
    };
    Turn { others, seen, send }
}

pub(crate) fn alone(policy: Option<&ownership::Policy>, account: u64) -> bool {
    policy.is_some_and(|policy| {
        let owned = policy.owner == ownership::Party::Account(account);
        let only_owner = policy.write == ownership::Writers::Owner;
        owned & only_owner
    })
}

/// How one sync ended: shared with the other devices whose states it took, this device not
/// listed yet, waiting to be let in, to be run again over what moved, or refused for the reason it
/// says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Synced {
    With(Vec<Shared>),
    Unlisted,
    Waiting,
    Moved,
    Refused(&'static str),
}

/// A folder and keys file found to be this account's alone, and this device's key pair.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Ready {
    place: Place,
    device: Device,
}

pub(crate) fn judged(
    place: &Place,
    guarded: Option<&str>,
    policy: Option<&ownership::Policy>,
    keys_owner: Option<&files::Party>,
) -> Result<(), &'static str> {
    let guarded_here = guarded == Some(place.folder.as_str());
    if !guarded_here {
        return Err(OPEN);
    }
    if !alone(policy, place.account) {
        return Err(OPEN);
    }
    let mine = files::Party::Account(place.account);
    match keys_owner.is_none_or(|owner| *owner == mine) {
        true => Ok(()),
        false => Err(NOT_YOURS),
    }
}

pub(crate) async fn sync(
    host: Host,
    account: u64,
    ready: Option<Ready>,
    shared: Shared,
) -> Result<(Option<Ready>, Synced), Error> {
    let ready = match ready {
        Some(ready) => ready,
        None => match settle(&host, account).await? {
            Ok(ready) => ready,
            Err(synced) => return Ok((None, synced)),
        },
    };
    let synced = exchange(&host, &ready, &shared).await?;
    Ok((Some(ready), synced))
}

async fn settle(host: &Host, account: u64) -> Result<Result<Ready, Synced>, Error> {
    let profile = host
        .query(identity::ask::Profile { number: account })
        .await?;
    let Some(name) = profile.map(|profile| profile.name) else {
        return Ok(Err(Synced::Refused(NO_NAME)));
    };
    let place = Place::of(account, &name);
    let device = device(host).await?;
    let owner = (host.query(files::ask::Owner {
        path: place.folder.clone(),
    }))
    .await?;
    match owner {
        Some(files::Party::Account(owner)) if owner == account => {}
        Some(_) => return Ok(Err(Synced::Refused(NOT_YOURS))),
        None => {
            let mkdir = Change::Mkdir {
                path: place.folder.clone(),
            };
            if !commit(host, None, mkdir).await? {
                return Ok(Err(Synced::Moved));
            }
        }
    }
    let keys = place.keys();
    let guarded = (host.query(files::ask::Guarded {
        path: keys.clone(),
    }))
    .await?;
    let on_the_file = guarded.as_deref() == Some(keys.as_str());
    let above_the_folder = guarded.as_deref() != Some(place.folder.as_str());
    let guarding = above_the_folder & !on_the_file;
    let guarded = match guarding {
        false => guarded,
        true => {
            let guard = files::Op::Guard {
                path: place.folder.clone(),
            };
            let shown = async || {
                let guarded = (host.query(files::ask::Guarded {
                    path: keys.clone(),
                }))
                .await?;
                Ok::<_, Error>(guarded.filter(|path| *path == place.folder))
            };
            match host.landed::<files::Files, _>(guard, shown).await? {
                Some(guarded) => Some(guarded),
                None => return Ok(Err(Synced::Moved)),
            }
        }
    };
    let policy = (host.query(ownership::ask::Effective {
        program: files::PROGRAM.into(),
        key: files::guard_key(&place.folder),
    }))
    .await?;
    let keys_owner = (host.query(files::ask::Owner { path: keys })).await?;
    let judgement = judged(
        &place,
        guarded.as_deref(),
        policy.as_ref(),
        keys_owner.as_ref(),
    );
    if let Err(why) = judgement {
        return Ok(Err(Synced::Refused(why)));
    }
    if !unkept(host, &place.sync_file_once_kept_on_chain()).await? {
        return Ok(Err(Synced::Moved));
    }
    Ok(Ok(Ready { place, device }))
}

async fn unkept(host: &Host, path: &str) -> Result<bool, Error> {
    let (snapshot, entry) = (host.query(files::ask::Stat {
        path: path.to_owned(),
        at: None,
    }))
    .await?;
    if entry.is_none() {
        return Ok(true);
    }
    let remove = Change::Remove {
        path: path.to_owned(),
    };
    commit(host, snapshot, remove).await
}

async fn exchange(host: &Host, ready: &Ready, shared: &Shared) -> Result<Synced, Error> {
    let Ready { place, device } = ready;
    let listed = listed(host, place.account).await?;
    if !listed.contains(&device.public) {
        return Ok(Synced::Unlisted);
    }
    let (snapshot, kept) = read(host, &place.keys()).await?;
    let keys = match kept {
        None => Keys::default(),
        Some(bytes) => match borsh::from_slice(&bytes) {
            Ok(keys) => keys,
            Err(_) => return Ok(Synced::Refused(MALFORMED)),
        },
    };
    let (keys, id, key) = match standing(place, &keys, &listed, device) {
        Standing::Holds(id, key) => (keys, id, key),
        Standing::Unopenable => return Ok(Synced::Refused(UNOPENABLE)),
        Standing::Waiting => return Ok(Synced::Waiting),
        Standing::First | Standing::Renew => {
            let drawn = random(host, seal::KEY + KEY_ID).await?;
            let (key, id) = drawn.split_at(seal::KEY);
            let key = <[u8; seal::KEY]>::try_from(key).map_err(|_| short())?;
            (Keys::default(), hex(id), key)
        }
    };
    let held = (id.as_str(), &key);
    let drawn = random(host, needed(&listed)).await?;
    let (nonce, seeds) = drawn.split_at(seal::NONCE);
    let next = wrapped(place, &keys, &listed, held, seeds).map_err(|_| unsealable())?;
    let landed = (next == keys) || write(host, snapshot, place, &next).await?;
    if !landed {
        return Ok(Synced::Moved);
    }
    let mut slots = BTreeMap::new();
    for public in &listed {
        if let Some(kept) = fetched(host, &slot(&key, public)).await? {
            slots.insert(*public, kept);
        }
    }
    let seen = (view::store::get::<Seen>(host, SEEN).await?).unwrap_or_default();
    let turn = turn(place, device, held, &slots, &seen, shared);
    if let Some(sent) = &turn.send {
        let body = sealed(place, held, device, sent, nonce).map_err(|_| unsealable())?;
        put(host, &slot(&key, &device.public), body).await?;
    }
    if turn.seen != seen {
        view::store::set(host, SEEN, Some(&turn.seen));
    }
    Ok(Synced::With(turn.others))
}

async fn listed(host: &Host, account: u64) -> Result<Vec<[u8; seal::KEY]>, Error> {
    let mut listed = Vec::new();
    let mut page = identity::PageRequest::first(PAGE);
    loop {
        let asked = identity::ask::Devices {
            account,
            page: page.clone(),
        };
        let answered = host.query(asked).await?;
        for device in answered.items {
            let person = matches!(device.kind, identity::DeviceKind::Person);
            let entry = device.entries.iter().find(|entry| entry.program == PROGRAM);
            if let Some(entry) = entry.filter(|_| person) {
                listed.push(entry.agreement_key);
            }
        }
        match answered.next {
            Some(next) => page = identity::PageRequest::resume(Some(next), PAGE),
            None => return Ok(listed),
        }
    }
}

pub(crate) async fn publish(
    host: Host,
    account: u64,
    signer: Vec<u8>,
    network: String,
) -> Result<(), Error> {
    let device = device(&host).await?;
    let label = (network.parse::<ducklink::ChainId>()).map_or(network, |chain| chain.label);
    let message = identity::device_entry_message(
        label.as_bytes(),
        account,
        &signer,
        &device.public,
        &NO_MLS,
    );
    let signing = Signing {
        purpose: identity::DEVICE_ENTRY_PURPOSE.into(),
        message,
    };
    let signature = host.ask::<KeySign>(signing).await?;
    let op = identity::Op::PublishDeviceEntry {
        kind: identity::DeviceKind::Person,
        program: PROGRAM.into(),
        agreement_key: device.public,
        mls_signature_key: NO_MLS,
        signature,
    };
    let public = device.public;
    let entered = async || {
        let devices = listed(&host, account).await?;
        Ok::<_, Error>(devices.contains(&public).then_some(()))
    };
    match host.landed::<identity::Identity, _>(op, entered).await? {
        Some(()) => Ok(()),
        None => Err(Error::new(
            "lapsed",
            "no block took this device's browser entry",
        )),
    }
}

fn short() -> Error {
    Error::new("host_fault", "host.random answered another length")
}

fn unsealable() -> Error {
    Error::new("unsealable", "this device's state did not seal")
}

fn relay_refused(status: u16) -> Error {
    Error::new("relay", format!("the sync relay answered {status}"))
}

async fn fetched(host: &Host, link: &str) -> Result<Option<Vec<u8>>, Error> {
    let content = (host.ask::<LinkRead>(LinkAsk {
        link: link.to_owned(),
        offset: 0,
        limit: u64::MAX,
    }))
    .await?;
    kept_whole(content)
}

fn kept_whole(content: LinkContent) -> Result<Option<Vec<u8>>, Error> {
    let whole = content.next.is_none();
    match (content.status, whole) {
        (200 | 206, true) => Ok(Some(content.body)),
        (200 | 206, false) | (404, _) => Ok(None),
        (status, _) => Err(relay_refused(status)),
    }
}

async fn put(host: &Host, link: &str, body: Vec<u8>) -> Result<(), Error> {
    let written = (host.ask::<LinkWrite>(LinkPut {
        link: link.to_owned(),
        body,
    }))
    .await?;
    match (200..300).contains(&written.status) {
        true => Ok(()),
        false => Err(relay_refused(written.status)),
    }
}

async fn random(host: &Host, n: usize) -> Result<Vec<u8>, Error> {
    let drawn = host.ask::<HostRandom>(n as u32).await?;
    match drawn.len() == n {
        true => Ok(drawn),
        false => Err(short()),
    }
}

async fn device(host: &Host) -> Result<Device, Error> {
    if let Some(secret) = view::store::secret_get::<[u8; seal::KEY]>(host, DEVICE_SECRET).await? {
        return Ok(Device::of(secret));
    }
    let drawn = random(host, seal::KEY).await?;
    let secret = <[u8; seal::KEY]>::try_from(drawn.as_slice()).map_err(|_| short())?;
    view::store::secret_set(host, DEVICE_SECRET, Some(&secret)).await?;
    Ok(Device::of(secret))
}

async fn submit(host: &Host, op: files::Op) -> Result<bool, Error> {
    match host.ask::<Submit<files::Files>>(op).await {
        Ok(Submitted::Applied { .. }) => Ok(true),
        Ok(Submitted::InDoubt { .. }) => Ok(false),
        Ok(Submitted::Refused { refusal, .. }) | Err(refusal) => {
            match refusal.code == files::code::STALE {
                true => Ok(false),
                false => Err(refusal),
            }
        }
    }
}

async fn commit(host: &Host, base: Option<BlobId>, change: Change) -> Result<bool, Error> {
    let op = files::Op::Commit {
        base,
        message: "Browser sync".into(),
        changes: vec![change],
    };
    submit(host, op).await
}

async fn write(
    host: &Host,
    base: Option<BlobId>,
    place: &Place,
    keys: &Keys,
) -> Result<bool, Error> {
    let bytes = borsh::to_vec(keys).map_err(|_| Error::new("unwritable", "the keys file"))?;
    let blobs: Vec<NewBlob> = (bytes.chunks(files::CHUNK_SIZE as usize))
        .map(|chunk| NewBlob {
            kind: files::CHUNK.into(),
            body: BlobBody::Bytes(chunk.to_vec()),
        })
        .collect();
    let chunks = (host.put(PutBlobs { blobs }).await?)
        .into_iter()
        .map(BlobId::Sha256)
        .collect();
    let put = Change::Put {
        path: place.keys(),
        exec: false,
        meta: BTreeMap::new(),
        content: Content::Chunks {
            size: bytes.len() as u64,
            chunks,
        },
    };
    commit(host, base, put).await
}

async fn read(host: &Host, path: &str) -> Result<(Option<BlobId>, Option<Vec<u8>>), Error> {
    let (snapshot, entry) = (host.query(files::ask::Stat {
        path: path.to_owned(),
        at: None,
    }))
    .await?;
    let Some(files::Node::File { size, .. }) = entry.map(|entry| entry.node) else {
        return Ok((snapshot, None));
    };
    let mut bytes = Vec::new();
    while (bytes.len() as u64) < size {
        let contents = (host.query(files::ask::Read {
            path: path.to_owned(),
            at: snapshot,
            offset: bytes.len() as u64,
            len: size - bytes.len() as u64,
        }))
        .await?;
        let ended = contents.eof | contents.bytes.is_empty();
        bytes.extend(contents.bytes);
        if ended {
            break;
        }
    }
    Ok((snapshot, Some(bytes)))
}

impl Browser {
    pub(crate) fn elsewhere_list(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let head = design::section_head("elsewhere", "On your other devices", ladder, theme);
        if self.sync_unlisted {
            let join = cx.listener(|view: &mut Browser, _: &ClickEvent, _, cx| view.join_sync(cx));
            let words = design::row_words(design::row_title(JOIN.to_owned(), ladder, theme))
                .child(design::row_caption(JOIN_WHY.to_owned(), ladder, theme));
            let row = design::row("sync-join", ladder, theme)
                .min_h(ladder.row_tall)
                .role(Role::Button)
                .aria_label(JOIN)
                .focusable()
                .cursor_pointer()
                .on_click(join)
                .child(words);
            return Some(div().child(head).child(row));
        }
        if let Some(said) = self.sync_said {
            let said = design::row("sync-said", ladder, theme).child(design::row_caption(
                said.to_owned(),
                ladder,
                theme,
            ));
            return Some(div().child(head).child(said));
        }
        let mut tabs: Vec<&Visit> = Vec::new();
        for visit in self.synced.iter().flat_map(|shared| &shared.tabs) {
            if !tabs.iter().any(|shown| shown.url == visit.url) {
                tabs.push(visit);
            }
        }
        if tabs.is_empty() {
            return None;
        }
        let rows: Vec<Stateful<Div>> = (tabs.into_iter().enumerate())
            .map(|(index, visit)| {
                let url = visit.url.clone();
                let go =
                    cx.listener(move |view: &mut Browser, _: &ClickEvent, _, cx| view.go(&url, cx));
                let title = match visit.title.is_empty() {
                    true => visit.url.clone(),
                    false => visit.title.clone(),
                };
                let words = design::row_words(design::row_title(title.clone(), ladder, theme))
                    .child(design::row_caption(visit.url.clone(), ladder, theme));
                design::row(
                    SharedString::from(format!("elsewhere-{index}")),
                    ladder,
                    theme,
                )
                .min_h(ladder.row_tall)
                .role(Role::Button)
                .aria_label(title)
                .focusable()
                .cursor_pointer()
                .on_click(go)
                .child(design::lead(
                    design::icon("globe", ladder.icon_row).text_color(theme.muted),
                ))
                .child(words)
            })
            .collect();
        Some(div().child(head).children(rows))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Slots = BTreeMap<[u8; seal::KEY], Vec<u8>>;

    const KEY: (&str, &[u8; seal::KEY]) = ("aa", &[9; 32]);

    fn place() -> Place {
        Place::of(18, "eddy")
    }

    fn visit(url: &str) -> Visit {
        Visit {
            url: url.into(),
            title: String::new(),
        }
    }

    fn shared(url: &str) -> Shared {
        Shared {
            tabs: vec![visit(url)],
            ..Shared::default()
        }
    }

    fn held(keys: &Keys, listed: &[[u8; seal::KEY]], device: &Device) -> (String, [u8; seal::KEY]) {
        match standing(&place(), keys, listed, device) {
            Standing::Holds(id, key) => (id, key),
            other => panic!("{other:?}"),
        }
    }

    fn let_in(keys: &Keys, listed: &[[u8; seal::KEY]], key: (&str, &[u8; seal::KEY])) -> Keys {
        let seeds = vec![5; needed(listed) - seal::NONCE];
        wrapped(&place(), keys, listed, key, &seeds).unwrap()
    }

    fn sent_by(device: &Device, count: u64, url: &str) -> Vec<u8> {
        let sent = Sent {
            count,
            shared: shared(url),
        };
        sealed(&place(), KEY, device, &sent, &[7; seal::NONCE]).unwrap()
    }

    fn taken(device: &Device, slots: &Slots, seen: &Seen, url: &str) -> Turn {
        turn(&place(), device, KEY, slots, seen, &shared(url))
    }

    #[test]
    fn a_second_device_waits_until_one_holding_the_key_lets_it_in_and_then_reads_its_tabs() {
        let laptop = Device::of([3; 32]);
        let phone = Device::of([4; 32]);
        let empty = Keys::default();
        let alone = [laptop.public];
        assert_eq!(standing(&place(), &empty, &alone, &laptop), Standing::First);
        let keys = let_in(&empty, &alone, KEY);
        assert_eq!(held(&keys, &alone, &laptop), ("aa".to_owned(), [9; 32]));
        let both = [laptop.public, phone.public];
        assert_eq!(standing(&place(), &keys, &both, &phone), Standing::Waiting);
        let keys = let_in(&keys, &both, KEY);
        assert_eq!(held(&keys, &both, &phone), ("aa".to_owned(), [9; 32]));
        let mut slots = Slots::new();
        let first = taken(&laptop, &slots, &Seen::new(), "https://rust-lang.org/");
        assert!(first.others.is_empty());
        let sent = first.send.unwrap();
        assert_eq!(sent.count, 1);
        let body = sealed(&place(), KEY, &laptop, &sent, &[7; seal::NONCE]).unwrap();
        slots.insert(laptop.public, body);
        let read = taken(&phone, &slots, &Seen::new(), "https://example.com/");
        assert_eq!(read.others, [shared("https://rust-lang.org/")]);
        assert_eq!(read.send.unwrap().shared, shared("https://example.com/"));
    }

    #[test]
    fn a_state_the_relay_already_keeps_is_not_sent_again() {
        let laptop = Device::of([3; 32]);
        let slots = Slots::from([(laptop.public, sent_by(&laptop, 4, "https://rust-lang.org/"))]);
        let again = taken(&laptop, &slots, &Seen::new(), "https://rust-lang.org/");
        assert_eq!(again.send, None);
        let changed = taken(&laptop, &slots, &again.seen, "https://example.com/");
        assert_eq!(changed.send.unwrap().count, 5);
    }

    #[test]
    fn a_device_that_lost_its_count_sends_above_the_one_the_relay_keeps_and_never_below_its_own() {
        let laptop = Device::of([3; 32]);
        let slots = Slots::from([(laptop.public, sent_by(&laptop, 4, "https://rust-lang.org/"))]);
        let forgotten = taken(&laptop, &slots, &Seen::new(), "https://example.com/");
        assert_eq!(forgotten.send.unwrap().count, 5);
        let ahead = Seen::from([(message_id("aa", &laptop.public), 9)]);
        let replayed = taken(&laptop, &slots, &ahead, "https://rust-lang.org/");
        assert_eq!(replayed.send.unwrap().count, 10);
    }

    #[test]
    fn an_older_state_is_refused_and_the_same_or_a_newer_one_is_taken() {
        let laptop = Device::of([3; 32]);
        let phone = Device::of([4; 32]);
        let at = |count: u64| Slots::from([(phone.public, sent_by(&phone, count, "https://a/"))]);
        let first = taken(&laptop, &at(5), &Seen::new(), "https://l/");
        assert_eq!(first.others, [shared("https://a/")]);
        assert_eq!(first.seen[&message_id("aa", &phone.public)], 5);
        let older = taken(&laptop, &at(4), &first.seen, "https://l/");
        assert!(older.others.is_empty());
        assert_eq!(older.seen[&message_id("aa", &phone.public)], 5);
        let same = taken(&laptop, &at(5), &first.seen, "https://l/");
        assert_eq!(same.others, [shared("https://a/")]);
        let newer = taken(&laptop, &at(6), &first.seen, "https://l/");
        assert_eq!(newer.others, [shared("https://a/")]);
        assert_eq!(newer.seen[&message_id("aa", &phone.public)], 6);
    }

    #[test]
    fn an_altered_state_or_one_moved_to_another_devices_slot_is_refused() {
        let laptop = Device::of([3; 32]);
        let phone = Device::of([4; 32]);
        let tablet = Device::of([6; 32]);
        let genuine = sent_by(&phone, 1, "https://a/");
        let mut altered = genuine.clone();
        let last = altered.len() - 1;
        altered[last] ^= 1;
        let slots = Slots::from([(phone.public, altered)]);
        assert!(
            taken(&laptop, &slots, &Seen::new(), "https://l/")
                .others
                .is_empty()
        );
        let moved = Slots::from([(tablet.public, genuine.clone())]);
        assert!(
            taken(&laptop, &moved, &Seen::new(), "https://l/")
                .others
                .is_empty()
        );
        let cut = Slots::from([(phone.public, genuine[..genuine.len() / 2].to_vec())]);
        assert!(
            taken(&laptop, &cut, &Seen::new(), "https://l/")
                .others
                .is_empty()
        );
    }

    #[test]
    fn a_state_another_account_or_another_sync_key_sealed_does_not_open() {
        let laptop = Device::of([3; 32]);
        let phone = Device::of([4; 32]);
        let slots = Slots::from([(phone.public, sent_by(&phone, 1, "https://a/"))]);
        let theirs = Place::of(15, "orthory");
        let read = turn(
            &theirs,
            &laptop,
            KEY,
            &slots,
            &Seen::new(),
            &shared("https://l/"),
        );
        assert!(read.others.is_empty());
        let other_key = ("aa", &[8; 32]);
        let read = turn(
            &place(),
            &laptop,
            other_key,
            &slots,
            &Seen::new(),
            &shared("l"),
        );
        assert!(read.others.is_empty());
        let other_id = ("bb", &[9; 32]);
        let read = turn(
            &place(),
            &laptop,
            other_id,
            &slots,
            &Seen::new(),
            &shared("l"),
        );
        assert!(read.others.is_empty());
        let listed = [phone.public];
        let keys = let_in(&Keys::default(), &listed, KEY);
        assert_eq!(standing(&theirs, &keys, &listed, &phone), Standing::Unopenable);
    }

    #[test]
    fn a_key_wrapped_to_a_device_no_longer_listed_is_renewed_for_the_listed_ones_alone() {
        let laptop = Device::of([3; 32]);
        let phone = Device::of([4; 32]);
        let both = [laptop.public, phone.public];
        let keys = let_in(&Keys::default(), &both, KEY);
        let left = [laptop.public];
        assert_eq!(standing(&place(), &keys, &left, &laptop), Standing::Renew);
        let renewed = let_in(&Keys::default(), &left, ("bb", &[8; 32]));
        assert_eq!(held(&renewed, &left, &laptop), ("bb".to_owned(), [8; 32]));
        assert_eq!(standing(&place(), &renewed, &both, &phone), Standing::Waiting);
    }

    #[test]
    fn a_holder_keeps_only_the_key_it_holds_and_wraps_it_to_each_listed_device_once() {
        let laptop = Device::of([3; 32]);
        let phone = Device::of([4; 32]);
        let both = [laptop.public, phone.public];
        let keys = let_in(&Keys::default(), &both, ("bb", &[9; 32]));
        let mut two = keys.clone();
        two.wraps.insert("cc".into(), BTreeMap::new());
        let next = let_in(&two, &both, ("bb", &[9; 32]));
        assert_eq!(next, keys);
        assert_eq!(next.wraps["bb"].len(), 2);
    }

    #[test]
    fn a_slot_is_named_by_the_sync_keys_mailbox_and_the_device_and_gives_the_key_away_to_no_one() {
        let laptop = Device::of([3; 32]);
        let phone = Device::of([4; 32]);
        let key = [9; 32];
        let mine = slot(&key, &laptop.public);
        let (mailbox, device) = mine
            .strip_prefix("https://browser.ducktape.industries/v1/")
            .and_then(|path| path.split_once('/'))
            .unwrap();
        assert_eq!(device, hex(&laptop.public));
        assert_eq!(mailbox.len(), 64);
        assert_ne!(mailbox, hex(&key));
        let its = slot(&key, &phone.public);
        assert!(its.starts_with(&format!("{RELAY}/{mailbox}/")));
        assert_ne!(its, mine);
        assert!(!slot(&[8; 32], &laptop.public).contains(mailbox));
    }

    #[test]
    fn a_slot_is_taken_whole_in_one_read_or_not_at_all() {
        let read = |status: u16, next: Option<u64>| {
            kept_whole(LinkContent {
                status,
                content_type: None,
                total: None,
                body: vec![1, 2, 3],
                next,
            })
        };
        assert_eq!(read(200, None).ok(), Some(Some(vec![1, 2, 3])));
        assert_eq!(read(206, None).ok(), Some(Some(vec![1, 2, 3])));
        assert_eq!(read(206, Some(3)).ok(), Some(None));
        assert_eq!(read(404, None).ok(), Some(None));
        assert!(read(500, None).is_err());
    }

    #[test]
    fn a_keys_file_another_account_made_or_guarded_is_not_trusted() {
        let only_me = ownership::Policy {
            id: 1,
            owner: ownership::Party::Account(18),
            name: "Only me".into(),
            write: ownership::Writers::Owner,
            retired: false,
            switched_to: None,
        };
        let folder = place().folder.clone();
        let keys = place().keys();
        let judge = |guarded: Option<&str>, owner: Option<u64>| {
            let owner = owner.map(files::Party::Account);
            judged(&place(), guarded, Some(&only_me), owner.as_ref())
        };
        assert_eq!(judge(Some(&folder), None), Ok(()));
        assert_eq!(judge(Some(&folder), Some(18)), Ok(()));
        assert_eq!(judge(Some(&folder), Some(99)), Err(NOT_YOURS));
        assert_eq!(judge(Some(&keys), Some(18)), Err(OPEN));
        assert_eq!(judge(Some("/home"), None), Err(OPEN));
        assert_eq!(judge(None, None), Err(OPEN));
    }

    #[test]
    fn only_a_folder_its_owner_alone_writes_is_trusted() {
        let policy = |owner: u64, write: ownership::Writers| ownership::Policy {
            id: 1,
            owner: ownership::Party::Account(owner),
            name: "Only me".into(),
            write,
            retired: false,
            switched_to: None,
        };
        assert!(alone(Some(&policy(18, ownership::Writers::Owner)), 18));
        assert!(!alone(Some(&policy(18, ownership::Writers::Anyone)), 18));
        assert!(!alone(Some(&policy(15, ownership::Writers::Owner)), 18));
        assert!(!alone(None, 18));
    }
}
