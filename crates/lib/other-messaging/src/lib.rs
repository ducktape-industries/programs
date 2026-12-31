//! A second program in the `messaging` role, for tests: it keeps a network's conversations as one
//! flat list and shares nothing with the conversations program but the trait. What programs that
//! post, hear and are talked about do beside it, they do beside any program that fills the role. It
//! keeps each op it took as well, for a test to read.
use abi::open::Open;
use abi::{AccountNumber, BlobId};
use borsh::{BorshDeserialize, BorshSerialize};
use files_trait::Snapshot;
use messaging_trait::{
    ACCESS_KIND, AccessChanged, Address, Block, Brought, FirstLine, Gist, Head, Hears, Message,
    Messaging, News, Op, POSTED_KIND, PageRequest, PageResponse, PageRows, Place, Places, Post,
    Posted, ReadTo, Resource, Said, Speaker, Which, Within, every_block, first_line, link,
    mentioned, parse_message, plain_text,
};
use program::{
    Error, ExecCtx, MockChain, Principal, Program, QueryCtx, already_exists, not_found,
    unauthorized, wrong_state,
};
use resource_trait::{Access, Described, Level, Posting, Resources, What};
use store::Item;
use subscriptions_trait::Announced;
use written_trait::Did;

const SAID: Item<Vec<Written>> = Item::new("said");
const TOOK: Item<Vec<Op>> = Item::new("took");
const LISTENING: Item<Vec<(Resource, AccountNumber)>> = Item::new("listening");
const HUSHED: Item<Vec<(Resource, AccountNumber)>> = Item::new("hushed");
const FILES: Item<Vec<(String, [u8; 32], BlobId)>> = Item::new("files");

#[derive(Clone, BorshSerialize, BorshDeserialize)]
struct Written {
    at: Address,
    seq: u64,
    message_id: String,
    author: Principal,
    blocks: Vec<Block>,
    time: u64,
    deleted: bool,
}

pub struct Board;

impl Program for Board {
    const NAME: &'static str = "board";
    const IMPLEMENTS: Option<program::implements::Implements> =
        Some(program::implements!(Board: messaging_trait, resource_trait));
    type Op = ();
    type Query = ();
    type Reply = Vec<Op>;

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Op>, Error> {
        Ok(TOOK.get(ctx)?.unwrap_or_default())
    }
}

/// Every op the board seated at `seat` took, the first first.
pub fn took(chain: &MockChain, seat: &str) -> Vec<Op> {
    chain
        .query(seat, &())
        .expect("the board keeps what it took")
}

/// Every post among them.
pub fn posts(chain: &MockChain, seat: &str) -> Vec<Post> {
    let posts = took(chain, seat).into_iter().filter_map(|op| match op {
        Op::Post(post) => Some(post),
        _ => None,
    });
    posts.collect()
}

fn note(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    let mut took = TOOK.get(ctx)?.unwrap_or_default();
    took.push(op);
    TOOK.put(ctx, &took);
    Ok(())
}

fn all(ctx: &QueryCtx) -> Result<Vec<Written>, Error> {
    Ok(SAID.get(ctx)?.unwrap_or_default())
}

/// What the resource's program says of it; a program that says nothing keeps nobody out.
fn access(ctx: &QueryCtx, resource: &Resource) -> Result<Access, Error> {
    match resource_trait::access_said(ctx, resource)? {
        Some(said) => said.ok_or_else(|| not_found(format!("{} is not there", resource.key()))),
        None => Ok(Access::OPEN),
    }
}

fn announce(ctx: &ExecCtx, at: &Address, seq: Option<u64>, kind: &str, event: Vec<u8>) {
    let tail = link::path(at, seq);
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    let announced = Announced {
        addresses: ducklink::path(&ctx.env().program, &tail)
            .into_iter()
            .collect(),
        kind: kind.to_owned(),
        by: None,
        text: String::new(),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event,
    };
    subscriptions_trait::announce(ctx, announced, None);
}

fn by_its_program(ctx: &ExecCtx, resource: &Resource) -> Result<(), Error> {
    match ctx.sent_by_program(&resource.program)? {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "only {} speaks for its {}",
            resource.program, resource.kind
        ))),
    }
}

/// Tells the resource's program of a write there, where it wants to be told.
fn tell(ctx: &ExecCtx, one: &Written, author: Principal, did: Did) -> Result<(), Error> {
    let resource = one.at.resource.clone();
    if written_trait::hears(ctx, &resource)? {
        let written = written_trait::Written {
            resource,
            seq: one.seq,
            message_id: one.message_id.clone(),
            author,
            did: did.into(),
        };
        written_trait::tell(ctx, written);
    }
    Ok(())
}

fn say(
    ctx: &ExecCtx,
    at: Address,
    message_id: String,
    said: Said,
    author: Principal,
) -> Result<(), Error> {
    if access(ctx, &at.resource)?.posting == Posting::Closed {
        return Err(wrong_state("nobody posts there any more"));
    }
    let mut said_before = all(ctx)?;
    if said_before.iter().any(|said| said.message_id == message_id) {
        return Err(already_exists(format!("{message_id} was said already")));
    }
    let (blocks, notice) = match said {
        Said::Blocks(blocks) => (blocks, false),
        Said::Notice { notice, text, .. } => {
            let text = text.map(|text| parse_message(&text)).unwrap_or_default();
            let blocks = std::iter::once(Block::Notice(notice)).chain(text);
            (blocks.collect(), true)
        }
    };
    let here = said_before
        .iter()
        .filter(|said| said.at.resource == at.resource)
        .count();
    let written = Written {
        at,
        seq: here as u64 + 1,
        message_id,
        author,
        blocks,
        time: ctx.env().time,
        deleted: false,
    };
    let thread = written.at.thread();
    let mentions: Vec<AccountNumber> = mentioned(&written.blocks).collect();
    let posted = Posted {
        resource: written.at.resource.clone(),
        seq: written.seq,
        message_id: written.message_id.clone(),
        author: written.author.clone(),
        thread,
        mentions: mentions.clone(),
        notice,
    };
    let is_the_root =
        |one: &&Written| (&one.at.resource, Some(one.seq)) == (&written.at.resource, thread);
    let root = said_before.iter().find(is_the_root);
    let did = Did::Posted {
        thread: root.map(|root| root.message_id.clone()),
        blocks: Open::of(&written.blocks),
        notice,
        mentions,
    };
    let at = Address::of(written.at.resource.clone());
    keep_files(ctx, &written.blocks)?;
    said_before.push(written.clone());
    SAID.put(ctx, &said_before);
    announce(ctx, &at, thread, POSTED_KIND, abi::encode(&posted));
    let author = written.author.clone();
    tell(ctx, &written, author, did)
}

fn standing(ctx: &QueryCtx, resource: &Resource, message_id: &str) -> Result<Written, Error> {
    let mut said = all(ctx)?
        .into_iter()
        .filter(|one| one.at.resource == *resource);
    said.find(|one| one.message_id == message_id)
        .ok_or_else(|| not_found(format!("no message is named {message_id}")))
}

/// Puts these blocks in the place of a message's own, for its author; none take it back.
fn rewrite(
    ctx: &ExecCtx,
    mut one: Written,
    author: Principal,
    blocks: Option<Vec<Block>>,
) -> Result<(), Error> {
    if one.author != author {
        return Err(unauthorized("only its author writes a message again"));
    }
    one.deleted = blocks.is_none();
    one.blocks = blocks.clone().unwrap_or_default();
    let mut said = all(ctx)?;
    let stands = said
        .iter_mut()
        .find(|said| said.message_id == one.message_id);
    if let Some(stands) = stands {
        *stands = one.clone();
    }
    SAID.put(ctx, &said);
    let did = match blocks {
        Some(blocks) => Did::Edited {
            blocks: Open::of(&blocks),
        },
        None => Did::Deleted,
    };
    tell(ctx, &one, author, did)
}

impl Written {
    fn message(self, replies: u64, place: Option<Place>) -> Message {
        Message {
            message_id: self.message_id,
            at: self.at,
            seq: self.seq,
            author: self.author,
            time: self.time,
            blocks: self.blocks,
            deleted: self.deleted,
            edited: false,
            replies,
            client: None,
            place,
        }
    }
}

fn read(ctx: &QueryCtx, reader: Option<AccountNumber>, one: Written) -> Result<Message, Error> {
    let resource = &one.at.resource;
    let under = Address::in_thread(resource.clone(), Some(one.seq));
    let replies = all(ctx)?.iter().filter(|said| said.at == under).count() as u64;
    if ctx.sent_by_program(&resource.program)? {
        return Ok(one.message(replies, None));
    }
    let access = access(ctx, resource)?;
    let may = reader.is_none_or(|reader| access.readers.admit(reader));
    if !may {
        return Err(unauthorized("this is not yours to read"));
    }
    let what = What::Object {
        kind: resource.kind.clone(),
        id: resource.id.clone(),
        part: Vec::new(),
    };
    let described = resource_trait::describe(ctx, &resource.program.as_str().into(), what)?;
    let place = Place {
        label: described.flatten().and_then(|described| described.label),
        threads: access.threads,
        closed: access.posting == Posting::Closed,
        sealed: false,
    };
    Ok(one.message(replies, Some(place)))
}

impl Messaging for Board {
    fn post(ctx: &ExecCtx, post: Post) -> Result<(), Error> {
        note(ctx, Op::Post(post.clone()))?;
        let Post {
            at,
            message_id,
            said,
            author,
        } = post;
        let author = match author {
            Some(author) => by_its_program(ctx, &at.resource).map(|()| author)?,
            None => ctx.sender()?,
        };
        say(ctx, at, message_id, said, author)
    }

    fn delete(ctx: &ExecCtx, message_id: String) -> Result<(), Error> {
        let mut said = all(ctx)?;
        let mut gone = None;
        if let Some(one) = said.iter_mut().find(|one| one.message_id == message_id) {
            one.deleted = true;
            one.blocks.clear();
            gone = Some(one.clone());
        }
        SAID.put(ctx, &said);
        note(ctx, Op::Delete { message_id })?;
        match gone {
            Some(gone) => tell(ctx, &gone, ctx.sender()?, Did::Deleted),
            None => Ok(()),
        }
    }

    fn bring(
        ctx: &ExecCtx,
        resource: Resource,
        author: Principal,
        brought: Brought,
    ) -> Result<(), Error> {
        by_its_program(ctx, &resource)?;
        let took = Op::Bring {
            resource: resource.clone(),
            author: author.clone(),
            brought: brought.clone(),
        };
        note(ctx, took)?;
        match brought {
            Brought::Post {
                thread,
                message_id,
                said,
            } => {
                let root = thread
                    .map(|root| standing(ctx, &resource, &root))
                    .transpose()?;
                let at = Address::in_thread(resource, root.map(|root| root.seq));
                say(ctx, at, message_id, said, author)
            }
            Brought::Edit { message_id, blocks } => {
                let one = standing(ctx, &resource, &message_id)?;
                rewrite(ctx, one, author, Some(blocks))
            }
            Brought::Delete { message_id } => {
                let one = standing(ctx, &resource, &message_id)?;
                rewrite(ctx, one, author, None)
            }
            Brought::React {
                message_id,
                emoji,
                on,
            } => {
                let one = standing(ctx, &resource, &message_id)?;
                tell(ctx, &one, author, Did::Reacted { emoji, on })
            }
        }
    }

    fn changed(ctx: &ExecCtx, resource: Resource, news: News) -> Result<(), Error> {
        by_its_program(ctx, &resource)?;
        if news == News::Access {
            let resource = resource.clone();
            let at = Address::of(resource.clone());
            let changed = AccessChanged {
                resource,
                account: None,
            };
            announce(ctx, &at, None, ACCESS_KIND, abi::encode(&changed));
        }
        note(ctx, Op::Changed { resource, news })
    }

    fn keeps_links(ctx: &ExecCtx, keeps: bool) -> Result<(), Error> {
        note(ctx, Op::KeepsLinks { keeps })
    }

    fn hear(
        ctx: &ExecCtx,
        accounts: Vec<AccountNumber>,
        resource: Resource,
        level: Level,
    ) -> Result<(), Error> {
        for account in &accounts {
            hears_from_now(ctx, (resource.clone(), *account), level)?;
        }
        note(
            ctx,
            Op::Hear {
                accounts,
                resource,
                level,
            },
        )
    }

    fn listen(ctx: &ExecCtx, resource: Resource, listening: bool) -> Result<(), Error> {
        let level = match listening {
            true => Level::All,
            false => Level::Mentions,
        };
        hears_from_now(ctx, (resource.clone(), ctx.sender_account()?), level)?;
        note(
            ctx,
            Op::Listen {
                resource,
                listening,
            },
        )
    }

    fn message(
        ctx: &QueryCtx,
        message_id: String,
        reader: Option<AccountNumber>,
    ) -> Result<Option<Message>, Error> {
        let mut said = all(ctx)?.into_iter();
        let found = said.find(|one| one.message_id == message_id);
        found.map(|one| read(ctx, reader, one)).transpose()
    }

    fn messages(
        ctx: &QueryCtx,
        at: Address,
        around: Option<u64>,
        reader: Option<AccountNumber>,
        page: PageRequest,
    ) -> Result<PageResponse<Message>, Error> {
        let mut said = all(ctx)?;
        match around {
            Some(seq) => said.retain(|one| one.at.resource == at.resource && one.seq >= seq),
            None => {
                said.retain(|one| one.at == at);
                said.reverse();
            }
        }
        paged(ctx, &page, &said)?.try_map(|one| read(ctx, reader, one))
    }

    fn hearers(
        ctx: &QueryCtx,
        resource: Resource,
        which: Which,
    ) -> Result<Vec<(AccountNumber, Hears)>, Error> {
        let hearing = access(ctx, &resource)?.hearing;
        let whole = hearing.filter(|hearing| hearing.level == Level::All);
        let whole = whole.and_then(|hearing| hearing.owner);
        let listeners = LISTENING.get(ctx)?.unwrap_or_default();
        let here = listeners.into_iter().filter(|(at, _)| *at == resource);
        let listeners: Vec<AccountNumber> = here.map(|(_, account)| account).collect();
        let hushed = HUSHED.get(ctx)?.unwrap_or_default();
        let hears = |account: AccountNumber| {
            let has_hushed = hushed.contains(&(resource.clone(), account));
            match (listeners.contains(&account), whole) {
                (true, _) => Hears::Listens,
                (false, _) if has_hushed => Hears::Off,
                (false, Some(owner)) if owner == account => Hears::Whole,
                (false, _) => Hears::Unchosen,
            }
        };
        let asked = match which {
            Which::These(accounts) => accounts,
            Which::Listening => listeners.iter().copied().chain(whole).collect(),
            Which::Reached { message_id } => {
                let said = all(ctx)?;
                let one = said.iter().find(|one| one.message_id == message_id);
                one.map(|one| mentioned(&one.blocks).collect())
                    .unwrap_or_default()
            }
        };
        Ok(asked.into_iter().map(|one| (one, hears(one))).collect())
    }

    fn heads(
        ctx: &QueryCtx,
        of: Places,
        page: PageRequest,
    ) -> Result<PageResponse<Open<Head>>, Error> {
        let said = all(ctx)?;
        let heads: Vec<Head> = match of {
            Places::These(places) => places.into_iter().map(|at| head(&said, at)).collect(),
            Places::PartsOf(resource) => {
                let here = said.iter().filter(|one| one.at.resource == resource);
                let mut parts: Vec<Address> = here
                    .map(|one| Address::at(resource.clone(), one.at.timeline().to_vec()))
                    .filter(|part| !part.anchor.is_empty())
                    .collect();
                parts.sort_by_key(Address::root_key);
                parts.dedup();
                parts.into_iter().map(|at| head(&said, at)).collect()
            }
            Places::HeardBy(account) => {
                let listeners = LISTENING.get(ctx)?.unwrap_or_default().into_iter();
                let heard = listeners.filter(|(_, listener)| *listener == account);
                heard.map(|(at, _)| Head::at(Address::of(at))).collect()
            }
            Places::Unread(places) => {
                let holds_more = |(at, read): &(Address, ReadTo)| {
                    head(&said, at.clone()).newest > Some(read.since)
                };
                let unread = places.into_iter().filter(holds_more);
                unread.map(|(at, _)| Head::at(at)).collect()
            }
            Places::Spoken(places) => {
                let heads = places.into_iter().map(|one| head(&said, Address::of(one)));
                heads.filter(|head| head.newest.is_some()).collect()
            }
        };
        Ok(paged(ctx, &page, &heads)?.map(Into::into))
    }

    fn speakers(
        ctx: &QueryCtx,
        at: Address,
        page: PageRequest,
    ) -> Result<PageRows<Open<Speaker>>, Error> {
        let mut spoke: Vec<Speaker> = Vec::new();
        for one in all(ctx)? {
            let counts = match at.thread() {
                Some(_) => one.at == at && !is_notice(&one),
                None => {
                    let is_there = one.at.timeline() == at.timeline();
                    one.at.resource == at.resource && is_there && !one.deleted
                }
            };
            let is_new = spoke.iter().all(|speaker| speaker.who != one.author);
            let is_another = counts && is_new;
            if is_another {
                let (who, first) = (one.author, one.seq);
                spoke.push(Speaker { who, first });
            }
        }
        let rows = paged(ctx, &page, &spoke)?.map(Into::into);
        Ok(PageRows {
            items: rows.items,
            next: rows.next,
        })
    }

    fn find(
        ctx: &QueryCtx,
        text: String,
        within: Within,
        page: PageRequest,
    ) -> Result<PageResponse<Message>, Error> {
        let is_within = |resource: &Resource| match &within {
            Within::Everywhere => true,
            Within::Kind { program, kind } => {
                (&resource.program, &resource.kind) == (program, kind)
            }
        };
        let mut said = all(ctx)?;
        said.retain(|one| {
            let words = plain_text(&one.blocks).to_lowercase();
            let mut asked = text.split_whitespace();
            is_within(&one.at.resource) && asked.all(|word| words.contains(&word.to_lowercase()))
        });
        said.reverse();
        paged(ctx, &page, &said)?.try_map(|one| read(ctx, None, one))
    }

    fn gist(ctx: &QueryCtx, at: Address, count: u64, writers: u64) -> Result<Gist, Error> {
        let mut said = all(ctx)?;
        said.retain(|one| (one.at == at) & !one.deleted & !is_notice(one));
        let mut gist = Gist::default();
        for one in said.into_iter().rev().take(count as usize) {
            gist.count += 1;
            let has_room = (gist.writers.len() as u64) < writers;
            if has_room & !gist.writers.contains(&one.author) {
                gist.writers.push(one.author.clone());
            }
            gist.newest.get_or_insert_with(|| FirstLine {
                seq: one.seq,
                author: one.author,
                words: first_line(&one.blocks),
            });
        }
        Ok(gist)
    }

    fn attached(ctx: &QueryCtx, path: String, snapshot: [u8; 32]) -> Result<Option<BlobId>, Error> {
        let said = all(ctx)?;
        let mut blocks = said.iter().flat_map(|one| every_block(&one.blocks));
        let names_it = |block: &Block| match block {
            Block::Attachment(file) => (&file.path, file.snapshot) == (&path, snapshot),
            _ => false,
        };
        if !blocks.any(names_it) {
            return Ok(None);
        }
        let mut kept = FILES.get(ctx)?.unwrap_or_default().into_iter();
        let file = kept.find(|(at, taken, _)| (at, *taken) == (&path, snapshot));
        Ok(file.map(|(_, _, file)| file))
    }
}

fn hears_from_now(
    ctx: &ExecCtx,
    heard: (Resource, AccountNumber),
    level: Level,
) -> Result<(), Error> {
    for (kept, chose) in [(LISTENING, Level::All), (HUSHED, Level::Off)] {
        let mut choices = kept.get(ctx)?.unwrap_or_default();
        choices.retain(|one| *one != heard);
        if level == chose {
            choices.push(heard.clone());
        }
        kept.put(ctx, &choices);
    }
    Ok(())
}

/// Notes which file each attachment is while the program that keeps files still has its snapshot.
fn keep_files(ctx: &ExecCtx, blocks: &[Block]) -> Result<(), Error> {
    let mut kept = FILES.get(ctx)?.unwrap_or_default();
    for block in every_block(blocks) {
        if let Block::Attachment(named) = block {
            let at = Snapshot::named(BlobId::Sha256(named.snapshot));
            if let Ok(Some(found)) = files_trait::file_at(ctx, &named.path, Some(at)) {
                kept.push((named.path.clone(), named.snapshot, found.file));
            }
        }
    }
    FILES.put(ctx, &kept);
    Ok(())
}

fn head(said: &[Written], at: Address) -> Head {
    let is_whole = at.anchor.is_empty();
    let stands = |one: &&Written| {
        let is_there = one.at.timeline() == at.timeline();
        one.at.resource == at.resource && (is_whole || is_there)
    };
    let here: Vec<&Written> = said.iter().filter(stands).collect();
    let shown = here.iter().filter(|one| one.at.thread().is_none()).count();
    Head {
        newest: here.last().map(|one| one.seq),
        said_at: here.last().filter(|_| is_whole).map(|one| one.time),
        shown: (!is_whole).then_some(shown as u64),
        sealed: Some(false),
        at,
    }
}

fn is_notice(one: &Written) -> bool {
    matches!(one.blocks.first(), Some(Block::Notice(_)))
}

fn paged<T: Clone>(
    ctx: &QueryCtx,
    page: &PageRequest,
    items: &[T],
) -> Result<PageResponse<T>, Error> {
    page.listing(ctx, Vec::new())?.slice(items)
}

impl Resources for Board {
    fn access(_: &QueryCtx, _: &str, _: &str) -> Result<Option<Access>, Error> {
        Ok(None)
    }

    fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
        let What::Link { tail } = what else {
            return Ok(None);
        };
        let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
        let Some((at, seq)) = link::of(&tail) else {
            return Ok(None);
        };
        let named = seq.and_then(|seq| {
            let said = all(ctx).ok()?;
            let one = said.into_iter();
            let mut here = one.filter(|one| one.at.resource == at.resource);
            here.find(|one| one.seq == seq)
        });
        let at = match named {
            Some(one) => {
                let thread = one.at.thread().unwrap_or(one.seq);
                Address::in_thread(at.resource, Some(thread))
            }
            None => at,
        };
        Ok(Some(Described {
            at,
            seq,
            label: None,
        }))
    }
}
