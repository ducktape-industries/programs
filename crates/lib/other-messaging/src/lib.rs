//! A second program in the `messaging` role, for tests: it keeps a network's conversations as one
//! flat list and shares nothing with the conversations program but the trait. What programs that
//! post, hear and are talked about do beside it, they do beside any program that fills the role. It
//! keeps each op it took as well, for a test to read.
use abi::{AccountNumber, BlobId};
use borsh::{BorshDeserialize, BorshSerialize};
use messaging_trait::{
    ACCESS_KIND, AccessChanged, Address, Block, Head, Hears, Message, Messaging, News, Op,
    POSTED_KIND, PageRequest, PageResponse, PageRows, Place, Places, Post, Posted, ReadTo,
    Reported, Resource, Said, Sealed, Speaker, Which, link, mentioned, parse_message,
};
use program::{
    Error, ExecCtx, MockChain, Principal, Program, QueryCtx, already_exists, invalid, not_found,
    unauthorized, wrong_state,
};
use resource_trait::{Access, Described, Level, Posting, Resources, What};
use store::Item;
use subscriptions_trait::Announced;

const SAID: Item<Vec<Written>> = Item::new("said");
const TOOK: Item<Vec<Op>> = Item::new("took");
const LISTENING: Item<Vec<(Resource, AccountNumber)>> = Item::new("listening");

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
        let posted = Posted {
            resource: written.at.resource.clone(),
            seq: written.seq,
            message_id: written.message_id.clone(),
            author: written.author.clone(),
            thread: written.at.thread(),
            mentions: mentioned(&written.blocks).collect(),
            notice,
        };
        let at = Address::of(written.at.resource.clone());
        let thread = written.at.thread();
        said_before.push(written);
        SAID.put(ctx, &said_before);
        announce(ctx, &at, thread, POSTED_KIND, abi::encode(&posted));
        Ok(())
    }

    fn delete(ctx: &ExecCtx, message_id: String) -> Result<(), Error> {
        let mut said = all(ctx)?;
        if let Some(one) = said.iter_mut().find(|one| one.message_id == message_id) {
            one.deleted = true;
            one.blocks.clear();
        }
        SAID.put(ctx, &said);
        note(ctx, Op::Delete { message_id })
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

    fn listen(ctx: &ExecCtx, resource: Resource, listening: bool) -> Result<(), Error> {
        let heard = (resource.clone(), ctx.sender_account()?);
        let mut listeners = LISTENING.get(ctx)?.unwrap_or_default();
        listeners.retain(|one| *one != heard);
        if listening {
            listeners.push(heard);
        }
        LISTENING.put(ctx, &listeners);
        note(
            ctx,
            Op::Listen {
                resource,
                listening,
            },
        )
    }

    fn report(
        ctx: &ExecCtx,
        resource: Resource,
        seq: Option<u64>,
        text: Option<String>,
    ) -> Result<(), Error> {
        let report = Op::Report {
            resource,
            seq,
            note: text,
        };
        note(ctx, report)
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
        let from = page
            .after
            .as_ref()
            .map_or(Ok(0), |after| abi::decode::<u64>(after));
        let from = from.map_err(|_| not_found("this page was never answered"))?;
        let left = said.len() as u64 > from.saturating_add(page.limit());
        let shown = said.into_iter().skip(from as usize);
        let shown = shown.take(page.limit().try_into().unwrap_or(usize::MAX));
        Ok(PageResponse {
            height: ctx.env().height,
            items: shown
                .map(|one| read(ctx, reader, one))
                .collect::<Result<_, _>>()?,
            next: left.then(|| abi::encode(&(from + page.limit()))),
        })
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
        let hears = |account: AccountNumber| match (listeners.contains(&account), whole) {
            (true, _) => Hears::Listens,
            (false, Some(owner)) if owner == account => Hears::Whole,
            (false, _) => Hears::Unchosen,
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

    fn posted_in(_: &QueryCtx, _: Vec<String>) -> Result<Vec<Option<u64>>, Error> {
        a_screens()
    }

    fn heads(_: &QueryCtx, _: Places, _: PageRequest) -> Result<PageResponse<Head>, Error> {
        a_screens()
    }

    fn unread(_: &QueryCtx, _: Vec<(Address, ReadTo)>) -> Result<Vec<bool>, Error> {
        a_screens()
    }

    fn heard(
        _: &QueryCtx,
        _: AccountNumber,
        _: PageRequest,
    ) -> Result<PageResponse<Resource>, Error> {
        a_screens()
    }

    fn find(
        _: &QueryCtx,
        _: String,
        _: (String, String),
        _: PageRequest,
    ) -> Result<PageResponse<Message>, Error> {
        a_screens()
    }

    fn attached(_: &QueryCtx, _: String, _: [u8; 32]) -> Result<Option<BlobId>, Error> {
        a_screens()
    }

    fn speakers(_: &QueryCtx, _: Address, _: PageRequest) -> Result<PageRows<Speaker>, Error> {
        a_screens()
    }

    fn begun(_: &QueryCtx, _: Address, _: Option<u64>, _: u64) -> Result<Vec<u64>, Error> {
        a_screens()
    }

    fn reported(_: &QueryCtx) -> Result<Reported, Error> {
        a_screens()
    }

    fn told_above(_: &QueryCtx, _: Address, _: u64) -> Result<Option<u64>, Error> {
        a_screens()
    }

    fn sealed(_: &QueryCtx, _: Resource, _: Option<u64>) -> Result<Option<Sealed>, Error> {
        Ok(None)
    }

    fn repliers(
        _: &QueryCtx,
        _: (Address, u64),
        _: PageRequest,
    ) -> Result<PageRows<Speaker>, Error> {
        a_screens()
    }
}

fn a_screens<T>() -> Result<T, Error> {
    Err(invalid("a screen alone asks this, and the board has none"))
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
