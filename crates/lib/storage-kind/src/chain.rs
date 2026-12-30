//! The chain side: a place for each node, set by the node's owner and said of by the node's own
//! key, and how that node's storage does carried to blobs, which hears it from this program alone.
use std::future::Future;
use std::marker::PhantomData;

use abi::open::Open;
use abi::role::halo::{Capability, Class};
use awaits_role::{Ending, Ends as _, WorkEnd};
use blob::contract::storage::{Label, REASON, Storage};
use blob::contract::{Op as Blobs, Query as BlobsQuery, Reply as BlobsReply};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_role::AsksAccount as _;
use placed_trait::Placed;
use program::answers::Answers;
use program::implements::{Implements, Traits};
use program::requires::{Halo, Requires};
pub use program::requires::{OnAComputer, WorksFor};
use program::schema::{Calls, Table};
use program::tools::Tools;
use program::{
    Ctx, Error, ExecCtx, Program, QueryCtx, Reply as Answered, invalid, not_found, stale,
    unauthorized, unexpected_reply, wrong_state,
};
use storage_words::{Form, Op, Place, Query, Reply, Setting, State};
use store::Map;

/// A kind of place: the program that runs it, what it is for in an agent's words, what it does on a
/// computer in a person's, what its placement asks of a node, and what a person fills in to add one.
pub trait Kind: 'static {
    const PROGRAM: &'static str;
    const ABOUT: &'static str;
    const ON_A_COMPUTER: OnAComputer;
    const GRANTS: &'static [Capability];
    fn form() -> Form;
}

/// The program of a kind.
pub struct Keeps<K>(PhantomData<K>);

impl<K: Kind> Program for Keeps<K> {
    const NAME: &'static str = K::PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const TABLES: &'static [Table] = TABLES;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<Answers<Query, Reply>> = Some(Query::ANSWERS);
    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[abi::role::BLOBS],
        halo: Some(Halo {
            grants: K::GRANTS,
            targets: &[],
            optional: &[],
        }),
    };
    const IMPLEMENTS: Option<Implements> = Some(program::implements!(AnyKind: placed_trait));
    const ASKS: Traits = program::asks!();
    const LANDS_AFTER: &'static [&'static str] = &["halo"];
    const ON_A_COMPUTER: Option<OnAComputer> = Some(K::ON_A_COMPUTER);

    fn calls() -> Option<Calls> {
        program::calls!()
    }

    fn tools() -> Tools {
        let about = K::ABOUT;
        Tools {
            about,
            ..Tools::of::<Op, Query>()
        }
    }

    fn init(ctx: &ExecCtx, _: &[u8]) -> Result<(), Error> {
        offered::<K>(ctx)
    }

    fn upgraded(upgrade: program::Upgrade) -> Result<(), Error> {
        offered::<K>(upgrade.may_wait())
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        executed::<K>(ctx, op)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Form => Reply::Form(Open::of(&K::form())),
            Query::Place { node } => {
                let kept = PLACES.get(ctx, &node)?;
                Reply::Place(kept.map(|kept| Open::of(&shown(node, kept))))
            }
        })
    }
}

/// What halo tells is heard alike whatever a program keeps the bodies in.
struct AnyKind;

impl Placed for AnyKind {
    fn takes_less(ctx: &Ctx, node: Vec<u8>) -> impl Future<Output = Result<(), Error>> + 'static {
        std::future::ready(lost(ctx, node))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Kept {
    pub by: u64,
    pub set_at: u64,
    pub settings: Vec<(String, Setting)>,
    pub label: Option<Label>,
    pub state: State,
}

impl Kept {
    /// What a placement says it tried, so settings changed meanwhile are tried again.
    pub fn told(&self) -> Vec<u8> {
        abi::encode(&self.settings)
    }
}

pub const PLACES: Map<Vec<u8>, Kept> = Map::new("place/");
const TABLES: &[Table] = &[PLACES.table()];

fn offered<K: Kind>(ctx: &ExecCtx) -> Result<(), Error> {
    let form = K::form();
    halo_role::open_lane(ctx, &form.lane, Class::Client)?;
    let title = Some(form.title);
    to_blobs(ctx, &Blobs::Offer { title })
}

fn executed<K: Kind>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    halo_role::signed_by_an_account_or_node(ctx)?;
    match op {
        Op::Set { node, settings } => set::<K>(ctx, node, settings),
        Op::Drop { node } => dropped(ctx, node),
        Op::Tried {
            settings,
            label,
            why,
        } => tried(ctx, settings, label, why),
        Op::Stand { label, stopped } => {
            listed_here(ctx, &label)?;
            to_blobs(ctx, &Blobs::Stand { label, stopped })
        }
        Op::Offer => offered::<K>(ctx),
        Op::Lost { node, .. } => lost(ctx, node),
    }
}

fn shown(node: Vec<u8>, kept: Kept) -> Place {
    let said = |setting: Setting| match setting {
        Setting::Plain(value) => Some(value),
        Setting::Sealed(_) => None,
    };
    let settings = kept.settings.into_iter();
    Place {
        node,
        by: kept.by,
        set_at: kept.set_at,
        label: kept.label,
        state: Open::of(&kept.state),
        settings: settings.map(|(name, value)| (name, said(value))).collect(),
    }
}

fn to_blobs(ctx: &ExecCtx, op: &Blobs) -> Result<(), Error> {
    let blobs = ctx.env().role(abi::role::BLOBS)?.clone();
    ctx.emit(blobs, op, Answered::None);
    Ok(())
}

fn owned(ctx: &ExecCtx, node: &[u8]) -> Result<u64, Error> {
    let sender = ctx.sender_account()?;
    let owner = halo_queue::claimed_owner(ctx, node)?;
    if owner == Some(sender) {
        return Ok(sender);
    }
    let node = abi::hex(node);
    let Some(owner) = owner else {
        return Err(unauthorized(format!(
            "only the owner of node {node} says where it keeps bodies, and nobody owns it: halo's Node answers whether it is listed and which account it asks to claim it"
        )));
    };
    Err(unauthorized(format!(
        "only account {owner}, the owner of node {node}, says where it keeps bodies. {}",
        ctx.ask_account_to_sign(owner, "this op")?
    )))
}

fn set<K: Kind>(
    ctx: &ExecCtx,
    node: Vec<u8>,
    settings: Vec<(String, Setting)>,
) -> Result<(), Error> {
    let by = owned(ctx, &node)?;
    let before = PLACES.get(ctx, &node)?;
    untried(ctx, &node, before.as_ref(), "newer settings came")?;
    let label = before.as_ref().and_then(|kept| kept.label);
    let kept = before.map(|kept| kept.settings).unwrap_or_default();
    let settings = filled(&K::form(), kept, settings)?;
    let state = State::Untried;
    PLACES.put(
        ctx,
        &node,
        &Kept {
            by,
            set_at: ctx.env().height,
            settings,
            label,
            state,
        },
    );
    ctx.ending(Ending::later(&node, None))
}

fn untried(ctx: &ExecCtx, node: &[u8], kept: Option<&Kept>, came: &str) -> Result<(), Error> {
    match kept.map(|kept| &kept.state) {
        Some(State::Untried) => {
            let said = format!("{came} before the node tried the settings");
            ctx.end(&node, WorkEnd::withdrawn(said))
        }
        Some(State::Works | State::Fails(_)) | None => Ok(()),
    }
}

fn dropped(ctx: &ExecCtx, node: Vec<u8>) -> Result<(), Error> {
    owned(ctx, &node)?;
    let Some(kept) = PLACES.get(ctx, &node)? else {
        return Err(not_found("this node keeps no bodies by this program"));
    };
    if let Some(storage) = listed_on(ctx, &kept, &node)? {
        let role = abi::role::BLOBS;
        let unlist = format!(
            "Unlist of {}, as a vote of the role {role}",
            ctx.env().role(role)?
        );
        return Err(wrong_state(format!(
            "the network keeps files in it as {}, and only the validators' vote takes it out. {}",
            storage.name,
            ctx.env().ask_the_voters(&unlist)
        )));
    }
    untried(ctx, &node, Some(&kept), "the place was dropped")?;
    PLACES.remove(ctx, &node);
    Ok(())
}

fn lost(ctx: &ExecCtx, node: Vec<u8>) -> Result<(), Error> {
    if halo_queue::placed_on(ctx, &node)?.is_some() {
        return Ok(());
    }
    let Some(kept) = PLACES.get(ctx, &node)? else {
        return Ok(());
    };
    if let Some(storage) = listed_on(ctx, &kept, &node)? {
        let stopped = Some("its computer no longer runs it".to_owned());
        let label = storage.label;
        to_blobs(ctx, &Blobs::Stand { label, stopped })?;
    }
    if halo_queue::off_the_list(ctx, &node)? {
        untried(ctx, &node, Some(&kept), "the computer left the network")?;
        PLACES.remove(ctx, &node);
    }
    Ok(())
}

/// Every field of the form in its order, as set now or else as before.
pub(crate) fn filled(
    form: &Form,
    before: Vec<(String, Setting)>,
    now: Vec<(String, Setting)>,
) -> Result<Vec<(String, Setting)>, Error> {
    let fields = form.asks();
    let known = |name: &str| fields.iter().any(|field| field.name == name);
    if let Some((name, _)) = now.iter().find(|(name, _)| !known(name)) {
        let names: Vec<&str> = fields.iter().map(|field| field.name.as_str()).collect();
        return Err(invalid(format!(
            "this kind of storage has no {name}: Form says what it asks for, {}",
            names.join(", ")
        )));
    }
    let mut filled = Vec::new();
    for field in &fields {
        let named = |(name, _): &&(String, Setting)| *name == field.name;
        let set = now.iter().find(named).or_else(|| before.iter().find(named));
        let value = match set {
            Some((_, Setting::Plain(_))) if field.secret => {
                Err("is a secret, so it comes sealed to the node's key")
            }
            Some((_, Setting::Sealed(_))) if !field.secret => {
                Err("is no secret, so it comes plain")
            }
            Some((_, Setting::Plain(value))) if value.trim().is_empty() => Err("is empty"),
            Some((_, value)) => Ok(value.clone()),
            None => Err("is not filled in"),
        };
        let value = value.map_err(|why| {
            invalid(format!(
                "{} {why} (settings name it {})",
                field.title, field.name
            ))
        })?;
        filled.push((field.name.clone(), value));
    }
    Ok(filled)
}

fn tried(
    ctx: &ExecCtx,
    settings: [u8; 32],
    label: Option<Label>,
    why: Option<String>,
) -> Result<(), Error> {
    let node = ctx.env().signer()?;
    let Some(kept) = PLACES.get(ctx, &node)? else {
        return Err(not_found("this node keeps no bodies by this program"));
    };
    let too_long = why.as_ref().is_some_and(|why| why.len() > REASON);
    if too_long {
        return Err(invalid(format!("a reason is at most {REASON} bytes")));
    }
    if ctx.sha256(kept.told()) != settings {
        return Err(stale("the settings changed since the node tried these"));
    }
    let elsewhere = kept.label.is_some() && label.is_some() && kept.label != label;
    if elsewhere {
        return Err(invalid("these settings lead to another place than before"));
    }
    let (state, end) = match why {
        Some(why) => {
            let said = format!("the place does not work: {why}");
            (State::Fails(why), WorkEnd::failed(said))
        }
        None if label.is_some() => (State::Works, WorkEnd::done("the place works")),
        None => return Err(invalid("a place that works has a label")),
    };
    if kept.state == State::Untried {
        ctx.end(&node, end)?;
    }
    let label = kept.label.or(label);
    PLACES.put(
        ctx,
        &node,
        &Kept {
            label,
            state,
            ..kept
        },
    );
    Ok(())
}

fn listed_on(ctx: &QueryCtx, kept: &Kept, node: &[u8]) -> Result<Option<Storage>, Error> {
    match &kept.label {
        Some(label) => Ok(listed(ctx, label)?.filter(|storage| storage.node == node)),
        None => Ok(None),
    }
}

fn listed(ctx: &QueryCtx, label: &Label) -> Result<Option<Storage>, Error> {
    let blobs = ctx.env().role(abi::role::BLOBS)?.clone();
    match ctx.query(blobs.clone(), &BlobsQuery::Storages)? {
        BlobsReply::Storages(network) => {
            let network = network
                .read()
                .ok_or_else(|| unexpected_reply(&blobs, "Storages", &network))?;
            let mut listed = network.listed().into_iter().map(|(storage, _)| storage);
            Ok(listed.find(|storage| storage.label == *label))
        }
        other => Err(unexpected_reply(&blobs, "Storages", &other)),
    }
}

fn listed_here(ctx: &ExecCtx, label: &Label) -> Result<(), Error> {
    let node = ctx.env().signer()?;
    let Some(storage) = listed(ctx, label)? else {
        return Err(not_found("the network lists no storage of this label"));
    };
    if storage.node == node {
        return Ok(());
    }
    Err(unauthorized(format!(
        "{} runs on node {}, which alone speaks for it",
        storage.name,
        abi::hex(&storage.node)
    )))
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let on = |node: &[u8]| vec![field("node", Value::Hash(node.to_vec()))];
    let (title, fields) = match op {
        Op::Set { node, .. } => ("Set where a node keeps bodies".to_owned(), on(node)),
        Op::Drop { node } => ("Drop where a node keeps bodies".to_owned(), on(node)),
        Op::Tried { why, .. } => (
            match why {
                Some(_) => "The place does not work".to_owned(),
                None => "The place works".to_owned(),
            },
            vec![field("why", Value::Text(why.clone().unwrap_or_default()))],
        ),
        Op::Stand { label, stopped } => (
            match stopped {
                Some(_) => "Storage stopped".to_owned(),
                None => "Storage works".to_owned(),
            },
            vec![
                field("label", Value::Hash(label.to_vec())),
                field("why", Value::Text(stopped.clone().unwrap_or_default())),
            ],
        ),
        Op::Offer => ("Offer this kind of storage".to_owned(), Vec::new()),
        Op::Lost { node, .. } => (
            "Take in that a node keeps bodies no more".to_owned(),
            on(node),
        ),
    };
    describe::Description { title, fields }
}

#[cfg(test)]
mod tests;
