//! A resource program for the tests: rooms whose access, opener and posters a test sets, answering
//! conversations' discussable and may_post hooks as a real program answers them, and keeping the
//! posts it hears.
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSerialize};
use store::{Map, PageRequest, PageRows};

use ::program::{Error, ExecCtx, MockChain, Origin, Principal, Program, QueryCtx};

use crate::{Access, Hand, Held, Hooks, Label, Moved, Posting, Tags, Told};

pub(super) const ROOMS: &str = "rooms";
pub(super) const KIND: &str = "room";

#[derive(BorshSerialize, BorshDeserialize, Debug, Clone)]
pub(super) struct Row {
    pub access: Access,
    pub opener: Principal,
    pub posters: Vec<Principal>,
    pub archived: bool,
}

const ROWS: Map<String, Row> = Map::new("rooms/");
const HEARD: Map<u64, Told> = Map::new("heard/");
const HELD: Map<u64, Moved> = Map::new("held/");
const LINKED: Map<u64, (crate::Address, crate::Linking)> = Map::new("linked/");

pub(super) struct Rooms;

#[derive(BorshSerialize, BorshDeserialize, Debug)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub(super) enum RoomsOp {
    Open {
        id: String,
        row: Row,
    } = 0,
    Close {
        id: String,
    } = 1,
    Told(Told) = 2,
    Seat {
        id: String,
        who: Principal,
        member: bool,
    } = 3,
    Archive {
        id: String,
        archived: bool,
    } = 4,
    Posting {
        id: String,
        posting: Posting,
    } = 5,
    Hold {
        rows: Vec<Moved>,
    } = 6,
    Handed {
        through: Vec<u8>,
    } = 7,
    Link(crate::Address, crate::Linking) = 8,
}

#[derive(BorshSerialize, BorshDeserialize, Debug)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub(super) enum RoomsQuery {
    Discussable {
        kind: String,
        id: String,
    } = 0,
    MayPost {
        kind: String,
        id: String,
        sender: Principal,
    } = 1,
    Heard = 2,
    Link {
        tail: Vec<String>,
    } = 3,
    Held {
        limit: u32,
    } = 4,
    Label {
        kind: String,
        id: String,
    } = 5,
    Holds {
        message_id: String,
    } = 6,
    Hearing {
        kind: String,
        id: String,
    } = 7,
    PartLabel {
        kind: String,
        id: String,
        anchor: Vec<crate::Part>,
    } = 8,
    PlaceOf {
        kind: String,
        id: String,
    } = 9,
    Members {
        kind: String,
        id: String,
        accounts: Vec<u64>,
    } = 10,
    LinkPlace {
        tail: Vec<String>,
    } = 11,
    Linking {
        at: crate::Address,
        between: Vec<crate::Between>,
        page: PageRequest,
    } = 12,
}

#[derive(BorshSerialize, BorshDeserialize, Debug)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub(super) enum RoomsReply {
    Discussable(Option<Access>) = 0,
    MayPost(bool) = 1,
    Heard(Vec<Told>) = 2,
    Link(Option<crate::Linked>) = 3,
    Held(Held) = 4,
    Label(Option<Label>) = 5,
    Holds(bool) = 6,
    Hearing(Option<crate::Hearing>) = 7,
    Place(Option<crate::Address>) = 8,
    Members(Vec<u64>) = 9,
    Linking(PageRows<Open<crate::Linking>>) = 10,
}

pub(super) fn hooks() -> Hooks {
    Hooks {
        discussable: Tags { query: 0, reply: 0 },
        may_post: Some(Tags { query: 1, reply: 1 }),
        told: Some(2),
        link: Some(Tags { query: 3, reply: 3 }),
        hand: Some(Hand {
            held: Tags { query: 4, reply: 4 },
            handed: 7,
            holds: Tags { query: 6, reply: 6 },
        }),
        label: Some(Tags { query: 5, reply: 5 }),
    }
}

pub(super) fn hearing_tags() -> Tags {
    Tags { query: 7, reply: 7 }
}

pub(super) fn members_tags() -> Tags {
    Tags {
        query: 10,
        reply: 9,
    }
}

pub(super) const LINE: &str = "line";

pub(super) fn part_label_tags() -> Tags {
    Tags { query: 8, reply: 5 }
}

pub(super) const STRAY: &str = "stray";

pub(super) fn place_of_tags() -> Tags {
    Tags { query: 9, reply: 8 }
}

pub(super) fn link_place_tags() -> Tags {
    Tags {
        query: 11,
        reply: 8,
    }
}

pub(super) fn linking_tags() -> Tags {
    Tags {
        query: 12,
        reply: 10,
    }
}

fn change(ctx: &ExecCtx, id: &str, edit: impl FnOnce(&mut Row)) -> Result<(), Error> {
    let id = id.to_owned();
    let mut row = ROWS
        .get(ctx, &id)?
        .ok_or_else(|| ::program::not_found(format!("no room {id}")))?;
    edit(&mut row);
    ROWS.put(ctx, &id, &row);
    Ok(())
}

impl Program for Rooms {
    const NAME: &'static str = ROOMS;
    type Op = RoomsOp;
    type Query = RoomsQuery;
    type Reply = RoomsReply;

    fn execute(ctx: &ExecCtx, op: RoomsOp) -> Result<(), Error> {
        match op {
            RoomsOp::Open { id, row } => ROWS.put(ctx, &id, &row),
            RoomsOp::Close { id } => ROWS.remove(ctx, &id),
            RoomsOp::Told(posted) => {
                let next = HEARD.all(ctx)?.len() as u64;
                HEARD.put(ctx, &next, &posted);
            }
            RoomsOp::Link(at, linking) => {
                let next = LINKED.all(ctx)?.len() as u64;
                LINKED.put(ctx, &next, &(at, linking));
            }
            RoomsOp::Seat { id, who, member } => change(ctx, &id, |row| {
                row.posters.retain(|poster| *poster != who);
                if member {
                    row.posters.push(who);
                }
            })?,
            RoomsOp::Archive { id, archived } => change(ctx, &id, |row| row.archived = archived)?,
            RoomsOp::Posting { id, posting } => {
                change(ctx, &id, |row| row.access.posting = posting)?
            }
            RoomsOp::Hold { rows } => {
                let next = HELD.all(ctx)?.last().map_or(0, |(at, _)| at + 1);
                for (at, row) in (next..).zip(rows) {
                    HELD.put(ctx, &at, &row);
                }
            }
            RoomsOp::Handed { through } => {
                if through.is_empty() {
                    return Ok(());
                }
                let through: u64 = abi::decode(&through)
                    .map_err(|_| ::program::invalid("through names a held row"))?;
                for (at, _) in HELD.all(ctx)? {
                    if at <= through {
                        HELD.remove(ctx, &at);
                    }
                }
                if HELD.all(ctx)?.is_empty() {
                    for (id, _) in ROWS.all(ctx)? {
                        change(ctx, &id, |row| row.access.moving = false)?;
                        let retell = crate::Op::Retell {
                            kind: KIND.into(),
                            id,
                        };
                        ctx.emit(crate::PROGRAM, &retell, ::program::Reply::None);
                    }
                }
            }
        }
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: RoomsQuery) -> Result<RoomsReply, Error> {
        Ok(match query {
            RoomsQuery::Discussable { kind, id } => {
                let row = match kind == KIND {
                    true => ROWS.get(ctx, &id)?,
                    false => None,
                };
                RoomsReply::Discussable(row.map(|row| match row.archived {
                    true => Access {
                        posting: Posting::Closed,
                        ..row.access
                    },
                    false => row.access,
                }))
            }
            RoomsQuery::MayPost { id, sender, .. } => RoomsReply::MayPost(
                ROWS.get(ctx, &id)?
                    .is_some_and(|row| row.opener == sender || row.posters.contains(&sender)),
            ),
            RoomsQuery::Link { tail } => RoomsReply::Link(match tail.as_slice() {
                [id] => Some(crate::Linked {
                    kind: KIND.to_owned(),
                    id: id.clone(),
                    seq: None,
                }),
                [id, seq] => seq.parse().ok().map(|seq| crate::Linked {
                    kind: KIND.to_owned(),
                    id: id.clone(),
                    seq: Some(seq),
                }),
                _ => None,
            }),
            RoomsQuery::Held { limit } => {
                let rows: Vec<_> = HELD.all(ctx)?.into_iter().take(limit as usize).collect();
                let through = rows
                    .last()
                    .map(|(at, _)| abi::encode(at))
                    .unwrap_or_default();
                let rows = rows.into_iter().map(|(_, row)| row).collect();
                RoomsReply::Held(Held { rows, through })
            }
            RoomsQuery::Label { kind, id } => {
                RoomsReply::Label((kind == KIND && ROWS.has(ctx, &id)).then(|| Label {
                    title: format!("Room {id}"),
                    path: vec![id],
                }))
            }
            RoomsQuery::PartLabel { kind, id, anchor } => {
                let known = kind == KIND && ROWS.has(ctx, &id);
                let line = match anchor.as_slice() {
                    [part] if part.kind == LINE => Some(part.id.clone()),
                    _ => None,
                };
                RoomsReply::Label(line.filter(|_| known).map(|line| Label {
                    title: format!("Line {line} of room {id}"),
                    path: vec![id, line],
                }))
            }
            RoomsQuery::LinkPlace { tail } => RoomsReply::Place(match tail.as_slice() {
                [room, kind, line] if kind == LINE => {
                    let resource = crate::Resource::new(ROOMS, KIND, room);
                    Some(crate::Address::at(resource, vec![crate::Part::new(LINE, line)]))
                }
                [kind, room] if kind == STRAY => Some(crate::Address::of(
                    crate::Resource::new("elsewhere", KIND, room),
                )),
                _ => None,
            }),
            RoomsQuery::PlaceOf { kind, id } => {
                let line = id.split_once('.');
                let place = match (kind.as_str(), line) {
                    (LINE, Some((room, line))) if ROWS.has(ctx, &room.to_owned()) => {
                        let resource = crate::Resource::new(ROOMS, KIND, room);
                        Some(crate::Address::at(resource, vec![crate::Part::new(LINE, line)]))
                    }
                    (STRAY, _) => Some(crate::Address::of(crate::Resource::new(
                        "elsewhere",
                        KIND,
                        &id,
                    ))),
                    _ => None,
                };
                RoomsReply::Place(place)
            }
            RoomsQuery::Holds { message_id } => RoomsReply::Holds(HELD.all(ctx)?.into_iter().any(
                |(_, row)| matches!(row, Moved::Message { row, .. } if row.message_id == message_id),
            )),
            RoomsQuery::Hearing { kind, id } => {
                let row = match kind == KIND {
                    true => ROWS.get(ctx, &id)?,
                    false => None,
                };
                RoomsReply::Hearing(row.map(|row| crate::Hearing {
                    owner: row.opener.account(),
                    level: crate::Level::All,
                }))
            }
            RoomsQuery::Members { kind, id, accounts } => {
                let row = match kind == KIND {
                    true => ROWS.get(ctx, &id)?,
                    false => None,
                };
                let counted = |account: &u64| {
                    let who = Principal::Account(*account);
                    row.as_ref()
                        .is_some_and(|row| row.opener == who || row.posters.contains(&who))
                };
                RoomsReply::Members(accounts.into_iter().filter(counted).collect())
            }
            RoomsQuery::Linking { at, between, page } => {
                let every: Vec<_> = (LINKED.all(ctx)?.into_iter())
                    .filter(|(_, (said_in, _))| *said_in == at)
                    .map(|(_, (_, linking))| Open::from(linking))
                    .collect();
                let listing = page.listing(ctx, PageRequest::scope_of(&(at, between)))?;
                RoomsReply::Linking(listing.slice(&every)?.into())
            }
            RoomsQuery::Heard => RoomsReply::Heard(
                HEARD
                    .all(ctx)?
                    .into_iter()
                    .map(|(_, posted)| posted)
                    .collect(),
            ),
        })
    }
}

pub(super) fn seat(chain: &mut MockChain) {
    chain.seat::<Rooms>(ROOMS);
    chain.register(ROOMS, 904);
    let register = crate::Op::Register { hooks: hooks() };
    chain
        .submit(Origin::Program(ROOMS.into()), crate::PROGRAM, &register)
        .unwrap();
    let register_part_label = crate::Op::RegisterPartLabel {
        part_label: part_label_tags(),
    };
    chain
        .submit(
            Origin::Program(ROOMS.into()),
            crate::PROGRAM,
            &register_part_label,
        )
        .unwrap();
}

pub(super) fn open_on(chain: &MockChain, id: &str, access: Access, opener: Principal) {
    let rooms = Origin::Program(ROOMS.into());
    let row = Row {
        access,
        opener,
        posters: Vec::new(),
        archived: false,
    };
    let open = RoomsOp::Open {
        id: id.into(),
        row: row.clone(),
    };
    let opener = row.opener;
    chain.submit(rooms.clone(), ROOMS, &open).unwrap();
    let retell = crate::Op::Retell {
        kind: KIND.into(),
        id: id.into(),
    };
    chain
        .submit(rooms.clone(), crate::PROGRAM, &retell)
        .unwrap();
    if let Some(account) = opener.account() {
        let follow = crate::Op::Follow {
            resource: crate::Resource::new(ROOMS, KIND, id),
            account,
            following: true,
        };
        chain.submit(rooms, crate::PROGRAM, &follow).unwrap();
    }
}

pub(super) fn seat_on(chain: &MockChain, id: &str, account: u64, member: bool) {
    let rooms = Origin::Program(ROOMS.into());
    let seat = RoomsOp::Seat {
        id: id.into(),
        who: Principal::Account(account),
        member,
    };
    chain.submit(rooms.clone(), ROOMS, &seat).unwrap();
    let follow = crate::Op::Follow {
        resource: crate::Resource::new(ROOMS, KIND, id),
        account,
        following: member,
    };
    chain.submit(rooms, crate::PROGRAM, &follow).unwrap();
}

pub(super) fn dm_on(chain: &MockChain, one: u64, other: u64) -> String {
    let id = format!("dm-{one}-{other}");
    let access = Access {
        readers: crate::Readers::Peers(vec![one, other]),
        posting: Posting::Asked,
        ..Access::OPEN
    };
    open_on(chain, &id, access, Principal::Account(one));
    seat_on(chain, &id, other, true);
    id
}
