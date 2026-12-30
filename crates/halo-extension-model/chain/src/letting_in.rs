//! An agent whose calls no computer takes, though the owner of one that holds an account for them could let
//! it in there. Whoever no model answers can ask nobody, so model puts that to the owner itself, and the
//! call waits. The owner is asked once of an agent, however often it calls and whatever they answer, for
//! as long as model stands on that computer.
use ::program::within::filled_by;
use ::program::{Ctx, Error, ExecCtx, QueryCtx, unauthorized};
use abi::AccountNumber;
use abi::role::halo::PlacementId;
use approvals_trait::{Op as Asked, Target, ToSign, ask_to_sign};
use halo_role as halo;
use identity_role::{AsksAccount as _, CallsAccount as _};
use store::Map;

/// By computer and agent, the slot its owner was asked for.
pub(crate) const ASKED: Map<(Vec<u8>, AccountNumber), PlacementId> = Map::new("asked-to-let-in/");

/// The computer that could answer an agent.
#[derive(Clone)]
pub(crate) struct Yes {
    pub(crate) slot: PlacementId,
    pub(crate) node: Vec<u8>,
    pub(crate) agent: AccountNumber,
}

/// Asks the owner, or says why nobody is asked and what the owner would have to send.
pub(crate) async fn asked(ctx: &Ctx, yes: Yes) -> Result<Option<Error>, Error> {
    let key = (yes.node.clone(), yes.agent);
    if ASKED.get(ctx, &key)? == Some(yes.slot) {
        return Ok(None);
    }
    let Some(from) = asked_from(ctx, &yes)? else {
        return nobody_can_ask(ctx, &yes);
    };
    match ask_to_sign(ctx, to_sign(ctx, &yes, from)?).await {
        Ok(_) => {
            ASKED.put(ctx, &key, &yes.slot);
            Ok(None)
        }
        Err(refused) => {
            let place = place(ctx, &yes)?;
            let why = format!(
                "Nobody could be asked for it: {}. What that owner sends to let it in is halo's Place, {place}",
                refused.message
            );
            Ok(Some(not_let_in(ctx, &yes, &why)?))
        }
    }
}

/// Why the owner is asked for nothing, where this network has no program that puts a request before them.
pub(crate) fn nobody_can_ask(ctx: &QueryCtx, yes: &Yes) -> Result<Option<Error>, Error> {
    if asked_from(ctx, yes)?.is_some() {
        return Ok(None);
    }
    let owner = halo_queue::owner_of(ctx, &yes.node)?;
    let place = place(ctx, yes)?;
    let ask = ctx.ask_account_to_sign(owner, &format!("halo's Place, {place}"))?;
    Ok(Some(not_let_in(ctx, yes, &ask)?))
}

/// The page the owner's request comes from, on a network that has a program to put it before them.
fn asked_from(ctx: &QueryCtx, yes: &Yes) -> Result<Option<String>, Error> {
    Ok(filled_by::<Asked>(ctx).and(profile_of(ctx, yes.agent)?))
}

fn place(ctx: &QueryCtx, yes: &Yes) -> Result<String, Error> {
    halo_queue::letting_in(ctx, &yes.node, &ctx.env().program, &[], yes.agent)
}

fn not_let_in(ctx: &QueryCtx, yes: &Yes, ask: &str) -> Result<Error, Error> {
    Ok(unauthorized(format!(
        "no computer that holds an account for it takes the calls of {} (account {}), and the owner of computer {} says whom it answers. {ask}",
        ctx.called(yes.agent)?,
        yes.agent,
        abi::hex(&yes.node)
    )))
}

fn to_sign(ctx: &QueryCtx, yes: &Yes, from: String) -> Result<ToSign, Error> {
    let program = ctx.env().program.clone();
    let place = halo::Op::Place {
        node: yes.node.clone(),
        does: halo_queue::all_it_does(ctx, &yes.node, &program, &[])?,
        program,
        callers: halo::Callers::Named(vec![yes.agent]),
    };
    Ok(ToSign {
        target: Target::Op {
            program: ctx.env().role(abi::role::HALO)?.clone(),
            op: abi::encode(&place),
        },
        why: why(&ctx.called(yes.agent)?, &yes.node),
        signers: vec![halo_queue::owner_of(ctx, &yes.node)?],
        from,
    })
}

fn why(agent: &str, node: &[u8]) -> String {
    let computer = design::fingerprint(node);
    format!(
        "Let {agent} use the AI accounts on your computer\n{agent} has something to answer and no AI account that answers it: your computer {computer} holds one, and answers only whom you name. Approving lets {agent} use the accounts there from now on, on your plan or your key. If you don't approve, it stays silent until another account here answers it. You can take it off again at any time in Nodes, by Change beside Models on that computer."
    )
}

/// What an agent's calls wait for, in words for whoever looks on.
pub(crate) fn awaited(ctx: &QueryCtx, yes: &Yes) -> Result<String, Error> {
    let owner = halo_queue::owner_of(ctx, &yes.node)?;
    Ok(format!(
        "{} has to let {} use the AI accounts on their computer {}: they are asked for it once, and can say so at any time in Nodes, by Change beside Models there",
        ctx.called(owner)?,
        ctx.called(yes.agent)?,
        design::fingerprint(&yes.node)
    ))
}

fn profile_of(ctx: &QueryCtx, agent: AccountNumber) -> Result<Option<String>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let tail = identity_role::link::account(agent);
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    let path = ducklink::path(&identity, &tail);
    let chain = crosspond_trait::this_chain(ctx);
    let link = chain.zip(path);
    Ok(link.and_then(|(chain, path)| ducklink::on_chain(&chain.authority(), &path)))
}

/// Forgets who was asked about the slot on `node`, up to `limit` a run, once it is off that computer.
pub(crate) fn taken_off(ctx: &ExecCtx, node: &Vec<u8>, limit: u64) -> Result<bool, Error> {
    let asked = ASKED.scan(ctx, ASKED.prefix_of(node).limit(limit))?;
    for (key, _) in &asked {
        ASKED.remove(ctx, key);
    }
    Ok(!asked.is_empty())
}
