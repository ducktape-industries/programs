//! The sender on a node it calls: what it hands the relay where the node refuses it a call, where it
//! starts again, where another program comes to tell the notices and where the route names another
//! computer. It asks push alone, so no program of the notifications role is seated here.
mod cards;
mod unanswered;
mod unseen;

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};

use abi::open::{Later, Open};
use abi::role::halo::{
    BLOBS_READ, BlobsRead, Event, LAND, MAX_PAGE, PLACEMENT, Placement, QUERY, QueryAsk,
    Row as Held, Rows, SECRETS, Seeding,
};
use abi::{Blob, BlobId};
use blob::contract::{Op as Blobs, Released};
use borsh::io::{Read, Write};
use followed_trait::{Answered, Rows as From};
use notifications_trait::{Carried, NAME, Notice, ToCarry};
use notifier_trait::{Change, Kind, Object, Reason, Source, Words};
use program::implements::Called;
use program::kernel::refusal_from;
use program::{
    Awaiting, Cause, ExecCtx, MockChain, MockHost, Origin, Program, QueryCtx, unauthorized,
};
use push_contract::cards::{Card, Shown};
use push_contract::{
    Class, Enrolled, Header, Holder, Path, Reads, Received, RelayAt, Sealed, SeenAt,
};
use store::PageResponse;
use store::progress::{Progress, Progresses};

use super::*;
use crate::Op;
use crate::halo::PushHalo;
use crate::halo::notices::NOTICES;

const RECORD: &str = "notices";
const LATER: &str = "later-notices";
const ADA: u64 = 15;
const NODE: [u8; 32] = [1; 32];

/// What comes of one batch, once the run that handed it is over: the relay takes it, takes it with its
/// answer cut off, never sees it, or no computer says anything of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Relay {
    Takes,
    TakesUnheard,
    IsDown,
    IsSilent,
}

/// What the chain and the node keep apart from any run: a refused run undoes none of it.
#[derive(Default)]
struct Node {
    /// push's own rows.
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    /// Which program tells the notices now, and what each that did ever told, the quiet ones too.
    teller: ProgramId,
    told: BTreeMap<ProgramId, Vec<Carried>>,
    received: Option<Received>,
    secrets: BTreeMap<String, Vec<u8>>,
    devices: Vec<Device>,
    cards: Vec<Card>,
    /// What the program a card is of answers; none where it refuses.
    progress: Option<Option<Progress>>,
    shown: Vec<(Vec<u8>, Shown, Vec<u8>)>,
    /// The batch bodies an older sender put on the node, and the bundles of them let go.
    bodies: Vec<(BlobId, Vec<u8>)>,
    released: Vec<u64>,
    followed: Vec<(u32, ProgramId)>,
    /// The route names another computer's key.
    is_elsewhere: bool,
    sent: Vec<(Vec<u8>, u64, What)>,
    /// Every notice and every batch is a block of its own.
    height: u64,
    /// What push answers a notice says that stands; none where it refuses. Beside it, what each letter said.
    says: Option<Option<Says>>,
    said: Vec<Option<Says>>,
    /// What comes of the next batches, which the relay takes past these, and the one on its way.
    relay: VecDeque<Relay>,
    out: Option<(Handed, Vec<u8>, Vec<Retired>)>,
    /// The batches the relay took, by number, and every write and batch as the sender made them.
    numbers: Vec<u64>,
    made: Vec<String>,
    refuses: Option<&'static str>,
    /// The link its route goes over is closed.
    closed: bool,
    /// Its route names another relay now.
    has_moved: bool,
    dropped: Vec<Vec<u8>>,
    waits: Vec<Waiting>,
    taken_in: Vec<SeenAt>,
}

thread_local! {
    static ON: RefCell<Node> = RefCell::default();
}

fn told<T: BorshDeserialize>(bytes: &[u8]) -> T {
    abi::decode(bytes).unwrap()
}

/// A key no value seals to: X25519's identity.
const SEALS_NOTHING: [u8; 32] = [0; 32];

/// What a node takes as a secret's name: core's `named` in `crates/halo-node/src/placed/secrets.rs`.
fn is_a_name(name: &str) -> bool {
    let plain = (name.bytes()).all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte));
    plain && !name.is_empty() && !name.starts_with('.')
}

impl Node {
    fn next_height(&mut self) -> u64 {
        self.height += 1;
        self.height
    }

    fn is_over(&self, change: u64) -> bool {
        let mut told = self.told.values().flatten();
        told.any(|told| told.ends == Some(change))
    }

    fn to_carry(&self, after: u64, limit: u64) -> ToCarry {
        let told = self.told.get(&self.teller).into_iter().flatten();
        let next = told.clone().filter(|told| told.number > after);
        let next: Vec<&Carried> = next.take(limit as usize).collect();
        let wakes = |told: &&Carried| matches!(told.strength, Strength::Ring | Strength::Alert);
        ToCarry {
            through: next.last().map_or(after, |last| last.number),
            items: next.into_iter().filter(wakes).map(Open::of).collect(),
            newest: told.last().map_or(0, |newest| newest.number),
        }
    }

    fn answer(&mut self, call: &str, asked: &[u8]) -> Result<Vec<u8>, Error> {
        Ok(match call {
            HOLD => Vec::new(),
            PLACEMENT => abi::encode(&Placement {
                id: 1,
                node: NODE.to_vec(),
                program: crate::PROGRAM.into(),
                code: BlobId::Sha256([0; 32]),
                grants: Vec::new(),
                folder: None,
                by: ADA,
                since: 1,
            }),
            FOLLOW => {
                let ask: FollowAsk = told(asked);
                self.followed.push((ask.id, ask.program));
                Vec::new()
            }
            SECRETS => self.secret(told(asked)),
            QUERY => self.query(told(asked))?,
            BLOBS_READ => {
                let ask: BlobsRead = told(asked);
                let read = ask.ids.iter().map(|id| {
                    let (_, body) = self.bodies.iter().find(|(held, _)| held == id)?;
                    Some(Blob {
                        kind: "push-batch".into(),
                        body: body.clone(),
                    })
                });
                abi::encode(&read.collect::<Vec<_>>())
            }
            LAND => self.land(told(asked)),
            other => panic!("the sender called {other}"),
        })
    }

    fn secret(&mut self, ask: SecretAsk) -> Vec<u8> {
        match ask {
            SecretAsk::Get { name } => abi::encode(&self.secrets.get(&name)),
            SecretAsk::Put { name, value } => {
                self.made.push(name.clone());
                self.secrets.insert(name, value);
                Vec::new()
            }
            SecretAsk::Remove { name } => {
                self.secrets.remove(&name);
                Vec::new()
            }
            SecretAsk::Open { sealed } => abi::encode(&sealed),
            SecretAsk::Seal { plain, .. } => abi::encode(&plain),
            SecretAsk::Sign { .. } => abi::encode(&vec![9u8; 64]),
            other => panic!("the sender asked {other:?}"),
        }
    }

    fn query(&self, QueryAsk { program, query }: QueryAsk) -> Result<Vec<u8>, Error> {
        let followed = Called::opened::<followed_trait::Op, followed_trait::Query>(&query);
        let Some(followed_trait::Query::Ask { of }) = followed else {
            return self.answered(&program, &query);
        };
        let (answer, program) = match program.as_str() {
            crate::PROGRAM => (self.answered(&program, &of), self.teller.clone()),
            _ => (Ok(Vec::new()), program),
        };
        let from = From {
            program,
            under: vec![b"row/".to_vec()],
        };
        let answered = Answered {
            answer: answer.map_err(refusal_from),
            from: Ok(vec![from]),
        };
        let reply = followed_trait::Reply::Answer(Open::of(&answered));
        Ok(abi::encode(&reply))
    }

    fn answered(&self, program: &str, query: &[u8]) -> Result<Vec<u8>, Error> {
        let silent = || wrong_state("it answers nobody");
        Ok(match program {
            crate::PROGRAM => abi::encode(&match told(query) {
                Query::ToCarry { .. } if self.is_elsewhere => {
                    return Err(unauthorized("the route names another computer"));
                }
                Query::ToCarry { after, limit } => Reply::ToCarry(self.to_carry(after, limit)),
                Query::Received { .. } => Reply::Received(self.received.clone()),
                Query::Routed => {
                    let mut route = route();
                    if self.is_elsewhere {
                        route.key = [8; 32];
                    }
                    if self.has_moved {
                        route.relay.key = [6; 32];
                    }
                    Reply::Routed(Some(Open::from(route)))
                }
                Query::Outbound => Reply::Authority((!self.closed).then(|| Authority {
                    path: Path::Local {
                        network: b"net".to_vec(),
                    },
                    key: NODE,
                })),
                Query::Devices { .. } => Reply::Devices(PageResponse {
                    items: self.devices.clone(),
                    next: None,
                    height: 1,
                }),
                Query::CardsAt { address, .. } => {
                    let of_it = self.cards.iter().filter(|card| card.address == address);
                    Reply::Cards(PageResponse {
                        items: of_it.cloned().map(Open::from).collect(),
                        next: None,
                        height: 1,
                    })
                }
                Query::Says { change } if self.is_over(change) => Reply::Says(None),
                Query::Says { .. } => {
                    let says = self.says.clone().ok_or_else(silent)?;
                    Reply::Says(says.map(Open::from))
                }
                other => panic!("the sender asked push {other:?}"),
            }),
            cards::OF => cards::answered(self.progress.clone().ok_or_else(silent)?),
            _ => abi::encode(&Answer::Known(vec![None])),
        })
    }

    fn land(&mut self, (program, op): (ProgramId, Vec<u8>)) -> Vec<u8> {
        if program != crate::PROGRAM {
            let Blobs::Release { from, to, .. } = told(&op) else {
                panic!("the sender landed another op of {program}")
            };
            self.released.extend(from..to);
            return abi::encode(&Released {
                released: 1,
                next: None,
            });
        }
        let (signed, body, wakes) = match told(&op) {
            Op::SendBatch {
                signed,
                body,
                wakes,
            } => (signed, body, wakes),
            Op::DropCards { cards } => {
                self.dropped.extend(cards.into_iter().map(|card| card.key));
                return Vec::new();
            }
            Op::DropDevices { devices } => {
                let named: Vec<_> = devices.into_iter().map(|device| device.key).collect();
                self.devices.retain(|device| !named.contains(&device.key));
                self.dropped.extend(named);
                return Vec::new();
            }
            Op::Wait { waits } => {
                self.waits.extend(waits);
                return Vec::new();
            }
            Op::DropSeen { seen } => {
                for at in &seen {
                    self.rows.remove(&SEEN.key(&(at.account, at.order)));
                }
                self.taken_in.extend(seen);
                return Vec::new();
            }
            other => panic!("the sender landed {other:?}"),
        };
        let number = signed.header.sequence;
        self.made.push(format!("batch {number}"));
        let handed = Handed {
            key: NODE,
            sequence: number,
            at: self.next_height(),
            stands: Stands::Out,
        };
        self.stands(&handed);
        self.out = Some((handed, body, wakes));
        Vec::new()
    }

    fn stands(&mut self, handed: &Handed) -> Row {
        let row = abi::encode(handed);
        self.rows.insert(HANDED.key(), row.clone());
        (HANDED.key(), Some(row))
    }

    /// What came of the batch on its way, as the chain keeps it; none where nobody says.
    fn comes_back(&mut self) -> Option<Row> {
        let (handed, body, wakes) = self.out.take()?;
        let relay = self.relay.pop_front().unwrap_or(Relay::Takes);
        if matches!(relay, Relay::Takes | Relay::TakesUnheard) {
            self.takes(handed.sequence, &body, wakes);
        }
        let stands = match relay {
            Relay::IsSilent => return None,
            Relay::Takes => Stands::Over,
            Relay::TakesUnheard | Relay::IsDown => Stands::Failed {
                why: format!("{relay:?}"),
            },
        };
        Some(self.stands(&Handed { stands, ..handed }))
    }

    /// The relay keeps the last number it took: that one and any before it wake nobody again.
    fn takes(&mut self, number: u64, body: &[u8], wakes: Vec<Retired>) {
        if self.numbers.last().is_some_and(|last| *last >= number) {
            return;
        }
        self.numbers.push(number);
        let letters: Vec<Wake> = told(body);
        for (retired, wake) in wakes.into_iter().zip(letters) {
            if let Class::Card(shown) = wake.class {
                self.shown.push((retired.key, shown, wake.letter));
                continue;
            }
            let Letter::Told(letter) = told::<Open<Letter>>(&wake.letter).read().unwrap();
            self.sent.push((retired.key, letter.change, letter.what));
            self.said
                .push(letter.says.0.map(|says| says.read().unwrap()));
        }
    }
}

#[derive(Debug)]
struct Asked(Vec<u8>);

impl BorshSerialize for Asked {
    fn serialize<W: Write>(&self, writer: &mut W) -> borsh::io::Result<()> {
        writer.write_all(&self.0)
    }
}

impl BorshDeserialize for Asked {
    fn deserialize_reader<R: Read>(reader: &mut R) -> borsh::io::Result<Self> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes)?;
        Ok(Self(bytes))
    }
}

/// A call of the node, seated under the call's name.
struct Call;

impl Program for Call {
    const NAME: &'static str = "node";
    type Op = Asked;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, Asked(asked): Asked) -> Result<(), Error> {
        let env = ctx.env();
        let call = env.program.as_str();
        let named = match call {
            SECRETS => match told(&asked) {
                SecretAsk::Get { name }
                | SecretAsk::Put { name, .. }
                | SecretAsk::Remove { name }
                    if !is_a_name(&name) =>
                {
                    return Err(wrong_state(format!("{name:?} is no secret name")));
                }
                SecretAsk::Put { name, .. } => name,
                _ => call.to_owned(),
            },
            _ => call.to_owned(),
        };
        let seals_nothing = call == SECRETS
            && matches!(told(&asked), SecretAsk::Seal { to, .. } if to == SEALS_NOTHING);
        if seals_nothing {
            return Err(program::invalid("the value does not seal"));
        }
        let refused = ON.with_borrow_mut(|node| node.refuses.take_if(|call| **call == named));
        if refused.is_some() {
            return Err(wrong_state(format!("the node refuses {named} once")));
        }
        ctx.set_return_data(ON.with_borrow_mut(|node| node.answer(call, &asked))?);
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

/// The placement beside its program, whose rows it reads as a placement does.
struct Placing;

impl Program for Placing {
    const NAME: &'static str = PushHalo::NAME;
    type Op = Event;
    type Query = abi::Scan;
    type Reply = Rows;

    fn query(_: &QueryCtx, scan: abi::Scan) -> Result<Rows, Error> {
        let limit = scan.limit.map_or(usize::MAX, |limit| limit as usize);
        let within =
            |key: &Vec<u8>| *key >= scan.lo && scan.hi.as_ref().is_none_or(|before| key < before);
        let rows = ON.with_borrow(|node| {
            let held = node.rows.iter().filter(|(key, _)| within(key));
            held.take(limit)
                .map(|(key, value)| Held {
                    key: key.clone(),
                    value: value.clone(),
                })
                .collect()
        });
        Ok(Rows { rows, next: None })
    }
}

impl Awaiting for Placing {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        <PushHalo as Awaiting>::execute(ctx, event).await
    }
}

fn route() -> Routed {
    Routed {
        link: None,
        key: NODE,
        relay: RelayAt {
            at: "https://push.example.org".into(),
            key: [5; 32],
            web: None,
        },
    }
}

fn seated_with(teller: &str) -> MockChain {
    ON.with_borrow_mut(|node| node.teller = teller.into());
    let mut chain = MockChain::founded(MockHost::roles_with(NAME, teller));
    chain.seat_awaiting::<Placing>(crate::PROGRAM);
    for call in [HOLD, PLACEMENT, FOLLOW, SECRETS, QUERY, BLOBS_READ, LAND] {
        chain.seat::<Call>(call);
    }
    chain
}

fn started() -> MockChain {
    ON.set(Node::default());
    let chain = seated_with(RECORD);
    hears(&chain, Event::Placed { id: 1 }).unwrap();
    chain
}

fn runs(chain: &MockChain, event: &Event) -> Result<(), Error> {
    chain.submit(Origin::Root, crate::PROGRAM, event).map(drop)
}

/// The sender's run at `event`, and its runs at what came of each batch it handed.
fn hears(chain: &MockChain, event: Event) -> Result<(), Error> {
    runs(chain, &event)?;
    while let Some(row) = ON.with_borrow_mut(Node::comes_back) {
        runs(chain, &changed(ANSWERED, vec![row]))?;
    }
    Ok(())
}

fn relay(comes: impl IntoIterator<Item = Relay>) {
    ON.with_borrow_mut(|node| node.relay = comes.into_iter().collect());
}

fn changed(id: u32, writes: Vec<Row>) -> Event {
    Event::Changed {
        id,
        since: 1,
        height: 2,
        writes,
    }
}

fn seeded(id: u32, entries: Vec<(Vec<u8>, Vec<u8>)>) -> Event {
    Event::Seeded {
        id,
        since: 0,
        height: 2,
        entries,
        after: Seeding::Load,
    }
}

fn unanswered(id: u32, writes: Vec<Row>) -> Event {
    Event::Unanswered {
        id,
        since: 1,
        height: 2,
        why: "refused".into(),
        writes,
    }
}

fn phone(key: u8, order: u64) -> (Vec<u8>, Vec<u8>) {
    let enrollment = Enrollment::Device(Enrolled {
        holder: Holder {
            network: b"net".to_vec(),
            account: ADA,
            key: vec![key],
            generation: 0,
        },
        sender: NODE,
        letters: Reads::new([key; 32]),
        token: Sealed::new(vec![key]),
        by_digest: Later(true),
    });
    let registration = Registration {
        generation: 0,
        sender: NODE,
        order,
        sealed: abi::encode(&Open::of(&enrollment)),
    };
    let row = (DEVICES.key(&(ADA, vec![key])), abi::encode(&registration));
    let device = Device {
        key: vec![key],
        registration,
    };
    ON.with_borrow_mut(|node| node.devices.push(device));
    row
}

fn enrolls((key, row): (Vec<u8>, Vec<u8>)) -> Vec<Row> {
    vec![(key, Some(row))]
}

fn alerts(teller: &str, number: u64, ends: Option<u64>) {
    tells(teller, number, ends, Strength::Alert);
}

fn tells(teller: &str, number: u64, ends: Option<u64>, strength: Strength) {
    ON.with_borrow_mut(|node| {
        let told = Carried {
            number,
            account: ADA,
            strength,
            ends,
            actor: Actor::Account(18),
            height: node.next_height(),
        };
        node.told.entry(teller.into()).or_default().push(told);
    });
}

/// The number the sender follows the notices by.
fn the_notices() -> u32 {
    let of_them = |id: &u32| followed_trait::is_of(&changed(*id, Vec::new()), NOTICES);
    let followed = followed().into_iter().map(|(id, _)| id);
    followed.into_iter().find(of_them).unwrap()
}

/// A row moved that says how far the notices go, who tells them or which computer sends them.
fn another() -> Event {
    changed(the_notices(), Vec::new())
}

fn refuses(call: &'static str) {
    ON.with_borrow_mut(|node| node.refuses = Some(call));
}

fn sent() -> Vec<(u8, u64, What)> {
    ON.with_borrow(|node| {
        let sent = node.sent.iter().cloned();
        sent.map(|(key, change, what)| (key[0], change, what))
            .collect()
    })
}

fn followed() -> Vec<(u32, ProgramId)> {
    ON.with_borrow(|node| node.followed.clone())
}

fn notified_on_the_first_phone(chain: &MockChain) -> (Vec<u8>, Vec<u8>) {
    let first = phone(1, 1);
    hears(chain, changed(ENROLLED, enrolls(first.clone()))).unwrap();
    alerts(RECORD, 1, None);
    hears(chain, another()).unwrap();
    assert_eq!(sent(), [(1, 1, What::Notice)]);
    first
}

fn gone(key: u8) -> Vec<Row> {
    ON.with_borrow_mut(|node| node.devices.retain(|device| device.key != [key]));
    vec![(DEVICES.key(&(ADA, vec![key])), None)]
}

fn made() -> Vec<String> {
    ON.with_borrow_mut(|node| std::mem::take(&mut node.made))
}

#[test]
fn what_went_to_a_phone_that_is_gone_goes_to_the_one_before_it_past_a_run_the_node_refused() {
    for refused in [PLACE, LAND] {
        let chain = started();
        phone(2, 1);
        hears(&chain, changed(ENROLLED, enrolls(phone(1, 2)))).unwrap();
        alerts(RECORD, 1, None);
        hears(&chain, another()).unwrap();
        assert_eq!(sent(), [(1, 1, What::Notice)]);
        let gone = gone(1);
        refuses(refused);
        assert!(hears(&chain, changed(ENROLLED, gone.clone())).is_err());
        assert_eq!(sent().len(), 1, "{refused}");
        hears(&chain, unanswered(ENROLLED, gone.clone())).unwrap();
        assert_eq!(sent()[1..], [(2, 1, What::Notice)], "{refused}");
        hears(&chain, changed(ENROLLED, gone)).unwrap();
        assert_eq!(sent().len(), 2, "{refused}");
    }
}

#[test]
fn an_alert_leaves_behind_the_one_write_that_holds_it() {
    let chain = started();
    hears(&chain, changed(ENROLLED, enrolls(phone(1, 1)))).unwrap();
    alerts(RECORD, 1, None);
    made();
    runs(&chain, &another()).unwrap();
    assert_eq!(made(), [PLACE, "batch 1", "handed.15", PLACE]);
}

fn says() -> Says {
    let change = Change {
        seq: 1,
        source: Source {
            program: "task".into(),
            object: Object::new("task", "1").unwrap(),
        },
        revision: 1,
        recipient: ADA,
        reason: Reason::Mention,
        kind: Kind::Added,
        detail: Vec::new(),
        actor: Actor::Account(18),
        cause: Cause::Direct,
        height: 1,
    };
    Says {
        notice: Open::from(Notice {
            change,
            strength: Strength::Alert,
        }),
        words: Open::from(Words {
            title: "#design".into(),
            body: "ada: is this ready?".into(),
            link: None,
            filed: None,
            leave: None,
            waits: false,
        }),
        said: None,
        by: None,
    }
}

#[test]
fn an_alert_carries_what_its_notice_says_and_does_not_go_once_it_says_nothing() {
    let chain = started();
    hears(&chain, changed(ENROLLED, enrolls(phone(1, 1)))).unwrap();
    alerts(RECORD, 1, None);
    let says = says();
    ON.with_borrow_mut(|node| node.says = Some(Some(says.clone())));
    hears(&chain, another()).unwrap();
    for (seq, answered) in [(2, Some(None)), (3, None)] {
        ON.with_borrow_mut(|node| node.says = answered);
        alerts(RECORD, seq, None);
        hears(&chain, another()).unwrap();
    }
    let notice = |change| (1, change, What::Notice);
    assert_eq!(sent(), [notice(1), notice(3)]);
    let said = ON.with_borrow(|node| node.said.clone());
    assert_eq!(said, [Some(says), None]);
}

#[test]
fn a_ring_nobody_is_named_in_carries_what_its_program_says_of_it() {
    let chain = started();
    hears(&chain, changed(ENROLLED, enrolls(phone(1, 1)))).unwrap();
    tells(RECORD, 1, None, Strength::Ring);
    let says = says();
    ON.with_borrow_mut(|node| node.says = Some(Some(says.clone())));
    hears(&chain, another()).unwrap();
    assert_eq!(sent(), [(1, 1, What::Ring { by: None })]);
    let said = ON.with_borrow(|node| node.said.clone());
    assert_eq!(said, [Some(says)]);
}

#[test]
fn what_an_account_was_handed_is_known_after_the_node_refused_to_keep_it() {
    let chain = started();
    hears(&chain, changed(ENROLLED, enrolls(phone(1, 1)))).unwrap();
    alerts(RECORD, 1, None);
    refuses("handed.15");
    assert!(hears(&chain, another()).is_err());
    hears(&chain, unanswered(the_notices(), Vec::new())).unwrap();
    assert_eq!(sent(), [(1, 1, What::Notice)]);
    alerts(RECORD, 2, Some(1));
    hears(&chain, another()).unwrap();
    assert_eq!(sent()[1..], [(1, 2, What::Over { added: 1 })]);
}

#[test]
fn a_phone_that_enrolled_while_the_sender_was_down_is_woken_for_what_comes_after_it_alone() {
    let chain = started();
    let first = notified_on_the_first_phone(&chain);
    hears(&chain, seeded(ENROLLED, vec![first, phone(2, 2)])).unwrap();
    assert_eq!(sent().len(), 1);
    alerts(RECORD, 2, None);
    hears(&chain, another()).unwrap();
    assert_eq!(sent()[1..], [(2, 2, What::Notice)]);
}

#[test]
fn the_sender_follows_how_far_the_notices_go_beside_the_rows_of_push() {
    started();
    let notices = the_notices();
    for follow in [
        (notices, RECORD),
        (ENROLLED, crate::PROGRAM),
        (CARDED, crate::PROGRAM),
        (SAW, crate::PROGRAM),
        (OVERDUE, crate::PROGRAM),
        (ANSWERED, crate::PROGRAM),
    ] {
        assert!(followed().contains(&(follow.0, follow.1.to_owned())));
    }
}

#[test]
fn a_program_that_comes_to_tell_the_notices_is_followed_from_its_newest() {
    let chain = started();
    notified_on_the_first_phone(&chain);
    let follows = |teller: &str| followed().iter().any(|(_, followed)| followed == teller);
    alerts(LATER, 3, None);
    let chain = seated_with(LATER);
    refuses(FOLLOW);
    assert!(hears(&chain, another()).is_err());
    assert!(!follows(LATER));
    hears(&chain, unanswered(the_notices(), Vec::new())).unwrap();
    assert!(follows(LATER));

    alerts(LATER, 4, Some(1));
    hears(&chain, another()).unwrap();
    assert_eq!(sent().len(), 1);
    alerts(LATER, 5, None);
    hears(&chain, another()).unwrap();
    assert_eq!(sent()[1..], [(1, 5, What::Notice)]);
}

#[test]
fn a_computer_the_route_does_not_name_is_told_of_no_notice_until_it_does_and_begins_with_the_next()
{
    let names_it = |names_it: bool| ON.with_borrow_mut(|node| node.is_elsewhere = !names_it);
    ON.set(Node::default());
    names_it(false);
    let chain = seated_with(RECORD);
    hears(&chain, Event::Placed { id: 1 }).unwrap();
    phone(1, 1);
    alerts(RECORD, 1, None);
    hears(&chain, another()).unwrap();
    names_it(true);
    hears(&chain, another()).unwrap();
    assert!(sent().is_empty());
    alerts(RECORD, 2, None);
    hears(&chain, another()).unwrap();
    assert_eq!(sent(), [(1, 2, What::Notice)]);

    names_it(false);
    hears(&chain, another()).unwrap();
    alerts(RECORD, 3, None);
    names_it(true);
    hears(&chain, another()).unwrap();
    alerts(RECORD, 4, Some(2));
    alerts(RECORD, 5, Some(3));
    alerts(RECORD, 6, None);
    hears(&chain, another()).unwrap();
    let taken_down = (1, 4, What::Over { added: 2 });
    assert_eq!(sent()[1..], [taken_down, (1, 6, What::Notice)]);
}

#[test]
fn a_sender_that_built_batches_for_an_older_route_counts_on_from_them() {
    ON.set(Node::default());
    ON.with_borrow_mut(|node| {
        let stood = abi::encode(&(4u64, 7u64));
        node.secrets.insert("sender".into(), stood);
    });
    let chain = seated_with(RECORD);
    hears(&chain, Event::Placed { id: 1 }).unwrap();
    notified_on_the_first_phone(&chain);
    assert_eq!(ON.with_borrow(|node| node.numbers.clone()), [8]);
}

/// A phone as an app from before `Open` registered it, last of all.
fn older_phone() {
    let older = (b"net".to_vec(), ADA, vec![9u8], 0u64, NODE);
    let registration = Registration {
        generation: 0,
        sender: NODE,
        order: 9,
        sealed: abi::encode(&older),
    };
    let device = Device {
        key: vec![9],
        registration,
    };
    ON.with_borrow_mut(|node| node.devices.push(device));
}

fn dropped() -> Vec<Vec<u8>> {
    ON.with_borrow(|node| node.dropped.clone())
}

#[test]
fn a_phone_an_older_app_registered_is_passed_over_and_dropped() {
    let chain = started();
    older_phone();
    notified_on_the_first_phone(&chain);
    assert_eq!(dropped(), [[9]]);
}

#[test]
fn a_notice_to_an_account_no_phone_of_which_reads_drops_them_and_wakes_nobody() {
    let chain = started();
    older_phone();
    alerts(RECORD, 1, None);
    hears(&chain, another()).unwrap();
    alerts(RECORD, 2, None);
    hears(&chain, another()).unwrap();
    assert!(sent().is_empty());
    assert_eq!(dropped(), [[9]]);
}

#[test]
fn a_phone_whose_key_nothing_seals_to_holds_up_no_notice_after_it() {
    let chain = started();
    phone(0, 1);
    alerts(RECORD, 1, None);
    hears(&chain, another()).unwrap();
    assert!(sent().is_empty());
    hears(&chain, changed(ENROLLED, enrolls(phone(1, 2)))).unwrap();
    alerts(RECORD, 2, None);
    hears(&chain, another()).unwrap();
    assert_eq!(sent(), [(1, 2, What::Notice)]);
}
