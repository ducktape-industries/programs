//! Sync between this account's devices, end to end: each device's tabs, pages visited and
//! bookmarks sealed under one sync key in a file of the account's `.browser` folder, that key
//! wrapped to each device's own key, and the folder trusted only while its owner alone writes it.
use std::collections::BTreeMap;

use borsh::{BorshDeserialize, BorshSerialize};
use files::{BlobId, Change, Content};
use view::design::{self, Ladder};
use view::methods::{BlobBody, HostRandom, NewBlob, PutBlobs, Submit, Submitted};
use view::prelude::*;
use view::{Div, Stateful};

use crate::marks::Bookmark;
use crate::{Browser, Visit};

pub(crate) const DEVICE_SECRET: &str = "sync/device";

const EPOCH: u64 = 0;

const KEY_ID: usize = 8;

pub(crate) const WAITING: &str =
    "Open the browser on one of your other devices, and it lets this one in.";
const NO_NAME: &str = "Sync needs your account's name for its home folder.";
const NOT_YOURS: &str =
    "Another account made the .browser folder in your home or its sync file, so sync stays off.";
const OPEN: &str = "Others may write the .browser folder in your home, so sync stays off.";
const UNOPENABLE: &str = "This device can't open the sync key.";
const MALFORMED: &str = "The sync file doesn't read, so sync stays off.";

/// What one device shares: its tabs, the pages visited on it, newest first, and the bookmarks.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Shared {
    pub(crate) tabs: Vec<Visit>,
    pub(crate) recent: Vec<Visit>,
    pub(crate) bookmarks: Vec<Bookmark>,
    pub(crate) stamp: u64,
}

/// A device's state as the sync file keeps it: the sync key that sealed it, its nonce and its
/// ciphertext.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
struct Sealed {
    key: String,
    nonce: [u8; seal::NONCE],
    body: Vec<u8>,
}

/// The sync file: each device's key, each sync key's wraps by device, each device's state.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Book {
    devices: Vec<[u8; seal::KEY]>,
    wraps: BTreeMap<String, BTreeMap<[u8; seal::KEY], Vec<u8>>>,
    states: BTreeMap<[u8; seal::KEY], Sealed>,
}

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

    fn book(&self) -> String {
        format!("{}/sync", self.folder)
    }

    fn channel(&self) -> String {
        format!("browser/{}", self.account)
    }
}

/// Where this device stands with the sync key: the first to make one, waiting to be let in, unable
/// to open its wrap, or holding the key by its id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Standing {
    First,
    Waiting,
    Unopenable,
    Holds(String, [u8; seal::KEY]),
}

pub(crate) fn standing(place: &Place, book: &Book, device: &Device) -> Standing {
    let Some((id, wraps)) = book.wraps.iter().next() else {
        return Standing::First;
    };
    let Some(wrapped) = wraps.get(&device.public) else {
        return Standing::Waiting;
    };
    let channel = place.channel();
    let at = seal::WrapContext {
        channel_id: &channel,
        epoch: EPOCH,
    };
    match seal::unwrap(&device.secret, wrapped, &at) {
        Ok(key) => Standing::Holds(id.clone(), key),
        Err(_) => Standing::Unopenable,
    }
}

pub(crate) fn joined(book: &Book, device: &Device) -> Book {
    let mut joined = book.clone();
    if !joined.devices.contains(&device.public) {
        joined.devices.push(device.public);
    }
    joined
}

pub(crate) fn needed(book: &Book) -> usize {
    seal::NONCE + seal::KEY * (book.devices.len() + 1)
}

fn message_id(id: &str, device: &[u8; seal::KEY]) -> String {
    let device: String = device.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{id}/{device}")
}

fn open(
    place: &Place,
    id: &str,
    key: &[u8; seal::KEY],
    device: &[u8; seal::KEY],
    sealed: &Sealed,
) -> Option<Shared> {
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

pub(crate) fn updated(
    place: &Place,
    book: &Book,
    device: &Device,
    held: (&str, &[u8; seal::KEY]),
    shared: &Shared,
    random: &[u8],
) -> Result<Book, seal::Refused> {
    let (id, key) = held;
    let mut next = joined(book, device);
    let channel = place.channel();
    let at = seal::WrapContext {
        channel_id: &channel,
        epoch: EPOCH,
    };
    let (nonce, seeds) = random.split_at(seal::NONCE.min(random.len()));
    let mut seeds = seeds.chunks_exact(seal::KEY);
    let wraps = next.wraps.entry(id.to_owned()).or_default();
    for public in &next.devices {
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
    let kept = (book.states.get(&device.public))
        .and_then(|sealed| open(place, id, key, &device.public, sealed));
    if kept.as_ref() == Some(shared) {
        return Ok(next);
    }
    let nonce = <[u8; seal::NONCE]>::try_from(nonce).map_err(|_| seal::Refused::TooLong)?;
    let message = message_id(id, &device.public);
    let at = seal::BodyContext {
        channel_id: &channel,
        message_id: &message,
        epoch: EPOCH,
        author: place.account,
    };
    let plain = borsh::to_vec(shared).map_err(|_| seal::Refused::TooLong)?;
    let body = seal::seal_body(key, &nonce, &at, &plain)?;
    let sealed = Sealed {
        key: id.to_owned(),
        nonce,
        body,
    };
    next.states.insert(device.public, sealed);
    Ok(next)
}

pub(crate) fn others(
    place: &Place,
    book: &Book,
    device: &Device,
    held: (&str, &[u8; seal::KEY]),
) -> Vec<Shared> {
    let (id, key) = held;
    (book.states.iter())
        .filter(|(public, _)| **public != device.public)
        .filter_map(|(public, sealed)| open(place, id, key, public, sealed))
        .collect()
}

pub(crate) fn alone(policy: Option<&ownership::Policy>, account: u64) -> bool {
    policy.is_some_and(|policy| {
        let owned = policy.owner == ownership::Party::Account(account);
        let only_owner = policy.write == ownership::Writers::Owner;
        owned & only_owner
    })
}

/// How one sync ended: shared with the other devices whose states it opened, waiting to be let
/// in, to be run again over what moved, or refused for the reason it says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Synced {
    With(Vec<Shared>),
    Waiting,
    Moved,
    Refused(&'static str),
}

/// A folder and sync file found to be this account's alone, and this device's key pair.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Ready {
    place: Place,
    device: Device,
}

pub(crate) fn judged(
    place: &Place,
    guarded: Option<&str>,
    policy: Option<&ownership::Policy>,
    book_owner: Option<&files::Party>,
) -> Result<(), &'static str> {
    let guarded_here = guarded == Some(place.folder.as_str());
    if !guarded_here {
        return Err(OPEN);
    }
    if !alone(policy, place.account) {
        return Err(OPEN);
    }
    let mine = files::Party::Account(place.account);
    match book_owner.is_none_or(|owner| *owner == mine) {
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
    let book = place.book();
    let guarded = (host.query(files::ask::Guarded { path: book.clone() })).await?;
    let on_the_book = guarded.as_deref() == Some(book.as_str());
    let above_the_folder = guarded.as_deref() != Some(place.folder.as_str());
    let guarding = above_the_folder & !on_the_book;
    let guarded = match guarding {
        false => guarded,
        true => {
            let guard = files::Op::Guard {
                path: place.folder.clone(),
            };
            if !submit(host, guard).await? {
                return Ok(Err(Synced::Moved));
            }
            (host.query(files::ask::Guarded { path: book.clone() })).await?
        }
    };
    let policy = (host.query(ownership::ask::Effective {
        program: files::PROGRAM.into(),
        key: files::guard_key(&place.folder),
    }))
    .await?;
    let book_owner = (host.query(files::ask::Owner { path: book })).await?;
    let judgement = judged(
        &place,
        guarded.as_deref(),
        policy.as_ref(),
        book_owner.as_ref(),
    );
    Ok(match judgement {
        Ok(()) => Ok(Ready { place, device }),
        Err(why) => Err(Synced::Refused(why)),
    })
}

async fn exchange(host: &Host, ready: &Ready, shared: &Shared) -> Result<Synced, Error> {
    let Ready { place, device } = ready;
    let (snapshot, kept) = read(host, &place.book()).await?;
    let book = match kept {
        None => Book::default(),
        Some(bytes) => match borsh::from_slice(&bytes) {
            Ok(book) => book,
            Err(_) => return Ok(Synced::Refused(MALFORMED)),
        },
    };
    let (id, key) = match standing(place, &book, device) {
        Standing::Holds(id, key) => (id, key),
        Standing::Unopenable => return Ok(Synced::Refused(UNOPENABLE)),
        Standing::Waiting => {
            let next = joined(&book, device);
            let landed = (next == book) || write(host, snapshot, place, &next).await?;
            return Ok(match landed {
                true => Synced::Waiting,
                false => Synced::Moved,
            });
        }
        Standing::First => {
            let drawn = random(host, seal::KEY + KEY_ID).await?;
            let (key, id) = drawn.split_at(seal::KEY);
            let id: String = id.iter().map(|byte| format!("{byte:02x}")).collect();
            let key = <[u8; seal::KEY]>::try_from(key).map_err(|_| short())?;
            (id, key)
        }
    };
    let drawn = random(host, needed(&book)).await?;
    let next = updated(place, &book, device, (&id, &key), shared, &drawn)
        .map_err(|_| Error::new("unsealable", "this device's state did not seal"))?;
    let landed = (next == book) || write(host, snapshot, place, &next).await?;
    Ok(match landed {
        true => Synced::With(others(place, &next, device, (&id, &key))),
        false => Synced::Moved,
    })
}

fn short() -> Error {
    Error::new("host_fault", "host.random answered another length")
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
    book: &Book,
) -> Result<bool, Error> {
    let bytes = borsh::to_vec(book).map_err(|_| Error::new("unwritable", "the sync file"))?;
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
        path: place.book(),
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

    fn held(book: &Book, device: &Device) -> (String, [u8; seal::KEY]) {
        match standing(&place(), book, device) {
            Standing::Holds(id, key) => (id, key),
            other => panic!("{other:?}"),
        }
    }

    fn synced(book: &Book, device: &Device, key: (&str, &[u8; seal::KEY]), url: &str) -> Book {
        let random = vec![5; needed(book)];
        updated(&place(), book, device, key, &shared(url), &random).unwrap()
    }

    #[test]
    fn a_second_device_waits_until_one_holding_the_key_lets_it_in_and_then_reads_its_tabs() {
        let laptop = Device::of([3; 32]);
        let phone = Device::of([4; 32]);
        let empty = Book::default();
        assert_eq!(standing(&place(), &empty, &laptop), Standing::First);
        let book = synced(&empty, &laptop, ("aa", &[9; 32]), "https://rust-lang.org/");
        assert_eq!(held(&book, &laptop), ("aa".to_owned(), [9; 32]));
        assert_eq!(standing(&place(), &book, &phone), Standing::Waiting);
        let book = joined(&book, &phone);
        let book = synced(&book, &laptop, ("aa", &[9; 32]), "https://rust-lang.org/");
        let (id, key) = held(&book, &phone);
        assert_eq!(
            others(&place(), &book, &phone, (&id, &key)),
            [shared("https://rust-lang.org/")]
        );
        let book = synced(&book, &phone, (&id, &key), "https://example.com/");
        assert_eq!(
            others(&place(), &book, &laptop, (&id, &key)),
            [shared("https://example.com/")]
        );
    }

    #[test]
    fn a_state_already_kept_is_not_written_again() {
        let laptop = Device::of([3; 32]);
        let book = synced(
            &Book::default(),
            &laptop,
            ("aa", &[9; 32]),
            "https://rust-lang.org/",
        );
        let again = synced(&book, &laptop, ("aa", &[9; 32]), "https://rust-lang.org/");
        assert_eq!(again, book);
    }

    #[test]
    fn the_least_key_id_is_the_one_every_device_takes() {
        let laptop = Device::of([3; 32]);
        let phone = Device::of([4; 32]);
        let book = synced(
            &Book::default(),
            &laptop,
            ("bb", &[9; 32]),
            "https://a.example/",
        );
        let book = synced(&book, &phone, ("aa", &[8; 32]), "https://b.example/");
        assert_eq!(held(&book, &phone), ("aa".to_owned(), [8; 32]));
        assert_eq!(held(&book, &laptop), ("aa".to_owned(), [8; 32]));
        let key = [8; 32];
        assert!(others(&place(), &book, &phone, ("aa", &key)).is_empty());
    }

    #[test]
    fn a_state_another_account_sealed_does_not_open() {
        let laptop = Device::of([3; 32]);
        let phone = Device::of([4; 32]);
        let book = joined(&Book::default(), &phone);
        let book = synced(&book, &laptop, ("aa", &[9; 32]), "https://rust-lang.org/");
        let theirs = Place::of(15, "orthory");
        assert_eq!(standing(&theirs, &book, &phone), Standing::Unopenable);
        assert!(others(&theirs, &book, &phone, ("aa", &[9; 32])).is_empty());
    }

    #[test]
    fn a_sync_file_another_account_made_or_guarded_is_not_trusted() {
        let only_me = ownership::Policy {
            id: 1,
            owner: ownership::Party::Account(18),
            name: "Only me".into(),
            write: ownership::Writers::Owner,
            retired: false,
            switched_to: None,
        };
        let folder = place().folder.clone();
        let book = place().book();
        let judge = |guarded: Option<&str>, owner: Option<u64>| {
            let owner = owner.map(files::Party::Account);
            judged(&place(), guarded, Some(&only_me), owner.as_ref())
        };
        assert_eq!(judge(Some(&folder), None), Ok(()));
        assert_eq!(judge(Some(&folder), Some(18)), Ok(()));
        assert_eq!(judge(Some(&folder), Some(99)), Err(NOT_YOURS));
        assert_eq!(judge(Some(&book), Some(18)), Err(OPEN));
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
