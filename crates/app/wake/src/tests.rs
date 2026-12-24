//! The program on a MockChain with identity, attribution, the scheduler, awaits, valset, egress,
//! access, files and subscriptions seated, and stand-ins for forge and the programs role: each kind of wake is
//! armed, heard and told once to its account through attribution, and each callback is its sender's.
use ::program::{
    BlobId, Error, ExecCtx, HashKind, MockChain, MockHost, Origin, Principal, Program, QueryCtx,
    Scheme, code, invalid, not_found,
};
use borsh::{BorshDeserialize, BorshSerialize};
use egress_contract::{Event, Op as Egress, RequestRow};
use programs_contract::Entry;
use store::Item;
use valset::{Genesis, Member, Valset};

use crate::state::{ENTRIES, SCHEDULED};
use crate::*;

const NODE: [u8; 32] = [1; 32];
const ADA: &[u8] = b"ada-key";
const BO: &[u8] = b"bo-key";
const POD: &str = "duckpond-7";

const REPOS: Item<Vec<String>> = Item::new("repos");
const CHANGES: Item<Vec<(String, u64, bool, forge::Revision)>> = Item::new("changes");
const LEFT: Item<forge::MergeLeft> = Item::new("left");
type Reported = (String, String, forge::CommitStatus);
const STATUSES: Item<Vec<Reported>> = Item::new("statuses");
const HEADS: Item<Vec<(String, forge::RefName)>> = Item::new("heads");
const REVIEWS: Item<Vec<forge::Review>> = Item::new("reviews");
const RUNNING: Item<Vec<Entry>> = Item::new("running");
const PLANNED: Item<Vec<programs::Pending>> = Item::new("planned");
const WAITS: Item<Vec<String>> = Item::new("waits");
const RENAMED: Item<Vec<(String, String)>> = Item::new("renamed");
const CHAT_NOW: &str = "ducktape-industries/chat";

struct ForgeStand;

impl Program for ForgeStand {
    const NAME: &'static str = forge::PROGRAM;
    type Op = forge::Op;
    type Query = forge::Query;
    type Reply = forge::Reply;

    fn execute(ctx: &ExecCtx, op: forge::Op) -> Result<(), Error> {
        match op {
            forge::Op::Create { repo, .. } => {
                let mut repos = REPOS.get(ctx)?.unwrap_or_default();
                repos.push(repo);
                REPOS.put(ctx, &repos);
            }
            forge::Op::ChangeOpen { repo, from, .. } => {
                let mut changes = CHANGES.get(ctx)?.unwrap_or_default();
                let n = changes.iter().filter(|change| change.0 == repo).count() as u64 + 1;
                changes.push((repo, n, false, from));
                CHANGES.put(ctx, &changes);
            }
            forge::Op::ChangeClose { repo, n } => {
                let mut changes = CHANGES.get(ctx)?.unwrap_or_default();
                for change in changes.iter_mut().filter(|c| c.0 == repo && c.1 == n) {
                    change.2 = true;
                }
                CHANGES.put(ctx, &changes);
            }
            forge::Op::MergeLeave { .. } => {
                let left = forge::MergeLeft {
                    into: b"refs/heads/main".to_vec(),
                    reason: "it conflicts with main".into(),
                    height: ctx.env().height,
                };
                LEFT.put(ctx, &left);
            }
            forge::Op::Status {
                repo,
                commit,
                context,
                state,
                url,
            } => {
                let mut statuses = STATUSES.get(ctx)?.unwrap_or_default();
                statuses.retain(|(at, of, kept)| {
                    let same = *at == repo && *of == commit && kept.context == context;
                    !same
                });
                let status = forge::CommitStatus {
                    reporter: Principal::Root,
                    context,
                    state,
                    url,
                    height: ctx.env().height,
                };
                statuses.push((repo, commit, status));
                STATUSES.put(ctx, &statuses);
            }
            forge::Op::Merge {
                repo, into, result, ..
            } => {
                let name = String::from_utf8(into).unwrap();
                let mut heads = HEADS.get(ctx)?.unwrap_or_default();
                heads.retain(|(at, head)| (at, &head.name) != (&repo, &name));
                let head = forge::RefName {
                    name,
                    target: result,
                };
                heads.push((repo, head));
                HEADS.put(ctx, &heads);
            }
            forge::Op::ReviewSubmit { review, .. } => {
                let mut reviews = REVIEWS.get(ctx)?.unwrap_or_default();
                reviews.push(forge::Review {
                    id: reviews.len() as u64 + 1,
                    author: Principal::Account(ctx.sender_account()?),
                    height: ctx.env().height,
                    time: 0,
                    draft: review,
                });
                REVIEWS.put(ctx, &reviews);
            }
            _ => return Err(invalid("the forge stand-in opens and closes changes")),
        }
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: forge::Query) -> Result<forge::Reply, Error> {
        let height = ctx.env().height;
        match query {
            forge::Query::Repo { repo } => {
                let known = REPOS.get(ctx)?.unwrap_or_default().contains(&repo);
                if !known {
                    return Err(not_found(format!("no repository {repo}")));
                }
                let info = forge::RepoInfo {
                    name: repo,
                    repo: forge::Repo {
                        hash: HashKind::Sha1,
                        owner: Principal::Root,
                        settings: forge::Settings::default(),
                        refs_count: 0,
                        last_activity: 0,
                    },
                };
                Ok(forge::Reply::Repo {
                    height,
                    repo: info,
                    bounds: bounds(),
                })
            }
            forge::Query::Change { repo, n, .. } => {
                let changes = CHANGES.get(ctx)?.unwrap_or_default();
                let Some((_, _, closed, from)) = changes.iter().find(|c| c.0 == repo && c.1 == n)
                else {
                    return Err(not_found(format!("no change {n} in {repo}")));
                };
                let state = match closed {
                    true => forge::ChangeState::Closed,
                    false => forge::ChangeState::Open,
                };
                let source_head = match from {
                    forge::Revision::Ref(name) => HEADS
                        .get(ctx)?
                        .unwrap_or_default()
                        .into_iter()
                        .find(|(at, head)| *at == repo && head.name.as_bytes() == name)
                        .map(|(_, head)| head.target),
                    forge::Revision::Oid(oid) => Some(oid.clone()),
                };
                let reviews = REVIEWS.get(ctx)?.unwrap_or_default();
                let mut change = change_row(n, state, from.clone());
                change.review_count = reviews.len() as u64;
                Ok(forge::Reply::Change {
                    height,
                    change,
                    source_head,
                    target_head: None,
                    reviews: PageResponse {
                        height,
                        items: reviews,
                        next: None,
                    },
                })
            }
            forge::Query::Review { id, .. } => {
                let reviews = REVIEWS.get(ctx)?.unwrap_or_default();
                match reviews.into_iter().find(|review| review.id == id) {
                    Some(review) => Ok(forge::Reply::Review { height, review }),
                    None => Err(not_found(format!("no review {id}"))),
                }
            }
            forge::Query::RefNames { repo, prefix, .. } => {
                let items = HEADS
                    .get(ctx)?
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|(at, head)| *at == repo && head.name.starts_with(&prefix))
                    .map(|(_, head)| head)
                    .collect();
                Ok(forge::Reply::RefNames {
                    height,
                    page: PageResponse {
                        height,
                        items,
                        next: None,
                    },
                })
            }
            forge::Query::MergeLeft { .. } => Ok(forge::Reply::MergeLeft {
                height,
                left: LEFT.get(ctx)?,
            }),
            forge::Query::Statuses { repo, commit, .. } => {
                let items = STATUSES
                    .get(ctx)?
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|(at, of, _)| *at == repo && *of == commit)
                    .map(|(_, _, status)| status)
                    .collect();
                Ok(forge::Reply::Statuses {
                    height,
                    page: PageResponse {
                        height,
                        items,
                        next: None,
                    },
                })
            }
            _ => Err(invalid(
                "the forge stand-in answers repositories, changes and statuses",
            )),
        }
    }
}

fn bounds() -> forge::Bounds {
    forge::Bounds {
        max_objects: 10_000,
        max_delta_depth: 64,
        max_object_size: 1 << 20,
        push_walk: 1000,
        fetch_walk: 1000,
        merge_cost: 100_000,
        page_size: 128,
        log_walk: 1000,
        tree_walk: 256,
        diff_bytes: 4 << 20,
        blob_bytes: 1 << 20,
        record_bytes: 64 << 10,
    }
}

fn change_row(n: u64, state: forge::ChangeState, from: forge::Revision) -> forge::Change {
    forge::Change {
        n,
        from,
        into: b"refs/heads/main".to_vec(),
        title: "dev".into(),
        body: String::new(),
        author: Principal::Root,
        state,
        reviewers: Vec::new(),
        created_height: 0,
        updated_height: 0,
        created_time: 0,
        updated_time: 0,
        review_count: 0,
        comment_count: 0,
        verdicts: forge::ReviewCounts::default(),
        merge_oid: None,
        closed_by: None,
        merged_by: None,
        merged_heads: None,
    }
}

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Plan {
    Running(Vec<Entry>),
    Scheduled(Vec<programs::Pending>),
    Renamed(Vec<(String, String)>),
    Waits(Vec<String>),
    Ends(programs::ChangeEnded),
}

fn ends(ctx: &ExecCtx, ended: programs::ChangeEnded) -> Result<(), Error> {
    let of = |pending: &programs::Pending| {
        pending.height == ended.height && pending.change.program() == ended.program
    };
    let (gone, planned): (Vec<_>, Vec<_>) = (PLANNED.get(ctx)?.unwrap_or_default())
        .into_iter()
        .partition(of);
    PLANNED.put(ctx, &planned);
    let change = &gone.first().expect("it ends a change that waits").change;
    let mut running = RUNNING.get(ctx)?.unwrap_or_default();
    match (&ended.unlanded, change) {
        (None, programs::Change::Set(set)) => {
            running.retain(|entry| entry.program != ended.program);
            running.push(set.clone());
        }
        (None, programs::Change::Rename { from, to }) => {
            for entry in running.iter_mut().filter(|entry| entry.program == *from) {
                entry.program = to.clone();
            }
            let mut renamed = RENAMED.get(ctx)?.unwrap_or_default();
            renamed.push((from.clone(), to.clone()));
            RENAMED.put(ctx, &renamed);
        }
        _ => {}
    }
    RUNNING.put(ctx, &running);
    let Some(seat) = subscriptions_contract::seated(ctx.env()) else {
        return Ok(());
    };
    let names = std::iter::once(change.program()).chain(change.lands());
    let names: std::collections::BTreeSet<&str> = names.collect();
    let announced = subscriptions_contract::Announced {
        addresses: names.into_iter().map(program_at).collect(),
        kind: programs::ENDED_KIND.into(),
        by: None,
        text: String::new(),
        settles: true,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: abi::encode(&ended),
    };
    let announce = subscriptions_contract::Op::Announce(announced);
    ctx.emit(seat, &announce, ::program::Reply::Wanted);
    Ok(())
}

struct ProgramsStand;

impl Program for ProgramsStand {
    const NAME: &'static str = programs::PROGRAM;
    type Op = Plan;
    type Query = programs::Query;
    type Reply = programs::Reply;

    fn execute(ctx: &ExecCtx, op: Plan) -> Result<(), Error> {
        match op {
            Plan::Running(entries) => RUNNING.put(ctx, &entries),
            Plan::Scheduled(pending) => PLANNED.put(ctx, &pending),
            Plan::Renamed(renames) => RENAMED.put(ctx, &renames),
            Plan::Waits(waits) => WAITS.put(ctx, &waits),
            Plan::Ends(ended) => ends(ctx, ended)?,
        }
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: programs::Query) -> Result<programs::Reply, Error> {
        let height = ctx.env().height;
        let mut planned = PLANNED.get(ctx)?.unwrap_or_default();
        planned.sort_by_key(|pending| pending.height);
        let waits = WAITS.get(ctx)?.unwrap_or_default();
        let to_land = |pending: &programs::Pending| {
            pending.height > height || waits.iter().any(|name| name == pending.change.program())
        };
        match query {
            programs::Query::Standing { names, .. } => {
                let standing = names.into_iter().map(|name| {
                    let moves_it = |pending: &&programs::Pending| {
                        let changed = pending.change.names();
                        to_land(pending) && changed.contains(&name)
                    };
                    let waits = planned.iter().filter(moves_it).cloned().collect();
                    programs::Standing {
                        names: vec![name],
                        program: None,
                        view: None,
                        waits,
                    }
                });
                Ok(programs::Reply::Standing(standing.collect()))
            }
            programs::Query::Program(asked) => {
                let renames = RENAMED.get(ctx)?.unwrap_or_default();
                let renamed = renames.into_iter().find(|(from, _)| *from == asked);
                let program = renamed.map_or(asked, |(_, to)| to);
                let mut entry = RUNNING
                    .get(ctx)?
                    .unwrap_or_default()
                    .into_iter()
                    .find(|entry| entry.program == program);
                for pending in planned.iter().filter(|pending| !to_land(pending)) {
                    match &pending.change {
                        programs::Change::Set(set) if set.program == program => {
                            entry = Some(set.clone())
                        }
                        programs::Change::Remove(gone) if *gone == program => entry = None,
                        _ => {}
                    }
                }
                Ok(programs::Reply::Program { height, entry })
            }
            _ => Err(invalid(
                "the programs stand-in answers Standing and Program",
            )),
        }
    }
}

const REFUSES: &str = "acme/refuses";
const MISSES: &str = "acme/misses";

struct RoleStand<const TAKES: bool>;

impl<const TAKES: bool> Program for RoleStand<TAKES> {
    const NAME: &'static str = "acme/role";
    type Op = subscriptions_contract::Op;
    type Query = subscriptions_contract::Query;
    type Reply = subscriptions_contract::Reply;

    fn execute(ctx: &ExecCtx, op: subscriptions_contract::Op) -> Result<(), Error> {
        let subscriptions_contract::Op::Subscribe { address, .. } = op else {
            return Ok(());
        };
        if programs::name_at(&address).is_none() {
            return Ok(());
        }
        if !TAKES {
            return Err(invalid("it takes no subscriber"));
        }
        let ended = programs::ChangeEnded {
            height: 8,
            program: "fresh".into(),
            unlanded: None,
        };
        let ends = Plan::Ends(ended);
        ctx.emit(programs::PROGRAM, &ends, ::program::Reply::None);
        Ok(())
    }

    fn query(
        _: &QueryCtx,
        _: subscriptions_contract::Query,
    ) -> Result<subscriptions_contract::Reply, Error> {
        Err(invalid("the stand-in for the role answers nothing"))
    }
}

struct World {
    chain: MockChain,
    height: u64,
    time: u64,
    ada: AccountNumber,
    bo: AccountNumber,
}

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn world() -> World {
    world_told_by(Some(subscriptions::PROGRAM))
}

fn world_told_by(seat: Option<&str>) -> World {
    let roles = MockHost::roles_with(notifications_contract::ROLE, attribution::PROGRAM);
    let roles = match seat {
        Some(seat) => MockHost::roles_and(roles, subscriptions_contract::ROLE, seat),
        None => roles,
    };
    let mut chain = MockChain::founded(roles);
    chain.seat::<RoleStand<false>>(REFUSES);
    chain.seat::<RoleStand<true>>(MISSES);
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<Valset>("valset");
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<::scheduler::Scheduler>(::scheduler::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat_awaiting::<egress::Egress>(egress::PROGRAM);
    chain.seat::<attribution::Attribution>(attribution::PROGRAM);
    chain.seat::<files::Files>(files::PROGRAM);
    chain.seat::<chat::Chat>(chat::PROGRAM);
    chain.seat::<conversations::Conversations>(conversations::PROGRAM);
    chain.seat::<ForgeStand>(forge::PROGRAM);
    chain.seat::<ProgramsStand>(programs::PROGRAM);
    chain.seat::<subscriptions::Subscriptions>(subscriptions::PROGRAM);
    chain.seat_awaiting::<Wake>(PROGRAM);
    let genesis = Genesis {
        validators: vec![Member {
            key: NODE.to_vec(),
            address: None,
            halo: "node.example.org:9100".into(),
        }],
        member_cap: 8,
        queries: valset_contract::QueryPolicy::Signed,
    };
    chain.init("valset", &genesis).unwrap();
    let person = |key: &[u8], name: &str| {
        let create = identity::Op::Create {
            name: name.into(),
            scheme: Scheme::Ed25519,
        };
        let made = chain
            .submit(signed(key), identity::PROGRAM, &create)
            .unwrap();
        abi::decode::<AccountNumber>(&made).unwrap()
    };
    let ada = person(ADA, "Ada");
    let bo = person(BO, "Bo");
    for program in [PROGRAM, chat::PROGRAM, conversations::PROGRAM, "access"] {
        let register = abi::kernel::identity::Ask::RegisterProgram {
            program: program.into(),
        };
        chain
            .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
            .unwrap();
    }
    let register = Egress::Register {
        service: "pods".into(),
    };
    let assign = Egress::Assign {
        service: "pods".into(),
        nodes: vec![NODE.to_vec()],
    };
    for op in [register, assign] {
        chain.submit(signed(ADA), egress::PROGRAM, &op).unwrap();
    }
    chain
        .submit(signed(ADA), chat::PROGRAM, &chat::Op::Discuss)
        .unwrap();
    let general = chat::Op::CreateChannel {
        channel_id: "general".into(),
        name: "general".into(),
        post_policy: chat::PostPolicy::Open,
    };
    chain.submit(signed(ADA), chat::PROGRAM, &general).unwrap();
    chain.at(2, 1_000);
    World {
        chain,
        height: 2,
        time: 1_000,
        ada,
        bo,
    }
}

impl World {
    fn after(&mut self, ms: u64) {
        self.height += 1;
        self.time += ms;
        self.chain.at(self.height, self.time);
    }

    fn to(&mut self, height: u64) {
        while self.height < height {
            self.after(1_000);
        }
    }

    fn act(&self, key: &[u8], op: &Op) -> Result<Vec<u8>, Error> {
        self.chain.submit(signed(key), PROGRAM, op)
    }

    fn wake_on(&self, key: &[u8], event: WaitFor) -> Result<u64, Error> {
        let made = self.act(key, &Op::WakeOn { event })?;
        Ok(abi::decode(&made).unwrap())
    }

    fn wake_marked(&self, key: &[u8], event: WaitFor) -> Result<u64, Error> {
        let op = Op::WakeMarked {
            listener: None,
            mark: Some(b"asked how it ended".to_vec()),
            event,
            seen: None,
        };
        Ok(abi::decode(&self.act(key, &op)?).unwrap())
    }

    fn lose_entry(&self, id: u64) {
        let host = self.chain.host(PROGRAM);
        let read = host.query(MockHost::env(PROGRAM));
        let entry = SCHEDULED.get(&read, &id).unwrap().expect("a booked wake");
        host.borrow_mut().state.remove(&ENTRIES.key(&entry));
    }

    fn overdue(&self, blocks: u64, page: PageRequest) -> PageResponse<WakeRow> {
        let asked = Query::Overdue { blocks, page };
        let Reply::Overdue(page) = self.chain.query(PROGRAM, &asked).unwrap() else {
            panic!("Overdue answers Overdue");
        };
        page
    }

    fn overdue_ids(&self, blocks: u64) -> Vec<u64> {
        let page = self.overdue(blocks, PageRequest::every());
        page.items.into_iter().map(|row| row.id).collect()
    }

    fn row(&self, id: u64) -> Option<WakeRow> {
        let Reply::Wake(row) = self.chain.query(PROGRAM, &Query::Wake { id }).unwrap() else {
            panic!("Wake answers Wake");
        };
        row
    }

    fn ending(&self, id: u64) -> Ending {
        let Reply::Alarm(alarm) = self.chain.query(PROGRAM, &Query::Alarm { id }).unwrap() else {
            panic!("Alarm answers Alarm");
        };
        let alarm = alarm.expect("the wake is kept").read().expect("an alarm");
        assert_eq!(alarm.id, id);
        alarm
            .ended
            .expect("the wake is over")
            .read()
            .expect("an ending")
    }

    fn told(&self, account: AccountNumber) -> Vec<String> {
        let asked = attribution::Query::ChangesTo {
            recipient: account,
            page: PageRequest::every(),
        };
        let attribution::Reply::Changes(page) =
            self.chain.query(attribution::PROGRAM, &asked).unwrap()
        else {
            panic!("ChangesTo answers Changes");
        };
        page.items
            .into_iter()
            .filter(|change| change.source.program == PROGRAM)
            .map(|change| String::from_utf8(change.detail).unwrap())
            .collect()
    }

    fn forge_op(&self, op: &forge::Op) {
        self.chain.submit(signed(ADA), forge::PROGRAM, op).unwrap();
    }

    fn announce(&self, by: &str, address: String, kind: &str, event: Vec<u8>) {
        let announced = subscriptions_contract::Announced {
            addresses: vec![address],
            kind: kind.into(),
            by: None,
            text: String::new(),
            settles: true,
            asks: false,
            closed: false,
            related: Vec::new(),
            event,
        };
        let op = subscriptions_contract::Op::Announce(announced);
        self.chain
            .submit(Origin::Program(by.into()), subscriptions::PROGRAM, &op)
            .unwrap();
    }

    fn forged(&self, event: forge::Watched) {
        let at = ducklink::path(forge::PROGRAM, &["notes"]).unwrap();
        self.announce(forge::PROGRAM, at, "moved", abi::encode(&event));
    }

    fn hears(&self, address: &str) -> bool {
        let asked = subscriptions_contract::Query::Subscribers {
            address: address.into(),
            page: PageRequest::every(),
        };
        let subscriptions_contract::Reply::Subscribers(page) =
            self.chain.query(subscriptions::PROGRAM, &asked).unwrap()
        else {
            panic!("Subscribers answers a page");
        };
        let wake: ProgramId = PROGRAM.into();
        page.items.contains(&wake)
    }

    fn commit(&self, key: &[u8], path: &str, text: &str) -> BlobId {
        let base = match self
            .chain
            .query(files::PROGRAM, &files::Query::Head)
            .unwrap()
        {
            files::Reply::Head(head) => head.map(|row| row.id),
            other => panic!("{other:?}"),
        };
        let chunk = self
            .chain
            .put_blob(files::CHUNK, text.as_bytes().to_vec())
            .unwrap();
        let commit = files::Op::Commit {
            base,
            message: "configure".into(),
            changes: vec![files::Change::Put {
                path: path.into(),
                exec: false,
                meta: Default::default(),
                content: files::Content::Chunks {
                    size: text.len() as u64,
                    chunks: vec![chunk],
                },
            }],
        };
        let made = self
            .chain
            .submit(signed(key), files::PROGRAM, &commit)
            .unwrap();
        abi::decode(&made).unwrap()
    }

    fn change(&self, key: &[u8], changes: Vec<files::Change>) -> BlobId {
        let base = match self
            .chain
            .query(files::PROGRAM, &files::Query::Head)
            .unwrap()
        {
            files::Reply::Head(head) => head.map(|row| row.id),
            other => panic!("{other:?}"),
        };
        let commit = files::Op::Commit {
            base,
            message: "tidy".into(),
            changes,
        };
        let made = self
            .chain
            .submit(signed(key), files::PROGRAM, &commit)
            .unwrap();
        abi::decode(&made).unwrap()
    }

    fn plan(&self, plan: Plan) {
        self.chain
            .submit(Origin::Root, programs::PROGRAM, &plan)
            .unwrap();
    }

    fn open(&self) -> Vec<RequestRow> {
        let asked = egress::Query::Assigned {
            key: NODE.to_vec(),
            page: store::PageRequest::every(),
        };
        let egress::Reply::Assigned(rows) = self.chain.query(egress::PROGRAM, &asked).unwrap()
        else {
            panic!("Assigned answers a page");
        };
        rows.items
    }
}

fn forge_root() -> String {
    ducklink::path(forge::PROGRAM, &[]).unwrap()
}

fn program_at(name: &str) -> String {
    programs::address_of(programs::PROGRAM, name).unwrap()
}

fn files_root() -> String {
    ducklink::path(files::PROGRAM, &[]).unwrap()
}

fn place_at(chat: &str, thread: Option<u64>) -> String {
    let room = conversations::Resource::new(chat, chat::ROOM, "general");
    let tail = conversations::link::path(&conversations::Address::of(room), thread);
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    ducklink::path(conversations::PROGRAM, &tail).unwrap()
}

fn activity(address: String, kind: &str, event: Vec<u8>) -> subscriptions_contract::Announcement {
    subscriptions_contract::Announcement {
        n: 1,
        addresses: vec![address],
        kind: kind.into(),
        by: None,
        height: 1,
        text: String::new(),
        settles: true,
        asks: false,
        closed: false,
        related: Vec::new(),
        event,
    }
}

fn entry(program: &str, code: u8) -> Entry {
    Entry {
        program: program.into(),
        code: BlobId::Sha256([code; 32]),
        params: Vec::new(),
    }
}

fn set_at(height: u64, set: Entry) -> programs::Pending {
    programs::Pending {
        height,
        change: programs::Change::Set(set),
        by: None,
    }
}

#[test]
fn a_height_wake_is_told_once_at_its_block_through_attribution() {
    let mut world = world();
    let id = world.wake_on(ADA, WaitFor::Height { height: 5 }).unwrap();
    world.to(5);
    assert!(world.told(world.ada).is_empty(), "block 5 has not ended");
    world.to(6);
    assert_eq!(world.told(world.ada), ["Wake 1 is over: block 5 has come."]);
    let asked = attribution::Query::ChangesTo {
        recipient: world.ada,
        page: PageRequest::every(),
    };
    let attribution::Reply::Changes(page) =
        world.chain.query(attribution::PROGRAM, &asked).unwrap()
    else {
        panic!("ChangesTo answers Changes");
    };
    let [change] = page.items.try_into().expect("one change");
    let object = attribution::Object::new(KIND, id.to_string()).unwrap();
    assert_eq!(change.source.object, object);
    assert_eq!(change.reason, attribution::Reason::Result);
    assert_eq!(change.actor, attribution::Actor::Program(PROGRAM.into()));
    assert_eq!(world.row(id), None, "once told, nothing keeps it");
    world.to(9);
    assert_eq!(world.told(world.ada).len(), 1, "it is told once");
    assert!(world.told(world.bo).is_empty());
}

#[test]
fn overdue_answers_the_open_height_wakes_more_than_blocks_past_their_block() {
    let mut world = world();
    let lost = world.wake_on(ADA, WaitFor::Height { height: 5 }).unwrap();
    let told = world.wake_on(BO, WaitFor::Height { height: 5 }).unwrap();
    let later = world.wake_on(BO, WaitFor::Height { height: 12 }).unwrap();
    world.lose_entry(lost);
    world.lose_entry(later);
    world.to(5);
    assert!(world.overdue_ids(0).is_empty(), "block 5 is not past at 5");
    world.to(9);
    assert_eq!(world.row(told), None);
    assert_eq!(world.overdue_ids(3), [lost]);
    assert!(
        world.overdue_ids(4).is_empty(),
        "block 5 is 4 blocks before 9, not more"
    );
    world.to(14);
    assert_eq!(world.overdue_ids(0), [lost, later]);
}

#[test]
fn an_overdue_page_looks_at_limit_booked_wakes_and_goes_on_from_next() {
    let mut world = world();
    let first = world.wake_on(ADA, WaitFor::Height { height: 4 }).unwrap();
    world.wake_on(ADA, WaitFor::Height { height: 30 }).unwrap();
    let third = world.wake_on(BO, WaitFor::Height { height: 4 }).unwrap();
    world.lose_entry(first);
    world.lose_entry(third);
    world.to(8);
    let (mut seen, mut after, mut pages) = (Vec::new(), None, 0);
    loop {
        let page = world.overdue(
            0,
            PageRequest {
                after,
                limit: Some(1),
            },
        );
        assert!(page.items.len() <= 1);
        seen.extend(page.items.iter().map(|row| row.id));
        pages += 1;
        after = page.next;
        if after.is_none() {
            break;
        }
    }
    assert_eq!(seen, [first, third]);
    assert!(
        pages >= 3,
        "the wake booked for block 30 takes a page of its own"
    );
}

#[test]
fn a_wake_whose_entry_already_ran_cancels_cleanly() {
    let mut world = world();
    let id = world.wake_on(ADA, WaitFor::Height { height: 5 }).unwrap();
    world.lose_entry(id);
    world.to(8);
    assert!(world.row(id).unwrap().ended.is_none(), "its Due was lost");
    world.act(ADA, &Op::Cancel { id }).unwrap();
    assert_eq!(world.row(id), None, "a cancelled wake is gone");
    assert!(world.overdue_ids(0).is_empty());
}

#[test]
fn only_its_account_cancels_a_wake_and_a_cancelled_height_ends_nothing() {
    let mut world = world();
    let id = world.wake_on(ADA, WaitFor::Height { height: 6 }).unwrap();
    let theirs = world.act(BO, &Op::Cancel { id }).unwrap_err();
    assert_eq!(theirs.code, code::UNAUTHORIZED);
    world.act(ADA, &Op::Cancel { id }).unwrap();
    assert_eq!(world.row(id), None, "a cancelled wake is gone");
    world.to(9);
    assert_eq!(
        world.told(world.ada),
        [format!("Wake {id} was cancelled.")],
        "told it is gone, never that it ended"
    );
    let gone = world.act(ADA, &Op::Cancel { id }).unwrap_err();
    assert_eq!(gone.code, code::NOT_FOUND);
    let asked = Query::Wakes {
        account: world.ada,
        page: PageRequest::every(),
    };
    let Reply::Wakes(page) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Wakes answers Wakes");
    };
    assert!(page.items.is_empty());
}

#[test]
fn a_chat_wake_is_refused_saying_attribution_already_tells_it() {
    let world = world();
    let message = WaitFor::Message {
        channel: "general".into(),
        from: None,
        mentions_me: false,
    };
    let refused = world.wake_on(ADA, message).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(
        refused.message.contains("attribution already tells"),
        "{refused:?}"
    );
}

#[test]
fn each_callback_is_refused_from_anyone_but_its_sender() {
    let world = world();
    let commit = world.commit(ADA, "/shared/a.md", "a");
    let files::Reply::Head(Some(row)) = world
        .chain
        .query(files::PROGRAM, &files::Query::Head)
        .unwrap()
    else {
        panic!("files holds a head");
    };
    assert_eq!(row.id, commit);
    let event = Event {
        id: 1,
        seq: 0,
        data: b"event: ended\ndata: {}".to_vec(),
    };
    let merged = forge::Watched::Merged {
        repo: "notes".into(),
        n: 1,
        oid: "abc123".into(),
        by: Principal::Account(world.ada),
    };
    let firing = Firing {
        key: Key::Path {
            path: "/shared/a.md".into(),
        },
        fired: Fired::Filed(row.clone()),
        lo: 0,
        hi: 9,
    };
    let cleared = conversations::PlaceEvent::Cleared {
        root_key: chat::room("general").key(),
        thread: None,
    };
    let at = place_at(chat::PROGRAM, None);
    let heard = activity(at, conversations::CLEARED_KIND, abi::encode(&cleared));
    let ops = [
        Op::Due,
        Op::PodEvent { id: 1, event },
        Op::Forged(merged),
        Op::Filed(row),
        Op::Fan { firing },
        Op::Placed(cleared),
        Op::Announced(heard),
    ];
    for op in &ops {
        let refused = world.act(ADA, op).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED, "{op:?}");
    }
    let senders = [forge::PROGRAM, files::PROGRAM, conversations::PROGRAM];
    for (sender, op) in senders.into_iter().zip([&ops[2], &ops[3], &ops[5]]) {
        let by = Origin::Program(sender.into());
        let refused = world.chain.submit(by, PROGRAM, op).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED, "{op:?}");
    }
    for op in [&ops[0], &ops[4]] {
        let unscheduled = world
            .chain
            .submit(Origin::Program(PROGRAM.into()), PROGRAM, op)
            .unwrap_err();
        assert_eq!(unscheduled.code, code::UNAUTHORIZED, "{op:?}");
    }
}

#[test]
fn a_file_wake_is_told_on_a_commit_to_its_path_and_files_is_heard_only_while_one_is_open() {
    let mut world = world();
    world.commit(ADA, "/shared/tools/warm-pod", "duckpond-1\n");
    assert!(!world.hears(&files_root()));
    let file = WaitFor::File {
        path: "/shared/tools/warm-pod".into(),
    };
    let id = world.wake_on(ADA, file).unwrap();
    assert!(
        world.hears(&files_root()),
        "files is heard while a file wake is open"
    );
    world.after(1_000);
    world.commit(BO, "/shared/tools/other", "x");
    assert!(
        world.told(world.ada).is_empty(),
        "a commit elsewhere tells nothing"
    );
    let snapshot = world.commit(BO, "/shared/tools/warm-pod", "duckpond-2\n");
    let words = format!(
        "Wake {id} is over: /shared/tools/warm-pod changed in files snapshot {} by account {} (\"configure\").",
        abi::hex(snapshot.digest()),
        world.bo
    );
    assert_eq!(world.told(world.ada), [words]);
    assert!(
        !world.hears(&files_root()),
        "the last file wake over, files is heard no more"
    );
    world.commit(BO, "/shared/tools/warm-pod", "duckpond-3\n");
    assert_eq!(world.told(world.ada).len(), 1);
}

#[test]
fn a_file_wake_is_told_when_a_folder_above_its_path_is_removed_or_moved() {
    let mut world = world();
    world.commit(ADA, "/shared/tree/leaf", "x");
    world.commit(ADA, "/shared/kept/leaf", "y");
    let file = |path: &str| WaitFor::File { path: path.into() };
    let gone = world.wake_on(ADA, file("/shared/tree/leaf")).unwrap();
    let moved = world.wake_on(ADA, file("/shared/kept/leaf")).unwrap();
    let landed = world.wake_on(ADA, file("/shared/there/leaf")).unwrap();
    world.after(1_000);
    let removed = world.change(
        BO,
        vec![files::Change::Remove {
            path: "/shared/tree".into(),
        }],
    );
    world.after(1_000);
    let shifted = world.change(
        BO,
        vec![files::Change::Move {
            from: "/shared/kept".into(),
            to: "/shared/there".into(),
        }],
    );
    world.after(1_000);
    let says = |id: u64, path: &str, how: &str, snapshot: BlobId| {
        format!(
            "Wake {id} is over: {path} {how} in files snapshot {} by account {} (\"tidy\").",
            abi::hex(snapshot.digest()),
            world.bo
        )
    };
    let mut told = world.told(world.ada);
    told.sort();
    let mut expected = vec![
        says(gone, "/shared/tree/leaf", "was removed", removed),
        says(moved, "/shared/kept/leaf", "was removed", shifted),
        says(landed, "/shared/there/leaf", "was made", shifted),
    ];
    expected.sort();
    assert_eq!(told, expected);
}

#[test]
fn a_file_wake_stays_open_through_a_rewrite_of_the_same_bytes() {
    let mut world = world();
    world.commit(ADA, "/shared/a", "x");
    let file = WaitFor::File {
        path: "/shared/a".into(),
    };
    let id = world.wake_on(ADA, file).unwrap();
    world.after(1_000);
    world.commit(BO, "/shared/a", "x");
    world.after(1_000);
    assert!(
        world.told(world.ada).is_empty(),
        "the same bytes change nothing"
    );
    assert_eq!(world.row(id).unwrap().ended, None);
    world.commit(BO, "/shared/a", "y");
    world.after(1_000);
    assert_eq!(world.told(world.ada).len(), 1);
}

#[test]
fn a_ref_wake_is_told_when_its_ref_moves_and_forge_is_heard_only_while_one_is_open() {
    let world = world();
    let create = forge::Op::Create {
        repo: "notes".into(),
        hash: HashKind::Sha1,
    };
    world.forge_op(&create);
    let main = WaitFor::Ref {
        repo: "notes".into(),
        reference: "main".into(),
    };
    let id = world.wake_on(ADA, main).unwrap();
    assert!(world.hears(&forge_root()));
    let moved = |reference: &str| forge::Watched::Moved {
        repo: "notes".into(),
        reference: reference.as_bytes().to_vec(),
        old: Some("a1".into()),
        new: Some("b2".into()),
        by: Some(Principal::Account(world.bo)),
    };
    world.forged(moved("refs/heads/dev"));
    assert!(
        world.told(world.ada).is_empty(),
        "another ref tells nothing"
    );
    world.forged(moved("refs/heads/main"));
    let words = format!(
        "Wake {id} is over: refs/heads/main in notes moved from a1 to b2 by account {}.",
        world.bo
    );
    assert_eq!(world.told(world.ada), [words]);
    assert!(
        !world.hears(&forge_root()),
        "the last forge wake over, forge is heard no more"
    );
    let unknown = WaitFor::Ref {
        repo: "nowhere".into(),
        reference: "main".into(),
    };
    let refused = world.wake_on(ADA, unknown).unwrap_err();
    assert_eq!(refused.code, code::NOT_FOUND);
}

#[test]
fn change_wakes_are_told_with_harness_words_and_a_settled_wake_says_how_it_cannot_end() {
    let mut world = world();
    let create = forge::Op::Create {
        repo: "notes".into(),
        hash: HashKind::Sha1,
    };
    world.forge_op(&create);
    for branch in ["dev", "topic"] {
        let open = forge::Op::ChangeOpen {
            repo: "notes".into(),
            from: forge::Revision::Ref(format!("refs/heads/{branch}").into_bytes()),
            into: b"refs/heads/main".to_vec(),
            title: "dev".into(),
            body: String::new(),
            reviewers: Vec::new(),
        };
        world.forge_op(&open);
    }
    let change = |n| WaitFor::Change {
        repo: "notes".into(),
        n,
    };
    let source = world.wake_on(ADA, change(1)).unwrap();
    let merged = world.wake_on(ADA, change(2)).unwrap();
    let settled = WaitFor::Settled {
        repo: "notes".into(),
        n: 2,
        until: Until::Closed,
    };
    let not_closed = world.wake_on(BO, settled).unwrap();
    let pushed = forge::Watched::Moved {
        repo: "notes".into(),
        reference: b"refs/heads/dev".to_vec(),
        old: Some("a1".into()),
        new: Some("b2".into()),
        by: Some(Principal::Account(world.bo)),
    };
    world.forged(pushed);
    let merge = forge::Watched::Merged {
        repo: "notes".into(),
        n: 2,
        oid: "abc123".into(),
        by: Principal::Account(world.ada),
    };
    world.forged(merge);
    world.after(1_000);
    world.after(0);
    let (ada, bo) = (world.ada, world.bo);
    let told = [
        format!(
            "Wake {source} is over: change 1 in notes: its source refs/heads/dev moved from a1 to b2 by account {bo}."
        ),
        format!("Wake {merged} is over: change 2 in notes was merged by account {ada} as abc123."),
    ];
    assert_eq!(world.told(ada), told);
    let settled = format!(
        "Wake {not_closed} is over: change 2 in notes was merged by account {ada} as abc123, so it will not be closed."
    );
    assert_eq!(world.told(bo), [settled]);
    let close = forge::Op::ChangeClose {
        repo: "notes".into(),
        n: 1,
    };
    world.forge_op(&close);
    let closed = world.wake_on(ADA, change(1)).unwrap_err();
    assert_eq!(closed.code, code::WRONG_STATE);
    assert!(
        closed
            .message
            .contains("change 1 in notes is already closed"),
        "{closed:?}"
    );
}

#[test]
fn a_program_wake_is_refused_with_nothing_scheduled_and_told_when_the_code_lands() {
    let mut world = world();
    let fresh = || WaitFor::Program {
        program: "fresh".into(),
    };
    let nothing = world.wake_on(ADA, fresh()).unwrap_err();
    assert_eq!(nothing.code, code::WRONG_STATE);
    world.plan(Plan::Running(vec![entry("fresh", 1)]));
    world.plan(Plan::Scheduled(vec![set_at(8, entry("fresh", 2))]));
    let id = world.wake_on(ADA, fresh()).unwrap();
    world.to(8);
    assert!(world.told(world.ada).is_empty());
    world.to(9);
    let words = format!(
        "Wake {id} is over: program fresh's code changed as of block 8 from {} to {}.",
        "01".repeat(32),
        "02".repeat(32)
    );
    assert_eq!(world.told(world.ada), [words]);
}

#[test]
fn a_program_wake_whose_change_was_cancelled_follows_the_next_or_says_none_is_left() {
    let mut world = world();
    world.plan(Plan::Running(vec![entry("fresh", 1)]));
    let both = vec![set_at(8, entry("fresh", 2)), set_at(12, entry("fresh", 3))];
    world.plan(Plan::Scheduled(both));
    let fresh = WaitFor::Program {
        program: "fresh".into(),
    };
    let id = world.wake_on(ADA, fresh.clone()).unwrap();
    world.plan(Plan::Scheduled(vec![set_at(12, entry("fresh", 3))]));
    world.to(9);
    assert!(
        world.told(world.ada).is_empty(),
        "the change at 8 did not land"
    );
    world.to(13);
    let words = format!(
        "Wake {id} is over: program fresh's code changed as of block 12 from {} to {}.",
        "01".repeat(32),
        "03".repeat(32)
    );
    assert_eq!(world.told(world.ada), [words]);

    world.plan(Plan::Scheduled(vec![set_at(20, entry("fresh", 4))]));
    let cancelled = world.wake_on(BO, fresh).unwrap();
    world.plan(Plan::Scheduled(Vec::new()));
    world.to(21);
    let words = format!(
        "Wake {cancelled} is over: program fresh's change for block 20 did not land, and none is scheduled now."
    );
    assert_eq!(world.told(world.bo), [words]);
}

fn fresh() -> WaitFor {
    WaitFor::Program {
        program: "fresh".into(),
    }
}

fn ended(height: u64, unlanded: Option<programs::Why>) -> Plan {
    Plan::Ends(programs::ChangeEnded {
        height,
        program: "fresh".into(),
        unlanded,
    })
}

fn cancelled(height: u64) -> Plan {
    ended(height, Some(programs::Why::Cancelled { by: None }))
}

fn waiting(world: &World, changes: Vec<programs::Pending>) {
    world.plan(Plan::Running(vec![entry("fresh", 1)]));
    world.plan(Plan::Scheduled(changes));
    world.plan(Plan::Waits(vec!["fresh".into()]));
}

fn none_is_left(id: u64, due: u64) -> String {
    format!(
        "Wake {id} is over: program fresh's change for block {due} did not land, and none is scheduled now."
    )
}

fn became_two(id: u64, height: u64) -> String {
    let (before, after) = ("01".repeat(32), "02".repeat(32));
    format!(
        "Wake {id} is over: program fresh's code changed as of block {height} from {before} to {after}."
    )
}

#[test]
fn a_program_wake_whose_change_waits_past_its_height_is_told_once_it_lands() {
    let mut world = world();
    waiting(&world, vec![set_at(8, entry("fresh", 2))]);
    let before = world.wake_on(ADA, fresh()).unwrap();
    world.to(8);
    let heard = |world: &World| world.hears(&program_at("fresh"));
    assert!(!heard(&world), "its height is what it waits for until then");
    world.to(12);
    let since = world.wake_on(BO, fresh()).unwrap();
    let gone = world.wake_on(BO, fresh()).unwrap();
    world.act(BO, &Op::Cancel { id: gone }).unwrap();
    world.to(14);
    let told = world.told(world.bo);
    assert_eq!(told, [format!("Wake {gone} was cancelled.")]);
    assert!(world.told(world.ada).is_empty());
    assert!(heard(&world), "it is still waited for");
    world.plan(ended(8, None));
    let landed = world.height;
    world.to(landed + 4);
    assert_eq!(world.told(world.ada), [became_two(before, landed)]);
    assert_eq!(world.told(world.bo)[1..], [became_two(since, landed)]);
    assert!(!heard(&world), "the last one to go unsubscribes");
}

#[test]
fn a_program_wake_whose_waiting_change_was_cancelled_follows_the_next_or_says_none_is_left() {
    let mut world = world();
    let both = vec![set_at(8, entry("fresh", 2)), set_at(20, entry("fresh", 3))];
    waiting(&world, both);
    let id = world.wake_on(ADA, fresh()).unwrap();
    world.to(10);
    world.plan(cancelled(8));
    world.to(24);
    assert!(world.told(world.ada).is_empty(), "the change at 20 waits");
    world.plan(cancelled(20));
    world.to(25);
    assert_eq!(world.told(world.ada), [none_is_left(id, 20)]);
}

#[test]
fn a_wake_booked_ahead_waits_for_its_block_while_another_hears_of_the_same_program() {
    let mut world = world();
    let both = vec![set_at(8, entry("fresh", 2)), set_at(20, entry("fresh", 3))];
    waiting(&world, both);
    let hears = world.wake_on(ADA, fresh()).unwrap();
    world.to(10);
    world.plan(cancelled(8));
    let booked = world.wake_on(BO, fresh()).unwrap();
    world.plan(cancelled(20));
    world.to(20);
    assert_eq!(world.told(world.ada), [none_is_left(hears, 20)]);
    assert!(world.told(world.bo).is_empty());
    world.to(21);
    assert_eq!(world.told(world.bo), [none_is_left(booked, 20)]);
}

#[test]
fn a_program_wake_hears_each_of_two_changes_that_end_in_one_block() {
    let mut world = world();
    let both = vec![set_at(8, entry("fresh", 2)), set_at(9, entry("fresh", 3))];
    waiting(&world, both);
    let id = world.wake_on(ADA, fresh()).unwrap();
    world.wake_on(BO, WaitFor::Height { height: 100 }).unwrap();
    world.to(12);
    for height in [8, 9] {
        world.plan(cancelled(height));
    }
    world.to(16);
    assert_eq!(world.told(world.ada), [none_is_left(id, 9)]);
}

#[test]
fn a_rename_that_lands_late_ends_the_wakes_on_both_names() {
    let mut world = world();
    let moves = programs::Pending {
        height: 8,
        change: programs::Change::Rename {
            from: "fresh".into(),
            to: "o/moved".into(),
        },
        by: None,
    };
    waiting(&world, vec![moves]);
    let from = world.wake_on(ADA, fresh()).unwrap();
    let moved = WaitFor::Program {
        program: "o/moved".into(),
    };
    let to = world.wake_on(BO, moved).unwrap();
    world.to(12);
    world.plan(ended(8, None));
    let landed = world.height;
    world.to(landed + 4);
    let code = "01".repeat(32);
    let renamed = format!(
        "Wake {from} is over: program fresh was renamed to o/moved as of block {landed}, code {code}."
    );
    assert_eq!(world.told(world.ada), [renamed]);
    let set =
        format!("Wake {to} is over: program o/moved was set as of block {landed}, code {code}.");
    assert_eq!(world.told(world.bo), [set]);
}

#[test]
fn a_change_that_ends_before_wake_is_subscribed_still_ends_its_wakes() {
    let mut world = world_told_by(Some(MISSES));
    waiting(&world, vec![set_at(8, entry("fresh", 2))]);
    let id = world.wake_on(ADA, fresh()).unwrap();
    world.to(8);
    assert!(world.told(world.ada).is_empty());
    world.to(9);
    assert_eq!(world.told(world.ada), [became_two(id, 8)]);
}

#[test]
fn a_program_wake_that_cannot_hear_an_end_says_so() {
    for (seat, why) in [
        (None, "no program fills the subscriptions role"),
        (Some(REFUSES), "it takes no subscriber"),
    ] {
        let mut world = world_told_by(seat);
        waiting(&world, vec![set_at(8, entry("fresh", 2))]);
        let before = world.wake_on(ADA, fresh()).unwrap();
        world.to(9);
        let since = world.wake_on(BO, fresh()).unwrap();
        for (id, account) in [(before, world.ada), (since, world.bo)] {
            let words = format!(
                "Wake {id} is over: wake cannot hear when program fresh's change ends: {why}."
            );
            assert_eq!(world.told(account), [words]);
        }
    }
}

fn left_open_on_a_pod(world: &World, name: &str) -> u64 {
    let host = world.chain.host(PROGRAM);
    let ctx = host.exec(world.chain.env(PROGRAM));
    let id = crate::state::LAST.get(&ctx).unwrap().unwrap_or(0) + 1;
    crate::state::LAST.put(&ctx, &id);
    let row = crate::state::Kept {
        id,
        account: world.ada,
        made: world.height,
        event: WaitFor::Pod { name: name.into() },
        ended: None,
        how: abi::open::Later(None),
    };
    crate::state::WAKES.put(&ctx, &id, &row);
    crate::state::BY_ACCOUNT.insert(&ctx, &(world.ada, id));
    let watch = crate::state::PodWatch {
        height: world.height,
        time: world.time,
        entry: None,
        token: 0,
    };
    crate::state::PODS.put(&ctx, &id, &watch);
    id
}

fn moved(id: u64, name: &str) -> String {
    format!(
        "Wake {id} is over: {PROGRAM} no longer follows pods, so it stopped waiting on pod {name}: wait with the pods service's own wait stream, such as the pod_wait tool where a network offers one."
    )
}

#[test]
fn a_pod_wake_is_refused_pointing_at_the_pods_services_own_wait() {
    let world = world();
    let pod = WaitFor::Pod { name: POD.into() };
    let refused = world.wake_on(ADA, pod).unwrap_err();
    assert_eq!(refused.code, code::UNSUPPORTED, "{refused:?}");
    assert!(refused.message.contains("pod_wait"), "{}", refused.message);
    assert!(world.open().is_empty(), "nothing asks the pods service");
}

#[test]
fn a_pod_wake_left_open_ends_on_its_next_pod_wait_or_event_saying_wake_no_longer_follows_pods() {
    let world = world();
    let by_run = left_open_on_a_pod(&world, POD);
    let by_event = left_open_on_a_pod(&world, "duckpond-8");
    world.act(BO, &Op::PodWait { id: by_run }).unwrap();
    let event = Event {
        id: 1,
        seq: 0,
        data: b"event: alive\ndata: {}".to_vec(),
    };
    let from_egress = Origin::Program(egress::PROGRAM.into());
    let heard = Op::PodEvent {
        id: by_event,
        event,
    };
    world.chain.submit(from_egress, PROGRAM, &heard).unwrap();
    let both = [moved(by_run, POD), moved(by_event, "duckpond-8")];
    assert_eq!(world.told(world.ada), both);
    assert!(world.open().is_empty());
}

#[test]
fn a_pod_wake_whose_stream_died_unheard_ends_when_wake_next_runs() {
    let mut world = world();
    let left = left_open_on_a_pod(&world, POD);
    world.wake_on(BO, WaitFor::Height { height: 9 }).unwrap();
    assert_eq!(world.told(world.ada), [moved(left, POD)]);
    let second = left_open_on_a_pod(&world, "duckpond-8");
    world.to(10);
    let both = [moved(left, POD), moved(second, "duckpond-8")];
    assert_eq!(world.told(world.ada), both);
}

#[test]
fn a_thousand_wakes_on_one_ref_end_one_frame_each_and_every_one_is_told_once() {
    let mut world = world();
    let create = forge::Op::Create {
        repo: "notes".into(),
        hash: HashKind::Sha1,
    };
    world.forge_op(&create);
    let main = WaitFor::Ref {
        repo: "notes".into(),
        reference: "main".into(),
    };
    let many = 1_000;
    for _ in 0..many {
        world.wake_on(ADA, main.clone()).unwrap();
    }
    let moved = forge::Watched::Moved {
        repo: "notes".into(),
        reference: b"refs/heads/main".to_vec(),
        old: Some("a1".into()),
        new: Some("b2".into()),
        by: Some(Principal::Account(world.bo)),
    };
    world.forged(moved);
    let later = world.wake_on(BO, main).unwrap();
    let mut told = world.told(world.ada).len();
    assert_eq!(told, 1, "the event's own op ends one wake");
    let mut blocks = 0;
    while told < many {
        world.after(1_000);
        blocks += 1;
        let now = world.told(world.ada).len();
        assert!(
            now <= 2 * told + 1,
            "a block's frames each end one wake: {told} became {now}"
        );
        assert!(now > told || blocks == 1, "the fan stalled at {told}");
        told = now;
    }
    assert!(blocks <= 64, "{blocks} blocks");
    let every: std::collections::BTreeSet<String> = world.told(world.ada).into_iter().collect();
    assert_eq!(every.len(), many, "each wake is told once");
    world.after(1_000);
    world.after(0);
    assert_eq!(world.told(world.ada).len(), many);
    assert!(
        world.told(world.bo).is_empty(),
        "a wake armed after the move is not ended by it"
    );
    assert!(world.row(later).unwrap().ended.is_none());
    let state = world.chain.host(PROGRAM).borrow();
    let kept = |table: &str| {
        let ours = |key: &&Vec<u8>| key.starts_with(table.as_bytes());
        state.state.keys().filter(ours).count()
    };
    assert_eq!(
        ["wake/", "account/", "fired/", "fanning/"].map(kept),
        [1, 1, 0, 0],
        "only the wake still open is kept"
    );
}

const CY: &[u8] = b"cy-key";

fn clear_in(thread: Option<u64>) -> WaitFor {
    WaitFor::Clear {
        channel_id: "general".into(),
        thread,
    }
}

impl World {
    fn conversations(&self, key: &[u8], op: conversations::Op) {
        self.chain
            .submit(signed(key), conversations::PROGRAM, &op)
            .unwrap();
    }

    fn take_foot(&self, key: &[u8]) {
        self.conversations(
            key,
            conversations::Op::Take {
                resource: chat::room("general"),
                thread: None,
            },
        );
    }

    fn release_foot(&self, key: &[u8]) {
        self.conversations(
            key,
            conversations::Op::Release {
                resource: chat::room("general"),
                thread: None,
            },
        );
    }

    fn cy(&self) -> AccountNumber {
        let create = identity::Op::Create {
            name: "Cy".into(),
            scheme: Scheme::Ed25519,
        };
        let made = self
            .chain
            .submit(signed(CY), identity::PROGRAM, &create)
            .unwrap();
        abi::decode(&made).unwrap()
    }
}

#[test]
fn a_clear_wake_on_a_free_place_ends_at_once_and_one_on_a_hold_ends_when_it_does() {
    let mut world = world();
    let free = world.wake_on(ADA, clear_in(None)).unwrap();
    assert_eq!(
        world.told(world.ada),
        [format!("Wake {free} is over: #general is clear.")]
    );
    world.take_foot(BO);
    let held = world.wake_on(ADA, clear_in(None)).unwrap();
    let elsewhere = world.wake_on(BO, clear_in(Some(9))).unwrap();
    assert_eq!(world.told(world.ada).len(), 1, "a hold keeps the foot busy");
    assert_eq!(world.row(elsewhere), None, "a thread is not its foot");
    world.after(1_000);
    world.release_foot(BO);
    let told = world.told(world.ada);
    assert_eq!(told.len(), 2, "{told:?}");
    assert_eq!(told[1], format!("Wake {held} is over: #general is clear."));
}

#[test]
fn a_place_is_subscribed_while_a_clear_wake_waits_on_it() {
    let mut world = world();
    let foot = place_at(chat::PROGRAM, None);
    world.take_foot(BO);
    let first = world.wake_on(ADA, clear_in(None)).unwrap();
    let second = world.wake_on(ADA, clear_in(None)).unwrap();
    assert!(
        world.hears(&foot),
        "a place is heard while a wake waits on it"
    );
    world.after(1_000);
    world.release_foot(BO);
    world.after(1_000);
    world.after(0);
    let told = world.told(world.ada);
    assert_eq!(told.len(), 2, "{told:?}");
    for id in [first, second] {
        assert!(told.contains(&format!("Wake {id} is over: #general is clear.")));
    }
    assert!(
        !world.hears(&foot),
        "its last wake over, a place is heard no more"
    );
}

#[test]
fn waiting_peers_discount_their_own_holds_but_not_a_thirds_hold() {
    let mut world = world();
    let cy = world.cy();
    world.take_foot(CY);
    let ada = world.wake_on(ADA, clear_in(None)).unwrap();
    let bo = world.wake_on(BO, clear_in(None)).unwrap();
    world.after(1_000);
    world.after(0);
    assert!(world.told(world.ada).is_empty());
    assert!(world.told(world.bo).is_empty());
    assert!(world.told(cy).is_empty());
    world.release_foot(CY);
    world.after(1_000);
    world.after(0);
    assert_eq!(
        world.told(world.ada),
        [format!("Wake {ada} is over: #general is clear.")]
    );
    assert_eq!(
        world.told(world.bo),
        [format!("Wake {bo} is over: #general is clear.")]
    );
}

#[test]
fn a_clear_wake_ends_on_a_room_conversations_names_by_chats_name_now() {
    let mut world = world();
    let renamed = Plan::Renamed(vec![(chat::PROGRAM.into(), CHAT_NOW.into())]);
    world
        .chain
        .submit(signed(ADA), programs::PROGRAM, &renamed)
        .unwrap();
    world.take_foot(BO);
    let held = world.wake_on(ADA, clear_in(None)).unwrap();
    world.after(1_000);
    world.release_foot(BO);
    let cleared = conversations::PlaceEvent::Cleared {
        root_key: conversations::Resource::new(CHAT_NOW, chat::ROOM, "general").key(),
        thread: None,
    };
    let at = place_at(CHAT_NOW, None);
    let event = abi::encode(&cleared);
    world.announce(
        conversations::PROGRAM,
        at,
        conversations::CLEARED_KIND,
        event,
    );
    assert_eq!(
        world.told(world.ada),
        [format!("Wake {held} is over: #general is clear.")]
    );
}

#[test]
fn only_the_subscriptions_role_hands_wake_an_activity() {
    let world = world();
    let cleared = conversations::PlaceEvent::Cleared {
        root_key: chat::room("general").key(),
        thread: None,
    };
    let at = place_at(chat::PROGRAM, None);
    let heard = Op::Announced(activity(
        at,
        conversations::CLEARED_KIND,
        abi::encode(&cleared),
    ));
    for by in [signed(ADA), Origin::Program(conversations::PROGRAM.into())] {
        let refused = world.chain.submit(by, PROGRAM, &heard).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
    }
}

#[test]
fn the_subscribe_walk_moves_open_wakes_off_their_old_watches() {
    let mut world = world();
    let create = forge::Op::Create {
        repo: "notes".into(),
        hash: HashKind::Sha1,
    };
    world.forge_op(&create);
    let main = WaitFor::Ref {
        repo: "notes".into(),
        reference: "main".into(),
    };
    world.wake_on(ADA, main).unwrap();
    world.take_foot(BO);
    let held = world.wake_on(ADA, clear_in(None)).unwrap();
    let foot = place_at(chat::PROGRAM, None);
    let conversations_root = ducklink::path(conversations::PROGRAM, &[]).unwrap();
    let by_wake = || Origin::Program(PROGRAM.into());
    let before = [
        subscriptions_contract::Op::Unsubscribe {
            address: foot.clone(),
        },
        subscriptions_contract::Op::Subscribe {
            address: conversations_root.clone(),
            deliver: announced_as(),
        },
    ];
    for op in &before {
        world
            .chain
            .submit(by_wake(), subscriptions::PROGRAM, op)
            .unwrap();
    }
    let host = world.chain.host(PROGRAM);
    host.borrow_mut()
        .state
        .retain(|key, _| !key.starts_with(b"heard-place/"));
    let none = world.act(ADA, &Op::Subscribe { limit: 0 }).unwrap_err();
    assert_eq!(none.code, code::INVALID_INPUT);
    let walk = |world: &World| {
        let over = world.act(ADA, &Op::Subscribe { limit: 1 }).unwrap();
        abi::decode::<bool>(&over).unwrap()
    };
    while !walk(&world) {}
    assert!(world.hears(&foot), "an open clear wake's place is heard");
    assert!(!world.hears(&conversations_root));
    assert!(world.hears(&forge_root()), "a forge wake is open");
    assert!(!world.hears(&files_root()), "no file wake is open");
    world.after(1_000);
    world.release_foot(BO);
    world.after(1_000);
    world.after(0);
    assert_eq!(
        world.told(world.ada),
        [format!("Wake {held} is over: #general is clear.")]
    );
}

#[test]
fn an_upgrade_subscribes_the_places_an_earlier_build_only_watched() {
    let world = world();
    world.take_foot(BO);
    world.wake_on(ADA, clear_in(None)).unwrap();
    let run = || world.chain.host(PROGRAM).exec(world.chain.env(PROGRAM));
    let heard = || run().scan(::program::Range::prefix("heard-place/")).len();
    assert_eq!(heard(), 1);
    for row in run().scan(::program::Range::prefix("heard-place/")) {
        run().delete(row.key);
    }
    moves::walked(run, crate::upgrade::MOVES);
    assert_eq!(heard(), 1, "the open clear wake's place is heard again");
}

#[test]
fn an_upgrade_in_the_block_that_fills_subscriptions_subscribes_in_the_block_after() {
    let world = world();
    world.take_foot(BO);
    world.wake_on(ADA, clear_in(None)).unwrap();
    let host = world.chain.host(PROGRAM);
    let after = world.chain.env(PROGRAM);
    host.borrow_mut()
        .state
        .retain(|key, _| !key.starts_with(b"heard-place/"));
    host.take_emissions();
    let roles = (after.roles.iter())
        .filter(|(role, _)| *role != subscriptions_contract::ROLE)
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .collect();
    let landing = ::program::Env {
        roles,
        ..after.clone()
    };
    let sent = || -> Vec<ProgramId> {
        let sent = host.take_emissions().into_iter();
        sent.map(|message| message.target).collect()
    };
    crate::upgrade::upgraded(&host.exec(landing)).unwrap();
    assert_eq!(sent(), ["scheduler"]);
    crate::upgrade::carry_on(&host.exec(after)).unwrap();
    assert!(sent().contains(&subscriptions::PROGRAM.into()));
}

#[test]
fn a_dispatch_ends_no_wake_and_forge_stays_heard() {
    let world = world();
    let create = forge::Op::Create {
        repo: "notes".into(),
        hash: HashKind::Sha1,
    };
    world.forge_op(&create);
    let main = WaitFor::Ref {
        repo: "notes".into(),
        reference: "main".into(),
    };
    world.wake_on(ADA, main).unwrap();
    let dispatched = forge::Watched::Dispatched {
        repo: "notes".into(),
        event_type: "nightly".into(),
        payload: Vec::new(),
        commit: "a1".repeat(20),
        by: Principal::Account(world.bo),
    };
    world.forged(dispatched);
    assert!(
        world.told(world.ada).is_empty(),
        "a dispatch is no ref moving"
    );
    assert!(world.hears(&forge_root()), "the ref wake is still open");
}

#[test]
fn a_change_leaving_its_merge_line_ends_its_change_and_settled_wakes_saying_why() {
    let mut world = world();
    let create = forge::Op::Create {
        repo: "notes".into(),
        hash: HashKind::Sha1,
    };
    world.forge_op(&create);
    let open = forge::Op::ChangeOpen {
        repo: "notes".into(),
        from: forge::Revision::Ref(b"refs/heads/dev".to_vec()),
        into: b"refs/heads/main".to_vec(),
        title: "dev".into(),
        body: String::new(),
        reviewers: Vec::new(),
    };
    world.forge_op(&open);
    let settled = WaitFor::Settled {
        repo: "notes".into(),
        n: 1,
        until: Until::Either,
    };
    let either = world.wake_marked(ADA, settled).unwrap();
    let change = WaitFor::Change {
        repo: "notes".into(),
        n: 1,
    };
    let moved = world.wake_marked(BO, change).unwrap();
    let left = forge::Watched::Left {
        repo: "notes".into(),
        n: 1,
        into: b"refs/heads/main".to_vec(),
        reason: "tests failed on its merge commit 1cce65131337".into(),
    };
    world.forged(left);
    world.after(1_000);
    world.after(0);
    let words = "change 1 in notes left its merge line into main without landing: tests failed on its merge commit 1cce65131337";
    let (ada, bo) = (world.ada, world.bo);
    assert_eq!(
        world.told(ada),
        [format!("Wake {either} is over: {words}.")]
    );
    assert_eq!(world.told(bo), [format!("Wake {moved} is over: {words}.")]);
    let got = |id: u64| world.ending(id).outcome;
    assert_eq!(
        (got(either), got(moved)),
        (Some(Outcome::Unmet), Some(Outcome::Met))
    );
}

#[test]
fn a_change_closed_leaves_the_wait_for_its_merge_unmet_and_meets_the_wait_for_its_close() {
    let mut world = world();
    let create = forge::Op::Create {
        repo: "notes".into(),
        hash: HashKind::Sha1,
    };
    world.forge_op(&create);
    let open = forge::Op::ChangeOpen {
        repo: "notes".into(),
        from: forge::Revision::Ref(b"refs/heads/dev".to_vec()),
        into: b"refs/heads/main".to_vec(),
        title: "dev".into(),
        body: String::new(),
        reviewers: Vec::new(),
    };
    world.forge_op(&open);
    let until = |until| WaitFor::Settled {
        repo: "notes".into(),
        n: 1,
        until,
    };
    let merged = world.wake_marked(ADA, until(Until::Merged)).unwrap();
    let closed = world.wake_marked(BO, until(Until::Closed)).unwrap();
    let close = forge::Watched::Closed {
        repo: "notes".into(),
        n: 1,
        by: Principal::Account(world.bo),
    };
    world.forged(close);
    world.after(1_000);
    world.after(0);
    let words = format!("change 1 in notes was closed by account {}", world.bo);
    let ending = |id: u64| {
        let ending = world.ending(id);
        (ending.text, ending.outcome, ending.untold)
    };
    let unmet = format!("{words}, so it will not be merged");
    assert_eq!(ending(merged), (unmet, Some(Outcome::Unmet), None));
    assert_eq!(ending(closed), (words, Some(Outcome::Met), None));
}

#[test]
fn why_an_end_was_not_told_stands_beside_its_words_and_in_the_row_kept_for_readers_before() {
    let kept = crate::state::Kept {
        id: 1,
        account: 4,
        made: 2,
        event: WaitFor::Height { height: 5 },
        ended: Some(Ended {
            height: 5,
            text: "block 5 has come".into(),
        }),
        how: abi::open::Later(Some(crate::state::How {
            outcome: Outcome::Met,
            untold: Some("no such account".into()),
        })),
    };
    let ending = kept.clone().whole().read().unwrap().ended.unwrap();
    let ending = ending.read().unwrap();
    assert_eq!(ending.text, "block 5 has come");
    assert_eq!(ending.untold.as_deref(), Some("no such account"));
    let row = kept.in_words();
    let words = "block 5 has come; not told: no such account";
    assert_eq!(row.ended.as_ref().unwrap().text, words);
    let before: crate::state::Kept = abi::decode(&abi::encode(&row)).unwrap();
    assert_eq!(before.how.0, None);
    assert_eq!(before.in_words(), row);
}

#[test]
fn a_change_out_of_its_merge_line_ends_a_wake_armed_after_at_once_and_once_for_each_listener() {
    let mut world = world();
    let create = forge::Op::Create {
        repo: "notes".into(),
        hash: HashKind::Sha1,
    };
    world.forge_op(&create);
    let open = forge::Op::ChangeOpen {
        repo: "notes".into(),
        from: forge::Revision::Ref(b"refs/heads/dev".to_vec()),
        into: b"refs/heads/main".to_vec(),
        title: "dev".into(),
        body: String::new(),
        reviewers: Vec::new(),
    };
    world.forge_op(&open);
    let leave = forge::Op::MergeLeave {
        repo: "notes".into(),
        n: 1,
    };
    world.forge_op(&leave);
    world.after(1_000);
    let settled = WaitFor::Settled {
        repo: "notes".into(),
        n: 1,
        until: Until::Either,
    };
    let change = WaitFor::Change {
        repo: "notes".into(),
        n: 1,
    };
    let words =
        "change 1 in notes left its merge line into main without landing: it conflicts with main";
    let (ada, bo) = (world.ada, world.bo);
    let late = world.wake_on(ADA, settled.clone()).unwrap();
    assert_eq!(world.told(ada), [format!("Wake {late} is over: {words}.")]);
    let theirs = world.wake_on(BO, change.clone()).unwrap();
    assert_eq!(world.told(bo), [format!("Wake {theirs} is over: {words}.")]);

    let next = world.wake_on(ADA, settled.clone()).unwrap();
    assert_eq!(world.told(ada).len(), 1, "ada was told of that leaving");
    world.after(1_000);
    world.forge_op(&leave);
    world.forged(forge::Watched::Left {
        repo: "notes".into(),
        n: 1,
        into: b"refs/heads/main".to_vec(),
        reason: "it conflicts with main".into(),
    });
    assert_eq!(
        world.told(ada)[1..],
        [format!("Wake {next} is over: {words}.")]
    );
    world.after(1_000);
    let waiting = world.wake_on(ADA, settled).unwrap();
    assert!(world.row(waiting).unwrap().ended.is_none());
    assert_eq!(world.told(ada).len(), 2, "the wake it heard told ada of it");
    let again = world.wake_on(BO, change.clone()).unwrap();
    assert_eq!(
        world.told(bo)[1..],
        [format!("Wake {again} is over: {words}.")],
        "bo waited on nothing when it left again"
    );
    let ended_at_once = |listener: u64| {
        let op = Op::WakeListener {
            listener,
            event: change.clone(),
        };
        let id = abi::decode(&world.act(ADA, &op).unwrap()).unwrap();
        world.row(id).unwrap().ended.is_some()
    };
    assert!(ended_at_once(7), "ada's listener 7 was not told of it");
    assert!(ended_at_once(8), "nor was 8, though ada and 7 were");
    assert!(!ended_at_once(7), "7 was told once");
}

#[test]
fn a_review_ends_a_change_wake_and_leaves_a_settled_one_to_its_merge() {
    let mut world = world();
    let create = forge::Op::Create {
        repo: "notes".into(),
        hash: HashKind::Sha1,
    };
    world.forge_op(&create);
    let open = forge::Op::ChangeOpen {
        repo: "notes".into(),
        from: forge::Revision::Ref(b"refs/heads/dev".to_vec()),
        into: b"refs/heads/main".to_vec(),
        title: "dev".into(),
        body: String::new(),
        reviewers: Vec::new(),
    };
    world.forge_op(&open);
    let settled = WaitFor::Settled {
        repo: "notes".into(),
        n: 1,
        until: Until::Merged,
    };
    let merged = world.wake_on(ADA, settled).unwrap();
    let change = WaitFor::Change {
        repo: "notes".into(),
        n: 1,
    };
    let reviewed = world.wake_on(ADA, change).unwrap();
    let (ada, bo) = (world.ada, world.bo);
    let review = forge::Watched::Reviewed {
        repo: "notes".into(),
        n: 1,
        id: 3,
        verdict: forge::Verdict::Approve,
        by: Principal::Account(bo),
    };
    world.forged(review);
    world.after(1_000);
    world.after(0);
    let review_words = format!(
        "Wake {reviewed} is over: change 1 in notes was reviewed by account {bo} (review 3: approved)."
    );
    assert_eq!(world.told(ada), std::slice::from_ref(&review_words));
    let merge = forge::Watched::Merged {
        repo: "notes".into(),
        n: 1,
        oid: "abc123".into(),
        by: Principal::Account(ada),
    };
    world.forged(merge);
    world.after(1_000);
    world.after(0);
    let merge_words =
        format!("Wake {merged} is over: change 1 in notes was merged by account {ada} as abc123.");
    assert_eq!(world.told(ada), [review_words, merge_words]);
}

impl World {
    fn wake_since(&self, key: &[u8], event: WaitFor, seen: Seen) -> Result<u64, Error> {
        let op = Op::WakeSince {
            listener: None,
            event,
            seen,
        };
        Ok(abi::decode(&self.act(key, &op)?).unwrap())
    }

    fn notes(&self) {
        self.forge_op(&forge::Op::Create {
            repo: "notes".into(),
            hash: HashKind::Sha1,
        });
    }

    fn push(&self, branch: &str, commit: &str) {
        self.forge_op(&forge::Op::Merge {
            repo: "notes".into(),
            into: format!("refs/heads/{branch}").into_bytes(),
            from: forge::Revision::Oid(commit.into()),
            expected_into: String::new(),
            expected_from: commit.into(),
            result: commit.into(),
            change: None,
        });
    }

    fn review(&self, key: &[u8]) {
        let review = forge::Op::ReviewSubmit {
            repo: "notes".into(),
            n: 1,
            review: forge::ReviewDraft {
                commit_oid: String::new(),
                base_oid: None,
                verdict: forge::Verdict::Approve,
                body: String::new(),
                comments: Vec::new(),
            },
        };
        self.chain
            .submit(signed(key), forge::PROGRAM, &review)
            .unwrap();
    }
}

#[test]
fn a_ref_that_moved_since_it_was_read_ends_its_wake_at_once_and_one_that_did_not_waits() {
    let world = world();
    world.notes();
    let (old, new) = ("a1".repeat(20), "b2".repeat(20));
    world.push("main", &old);
    world.push("main", &new);
    let on = |branch: &str, seen: Option<&str>| {
        let event = WaitFor::Ref {
            repo: "notes".into(),
            reference: branch.into(),
        };
        let commit = seen.map(str::to_owned);
        world.wake_since(ADA, event, Seen::Ref { commit })
    };
    let moved = on("main", Some(&old)).unwrap();
    let made = on("main", None).unwrap();
    let deleted = on("gone", Some(&old)).unwrap();
    let says = |id: u64, how: String| format!("Wake {id} is over: refs/heads/{how}.");
    let told = [
        says(
            moved,
            format!("main in notes moved from {old} to {new} before it was armed"),
        ),
        says(
            made,
            format!("main in notes was made at {new} before it was armed"),
        ),
        says(
            deleted,
            "gone in notes was deleted before it was armed".to_owned(),
        ),
    ];
    assert_eq!(world.told(world.ada), told);
    for waiting in [on("main", Some(&new)), on("none", None)] {
        let row = world.row(waiting.unwrap()).unwrap();
        assert_eq!(row.ended, None, "what was read still stands");
    }
    let short = on("main", Some(&new[..8])).unwrap_err();
    assert!(short.message.contains("no full commit id"), "{short:?}");
}

#[test]
fn a_change_pushed_or_reviewed_since_it_was_read_ends_its_wake_at_once() {
    let world = world();
    world.notes();
    let (old, new) = ("a1".repeat(20), "b2".repeat(20));
    world.push("dev", &new);
    world.forge_op(&forge::Op::ChangeOpen {
        repo: "notes".into(),
        from: forge::Revision::Ref(b"refs/heads/dev".to_vec()),
        into: b"refs/heads/main".to_vec(),
        title: "dev".into(),
        body: String::new(),
        reviewers: Vec::new(),
    });
    world.review(BO);
    world.review(ADA);
    let on = |source: &str, review: u64| {
        let event = WaitFor::Change {
            repo: "notes".into(),
            n: 1,
        };
        let seen = Seen::Change {
            source: Some(source.to_owned()),
            review,
        };
        world.wake_since(ADA, event, seen)
    };
    let pushed = on(&old, 0).unwrap();
    let reviewed = on(&new, 0).unwrap();
    let bo = world.bo;
    let told = [
        format!(
            "Wake {pushed} is over: change 1 in notes: its source moved from {old} to {new} before it was armed."
        ),
        format!(
            "Wake {reviewed} is over: change 1 in notes was reviewed by account {bo} (review 1: approved) before it was armed."
        ),
    ];
    assert_eq!(world.told(world.ada), told);
    let waiting = on(&new, 1).unwrap();
    let row = world.row(waiting).unwrap();
    assert_eq!(row.ended, None, "its own account's review is no news to it");
    let unread = on(&new, 3).unwrap_err();
    assert_eq!(unread.code, code::INVALID_INPUT);
}

#[test]
fn a_path_changed_since_it_was_read_ends_its_wake_at_once() {
    let mut world = world();
    let read = world.commit(ADA, "/shared/tree/leaf", "x");
    let on = |world: &World, path: &str, snapshot: BlobId| {
        let event = WaitFor::File { path: path.into() };
        world.wake_since(ADA, event, Seen::File { snapshot })
    };
    world.after(1_000);
    let made = world.commit(BO, "/shared/log", "done");
    let waiting = on(&world, "/shared/tree/leaf", read).unwrap();
    let ended = on(&world, "/shared/log", read).unwrap();
    world.after(1_000);
    let removal = files::Change::Remove {
        path: "/shared/tree".into(),
    };
    world.act(ADA, &Op::Cancel { id: waiting }).unwrap();
    let removed = world.change(BO, vec![removal]);
    let gone = on(&world, "/shared/tree/leaf", made).unwrap();
    let bo = world.bo;
    let says = |id: u64, how: &str, snapshot: BlobId, message: &str| {
        let snapshot = abi::hex(snapshot.digest());
        format!(
            "Wake {id} is over: {how} in files snapshot {snapshot} by account {bo} (\"{message}\") before it was armed."
        )
    };
    let told = [
        says(ended, "/shared/log changed", made, "configure"),
        format!("Wake {waiting} was cancelled."),
        says(gone, "/shared/tree/leaf was removed", removed, "tidy"),
    ];
    assert_eq!(world.told(world.ada), told);
    let unknown = on(&world, "/shared/log", BlobId::Sha256([7; 32])).unwrap_err();
    assert_eq!(unknown.code, code::NOT_FOUND);
}

#[test]
fn what_was_read_of_another_kind_or_of_nothing_to_compare_is_refused() {
    let world = world();
    let seen = Seen::Ref { commit: None };
    let events = [
        WaitFor::Height { height: 50 },
        WaitFor::File {
            path: "/shared/log".into(),
        },
    ];
    for event in events {
        let refused = world.wake_since(ADA, event, seen.clone()).unwrap_err();
        assert!(refused.message.contains("seen names a ref's commit"));
    }
}

fn check_on(commit: &str, context: Option<&str>) -> WaitFor {
    WaitFor::Status {
        repo: "notes".into(),
        commit: commit.into(),
        context: context.map(str::to_owned),
    }
}

#[test]
fn a_check_ending_ends_the_wakes_on_its_context_and_on_any_context_alone() {
    let mut world = world();
    let create = forge::Op::Create {
        repo: "notes".into(),
        hash: HashKind::Sha1,
    };
    world.forge_op(&create);
    let commit = "ab".repeat(20);
    let tests = world
        .wake_on(ADA, check_on(&commit, Some("ci#tests")))
        .unwrap();
    let any = world.wake_on(BO, check_on(&commit, None)).unwrap();
    let lint = world
        .wake_on(ADA, check_on(&commit, Some("ci#lint")))
        .unwrap();
    let (ada, bo) = (world.ada, world.bo);
    let reported = |state| forge::Watched::Status {
        repo: "notes".into(),
        commit: commit.clone(),
        status: forge::CommitStatus {
            reporter: Principal::Account(bo),
            context: "ci#tests".into(),
            state,
            url: Some("/shared/ci/tests/log".into()),
            height: 2,
        },
    };
    world.forged(reported(forge::CheckState::Pending));
    world.after(1_000);
    world.after(0);
    assert!(world.told(ada).is_empty(), "a pending check ends nothing");
    assert!(world.told(bo).is_empty(), "a pending check ends nothing");
    world.forged(reported(forge::CheckState::Passed));
    world.after(1_000);
    world.after(0);
    let words = format!(
        "ci#tests on commit {commit} in notes passed, reported by account {bo} (/shared/ci/tests/log)"
    );
    assert_eq!(world.told(ada), [format!("Wake {tests} is over: {words}.")]);
    assert_eq!(world.told(bo), [format!("Wake {any} is over: {words}.")]);
    let other_context = world.row(lint).expect("the lint wake is kept");
    assert_eq!(
        other_context.ended, None,
        "another context's end is its own"
    );
}

#[test]
fn a_check_that_has_ended_is_refused_and_one_still_running_is_armed() {
    let world = world();
    let create = forge::Op::Create {
        repo: "notes".into(),
        hash: HashKind::Sha1,
    };
    world.forge_op(&create);
    let commit = "cd".repeat(20);
    let report = |context: &str, state| forge::Op::Status {
        repo: "notes".into(),
        commit: commit.clone(),
        context: context.into(),
        state,
        url: None,
    };
    world.forge_op(&report("ci#tests", forge::CheckState::Failed));
    let ended = world
        .wake_on(ADA, check_on(&commit, Some("ci#tests")))
        .unwrap_err();
    assert_eq!(ended.code, code::WRONG_STATE, "{}", ended.message);
    let every = world.wake_on(ADA, check_on(&commit, None)).unwrap_err();
    assert_eq!(every.code, code::WRONG_STATE, "{}", every.message);
    world.forge_op(&report("ci#lint", forge::CheckState::Pending));
    world
        .wake_on(ADA, check_on(&commit, None))
        .expect("a check still running is waited on");
    world
        .wake_on(ADA, check_on(&commit, Some("ci#lint")))
        .expect("its own context too");
    world
        .wake_on(ADA, check_on(&"ef".repeat(20), Some("ci#tests")))
        .expect("a commit no check has reported on yet is waited on");
    let elsewhere = WaitFor::Status {
        repo: "nowhere".into(),
        commit,
        context: None,
    };
    assert!(world.wake_on(ADA, elsewhere).is_err());
}

fn marked(world: &World, id: u64) -> Option<Marked> {
    let Reply::Marked(marked) = world.chain.query(PROGRAM, &Query::Marked { id }).unwrap() else {
        panic!("Marked answers Marked")
    };
    marked
}

const EAR: &str = "ear";

type Heard = Vec<(String, Option<Marked>)>;

const HEARD: Item<Heard> = Item::new("heard");

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Hear {
    Register,
    Told(Box<notifications_contract::Change>),
    Send(AccountNumber, Box<Op>),
}

struct Ear;

impl Program for Ear {
    const NAME: &'static str = EAR;
    type Op = Hear;
    type Query = ();
    type Reply = Heard;

    fn execute(ctx: &ExecCtx, op: Hear) -> Result<(), Error> {
        match op {
            Hear::Register => {
                let register = attribution::Op::Register { deliver: vec![1] };
                ctx.emit(attribution::PROGRAM, &register, ::program::Reply::None);
            }
            Hear::Told(change) => {
                let id = change.source.object.id().parse().unwrap();
                let Reply::Marked(marked) = ctx.query(PROGRAM, &Query::Marked { id })? else {
                    panic!("Marked answers Marked")
                };
                let mut heard = HEARD.get(ctx)?.unwrap_or_default();
                heard.push((String::from_utf8(change.detail).unwrap(), marked));
                HEARD.put(ctx, &heard);
            }
            Hear::Send(agent, op) => {
                ctx.emit_as(agent, PROGRAM, &op, ::program::Reply::None);
            }
        }
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Heard, Error> {
        Ok(HEARD.get(ctx)?.unwrap_or_default())
    }
}

#[test]
fn whoever_hears_an_end_or_a_cancel_can_ask_whom_the_wake_was_for() {
    let mut world = world();
    world.chain.seat::<Ear>(EAR);
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: EAR.into(),
    };
    let register = abi::kernel::Ask::Identity(register);
    world.chain.kernel(identity::PROGRAM, register).unwrap();
    let create = identity::Op::CreateAgent {
        name: "Scout".into(),
    };
    let made = world.chain.submit(signed(ADA), identity::PROGRAM, &create);
    let agent: AccountNumber = abi::decode(&made.unwrap()).unwrap();
    let script = identity::Op::SetScript {
        account: agent,
        script: Some(identity::Script {
            calls: EAR.into(),
            config: "/scout.md".into(),
        }),
    };
    let scripted = world.chain.submit(signed(ADA), identity::PROGRAM, &script);
    scripted.unwrap();
    let ear = |world: &World, op: Hear| world.chain.submit(signed(ADA), EAR, &op).unwrap();
    ear(&world, Hear::Register);
    let armed_for = Marked {
        listener: Some(3),
        mark: Some(b"the release".to_vec()),
    };
    for height in [3, 9] {
        let arm = Op::WakeMarked {
            listener: armed_for.listener,
            mark: armed_for.mark.clone(),
            event: WaitFor::Height { height },
            seen: None,
        };
        ear(&world, Hear::Send(agent, Box::new(arm)));
    }
    world.notes();
    let commit = "a1".repeat(20);
    world.push("main", &commit);
    let moved = Op::WakeMarked {
        listener: armed_for.listener,
        mark: armed_for.mark.clone(),
        event: WaitFor::Ref {
            repo: "notes".into(),
            reference: "main".into(),
        },
        seen: Some(Seen::Ref { commit: None }),
    };
    ear(&world, Hear::Send(agent, Box::new(moved)));
    world.to(4);
    let cancel = Box::new(Op::Cancel { id: 2 });
    ear(&world, Hear::Send(agent, cancel));
    let heard: Heard = world.chain.query(EAR, &()).unwrap();
    let at_once = format!(
        "Wake 3 is over: refs/heads/main in notes was made at {commit} before it was armed."
    );
    let over = "Wake 1 is over: block 3 has come.".to_owned();
    let cancelled = "Wake 2 was cancelled.".to_owned();
    let expected = [
        (at_once, Some(armed_for.clone())),
        (over, Some(armed_for.clone())),
        (cancelled, Some(armed_for)),
    ];
    assert_eq!(heard, expected);
    assert_eq!(
        marked(&world, 2),
        None,
        "once told, a cancelled wake is gone"
    );
}

#[test]
fn a_wake_answers_whom_it_was_armed_for_before_and_after_it_ends_and_a_cancelled_one_is_told_gone()
{
    let mut world = world();
    let armed_for = Marked {
        listener: Some(3),
        mark: Some(b"chat/room/5".to_vec()),
    };
    let arm = |height| Op::WakeMarked {
        listener: armed_for.listener,
        mark: armed_for.mark.clone(),
        event: WaitFor::Height { height },
        seen: None,
    };
    let ended: u64 = abi::decode(&world.act(ADA, &arm(3)).unwrap()).unwrap();
    let cancelled: u64 = abi::decode(&world.act(ADA, &arm(9)).unwrap()).unwrap();
    assert_eq!(marked(&world, ended), Some(armed_for.clone()));
    world.to(4);
    assert!(world.row(ended).unwrap().ended.is_some());
    assert_eq!(marked(&world, ended), Some(armed_for.clone()));
    let listed = Query::Wakes {
        account: world.ada,
        page: PageRequest::every(),
    };
    let Reply::Wakes(page) = world.chain.query(PROGRAM, &listed).unwrap() else {
        panic!("Wakes answers Wakes")
    };
    let open: Vec<u64> = page.items.iter().map(|row| row.id).collect();
    assert_eq!(open, [cancelled], "a wake told of leaves the list");

    world.act(ADA, &Op::Cancel { id: cancelled }).unwrap();
    assert_eq!(marked(&world, cancelled), None);
    let ada = world.ada;
    let told = world.told(ada);
    assert_eq!(
        told,
        [
            format!("Wake {ended} is over: block 3 has come."),
            format!("Wake {cancelled} was cancelled."),
        ]
    );
    let unnamed = world.wake_on(ADA, WaitFor::Height { height: 12 }).unwrap();
    let nobody = Marked {
        listener: None,
        mark: None,
    };
    assert_eq!(marked(&world, unnamed), Some(nobody));
}
