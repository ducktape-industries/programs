//! What a command asks before a step, as a choice in the approvals role: asked of the person who approved
//! the command, settled in the frame their yes or no applies, and taken back with the turn. The step is
//! taken on that computer, so nobody else allows it, and they only while they manage the agent. Where they
//! agreed ahead to whatever the agent asks of them (identity's `AgreeAhead`), it is answered yes and nobody
//! is asked. Where nobody can allow it, it is answered no. A yes to all of an agent's steps by one command,
//! said ahead, stands here too, and goes to the computer with each turn.
use ::program::within::{call_of, filled_by};
use ::program::{Error, ExecCtx, QueryCtx, not_found, unauthorized, wrong_state};
use approvals_trait::{Choice, Op as Asked, Settled};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::{AsksAccount as _, CallsAccount as _, agreed_to};
use store::Map;

use crate::commands::{self, Place};
use crate::{AccountNumber, FIRST_WORDS, Handed, Op, Question, Stage, TOLD, TURNS, Turn, turns};

/// Who allowed an agent's steps ahead, and the command as they had approved it then. Another file or
/// folder under the same name is another command, which they said nothing of.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Allowed {
    pub by: AccountNumber,
    pub file: String,
    pub folder: String,
}

impl Allowed {
    pub(crate) fn of(place: &Place) -> Allowed {
        let command = &place.command;
        Allowed {
            by: command.by,
            file: command.command.file.clone(),
            folder: command.command.folder.clone(),
        }
    }
}

/// By agent, computer and command.
pub(crate) const ALLOWED: Map<(AccountNumber, Vec<u8>, String), Allowed> = Map::new("questions/");

pub(crate) fn are_allowed(
    ctx: &QueryCtx,
    agent: AccountNumber,
    place: &Place,
) -> Result<bool, Error> {
    let of_this = (agent, place.node.clone(), place.command.name.clone());
    Ok(ALLOWED.get(ctx, &of_this)? == Some(Allowed::of(place)))
}

pub(crate) fn allow(
    ctx: &ExecCtx,
    agent: AccountNumber,
    node: Vec<u8>,
    command: String,
    allowed: bool,
) -> Result<(), Error> {
    let by = commands::its_manager(ctx, agent, "says what becomes of its questions")?;
    if !allowed {
        ALLOWED.remove(ctx, &(agent, node, command));
        return Ok(());
    }
    let computer = abi::hex(&node);
    let Some(approved) = commands::approved(ctx, &node, &command)? else {
        let own = &ctx.env().program;
        return Err(wrong_state(format!(
            "nobody approved a command named {command:?} for {own} on computer {computer}: whoever owns it does, with halo's ApproveCommand"
        )));
    };
    if approved.by != by {
        let ask = ctx.ask_account_to_sign(approved.by, "this op")?;
        return Err(unauthorized(format!(
            "account {} approved {command:?} on computer {computer}, and nobody else allows steps by it. {ask}",
            approved.by
        )));
    }
    identity_contract::in_person_or_agreed(ctx)?;
    let place = Place {
        node,
        command: approved,
    };
    let allowed = Allowed::of(&place);
    ALLOWED.put(ctx, &(agent, place.node, command), &allowed);
    Ok(())
}

const TURN: &str = "turn-";

fn key(id: u64) -> String {
    format!("{TURN}{id}")
}

fn may_allow(ctx: &QueryCtx, handed: &Handed) -> Result<bool, Error> {
    commands::is_whose(ctx, handed.agent, handed.by)
}

/// The agent whose step is asked about under `key`, where agreeing ahead to its requests allows the step.
pub(crate) fn for_whom(ctx: &QueryCtx, key: &str) -> Result<Option<AccountNumber>, Error> {
    let id = key.strip_prefix(TURN).and_then(|id| id.parse().ok());
    let Some(call) = id
        .map(|id| halo_queue::call_of(ctx, id))
        .transpose()?
        .flatten()
    else {
        return Ok(None);
    };
    let handed = turns::handed_of(&call)?;
    Ok(may_allow(ctx, &handed)?.then_some(handed.agent))
}

fn is_agreed(ctx: &QueryCtx, handed: &Handed) -> Result<bool, Error> {
    Ok(may_allow(ctx, handed)? && !agreed_to(ctx, &[handed.by], handed.agent)?.is_empty())
}

fn ask(ctx: &ExecCtx, id: u64, handed: &Handed, question: &Question) -> Result<bool, Error> {
    let can_be_allowed = may_allow(ctx, handed)?;
    let Some(seat) = filled_by::<Asked>(ctx).filter(|_| can_be_allowed) else {
        return Ok(false);
    };
    let who = ctx.called(handed.agent)?;
    let Question { title, shows } = question;
    let choice = Choice {
        key: key(id),
        approve: abi::encode(&Op::Answer { id, yes: true }),
        decline: abi::encode(&Op::Answer { id, yes: false }),
        why: format!(
            "{who} asks: {title}\n{shows}\nA yes lets it do this once, on the computer it runs on. A no tells it so, and it goes on without. It waits until you answer."
        ),
        signers: vec![handed.by],
        from: None,
    };
    call_of(ctx, seat, &Asked::Ask(choice));
    Ok(true)
}

fn settle(ctx: &ExecCtx, id: u64, settled: Settled) {
    if let Some(seat) = filled_by::<Asked>(ctx) {
        let key = key(id);
        call_of(ctx, seat, &Asked::Settle { key, settled });
    }
}

fn tell(ctx: &ExecCtx, node: Vec<u8>, id: u64, agent: AccountNumber, yes: bool, kept: Vec<u8>) {
    let stage = Stage::Told { yes, kept };
    TURNS.put(ctx, &id, &Turn { agent, stage });
    TOLD.insert(ctx, &(node, id));
}

pub(crate) fn asks(
    ctx: &ExecCtx,
    id: u64,
    question: &Question,
    kept: Vec<u8>,
) -> Result<(), Error> {
    let (call, turn) = turns::mine(ctx, id)?;
    if turn.stage != Stage::Begun {
        return Err(wrong_state(format!("turn {id} asks nothing now")));
    }
    FIRST_WORDS.remove(ctx, &id);
    let agent = turn.agent;
    let handed = turns::handed_of(&call)?;
    let is_agreed = is_agreed(ctx, &handed)?;
    if !is_agreed && ask(ctx, id, &handed, question)? {
        let stage = Stage::Asking { kept };
        TURNS.put(ctx, &id, &Turn { agent, stage });
    } else {
        tell(ctx, call.node, id, agent, is_agreed, kept);
    }
    Ok(())
}

pub(crate) fn answer(ctx: &ExecCtx, id: u64, yes: bool) -> Result<(), Error> {
    let open = halo_queue::call_of(ctx, id)?.zip(TURNS.get(ctx, &id)?);
    let Some((call, Turn { agent, stage })) = open else {
        return Err(not_found(format!(
            "turn {id} is over, so nothing waits for this answer"
        )));
    };
    let handed = turns::handed_of(&call)?;
    let by = handed.by;
    if ctx.sender_account()? != by {
        let ask = ctx.ask_account_to_sign(by, "this op")?;
        return Err(unauthorized(format!(
            "account {agent} runs on the computer of account {by}, and nobody else answers what it asks there. {ask}"
        )));
    }
    let Stage::Asking { kept } = stage else {
        return Err(wrong_state(format!(
            "turn {id} waits for no answer: it was answered already"
        )));
    };
    let is_refused = yes && !may_allow(ctx, &handed)?;
    if is_refused {
        return Err(unauthorized(format!(
            "account {by} no longer manages account {agent}, so it allows it nothing more: answer no, and the turn goes on without"
        )));
    }
    if yes {
        identity_contract::in_person_or_agreed(ctx)?;
    }
    tell(ctx, call.node, id, agent, yes, kept);
    let settled = match yes {
        true => Settled::Approved { by },
        false => Settled::Declined { by },
    };
    settle(ctx, id, settled);
    Ok(())
}

pub(crate) fn goes_on(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let (call, turn) = turns::mine(ctx, id)?;
    if !matches!(turn.stage, Stage::Told { .. }) {
        return Err(wrong_state(format!("turn {id} was told no answer")));
    }
    TOLD.remove(ctx, &(call.node, id));
    let stage = Stage::Begun;
    TURNS.put(ctx, &id, &Turn { stage, ..turn });
    Ok(())
}

/// Nobody's answer is needed once the turn is over.
pub(crate) fn over(ctx: &ExecCtx, id: u64, stage: &Stage) {
    if matches!(stage, Stage::Asking { .. }) {
        settle(ctx, id, Settled::TakenBack);
    }
}
