//! A second program in the `rooms` role, for tests: it keeps a network's rooms as one list, each open to
//! everybody, and shares nothing with chat but the trait. What programs that name, list and link rooms do
//! beside it, they do beside any program that fills the role.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, ExecCtx, Program, QueryCtx, invalid};
use resource_trait::{Access, Address, Described, Label, Resources, What};
use rooms_trait::{By, PageRequest, PageRows, ROOM, RoomName, Rooms, link_tail, room};
use store::Item;

const OPENED: Item<Vec<RoomName>> = Item::new("opened");

pub struct Hall;

/// The one op of its own: it opens a room.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Opens {
    pub room: String,
    pub name: String,
}

impl Program for Hall {
    const NAME: &'static str = "hall";
    const IMPLEMENTS: Option<program::implements::Implements> =
        Some(program::implements!(Hall: rooms_trait, resource_trait));
    type Op = Opens;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, Opens { room, name }: Opens) -> Result<(), Error> {
        let mut opened = opened(ctx)?;
        opened.push(RoomName { id: room, name });
        OPENED.put(ctx, &opened);
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

fn opened(ctx: &QueryCtx) -> Result<Vec<RoomName>, Error> {
    Ok(OPENED.get(ctx)?.unwrap_or_default())
}

fn page_of<T>(items: Vec<T>) -> PageRows<T> {
    PageRows { items, next: None }
}

fn a_screens<T>() -> Result<T, Error> {
    Err(invalid("a screen alone asks this, and the hall has none"))
}

impl Rooms for Hall {
    fn directs(_: &QueryCtx, _: u64, _: PageRequest) -> Result<PageRows<String>, Error> {
        a_screens()
    }

    fn named(
        ctx: &QueryCtx,
        starts: String,
        by: By,
        _: PageRequest,
    ) -> Result<PageRows<RoomName>, Error> {
        let mut opened = opened(ctx)?;
        opened.retain(|room| match by {
            By::Name => room.name.starts_with(&starts),
            By::Id => room.id.starts_with(&starts),
        });
        Ok(page_of(opened))
    }

    fn has_people(ctx: &QueryCtx, room: String) -> Result<Option<bool>, Error> {
        let is_there = opened(ctx)?.iter().any(|open| open.id == room);
        Ok(is_there.then_some(true))
    }

    fn open_direct(_: &ExecCtx, _: u64) -> Result<(), Error> {
        a_screens()
    }
}

impl Resources for Hall {
    fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
        let is_there = opened(ctx)?.iter().any(|room| room.id == id);
        Ok((is_there && kind == ROOM).then_some(Access::OPEN))
    }

    fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
        let (id, seq) = match what {
            What::Object { kind, id, .. } if kind == ROOM => (id, None),
            What::Object { .. } | What::Item { .. } => return Ok(None),
            What::Link { tail } => {
                let mut tail = tail.into_iter();
                let Some(id) = tail.next() else {
                    return Ok(None);
                };
                (id, tail.next().and_then(|seq| seq.parse().ok()))
            }
        };
        let found = opened(ctx)?.into_iter().find(|room| room.id == id);
        Ok(found.map(|found| Described {
            at: Address::of(room(&ctx.env().program, &found.id)),
            seq,
            label: Some(Label {
                title: found.name,
                path: link_tail(&found.id, None),
            }),
        }))
    }
}
