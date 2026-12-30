//! Which agent runs by which command. The person who approved a command ties to it an agent they manage
//! themselves, and only while they do does it run: nobody else puts an agent on their computer, and
//! nobody else comes to theirs by being handed the agent.
use ::program::within::{call_of, filled_by};
use ::program::{Error, ExecCtx, QueryCtx, unauthorized, unexpected_reply, wrong_state};
use approvals_trait::{Op as Asked, ToSign};
use halo_contract::ApprovedCommand;
use identity_contract::{AsksAccount as _, Kind, Ownership};

use crate::{
    ASKED_FOR, AccountNumber, AskedFor, PageRequest, PageResponse, Stage, TIES, Tie, Tied, turns,
};

pub(crate) fn manager(
    ctx: &QueryCtx,
    agent: AccountNumber,
) -> Result<Option<AccountNumber>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_contract::Query::Profile { number: agent };
    let profile = match ctx.query(identity.clone(), &asked)? {
        identity_contract::Reply::Profile(profile) => profile,
        other => return Err(unexpected_reply(&identity, "Profile", &other)),
    };
    Ok(match profile.map(|profile| profile.kind) {
        Some(Kind::Program { manager, .. }) => Some(manager),
        Some(Kind::User | Kind::System(_) | Kind::Foreign { .. }) | None => None,
    })
}

/// The sender, where they manage the agent.
pub(crate) fn its_manager(
    ctx: &ExecCtx,
    agent: AccountNumber,
    what: &str,
) -> Result<AccountNumber, Error> {
    let by = ctx.sender_account()?;
    let Some(manager) = manager(ctx, agent)? else {
        return Err(unauthorized(format!(
            "account {agent} is no agent, so nobody manages it"
        )));
    };
    if manager == by {
        return Ok(by);
    }
    let ask = ctx.ask_account_to_sign(manager, "this op")?;
    Err(unauthorized(format!(
        "only whoever manages account {agent} {what}. {ask}"
    )))
}

fn approved(ctx: &QueryCtx, node: &[u8], command: &str) -> Result<Option<ApprovedCommand>, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let own = &ctx.env().program;
    let mut after = Some((own.clone(), String::new()));
    loop {
        let asked = halo_contract::Query::Commands {
            node: node.to_vec(),
            after,
            limit: None,
        };
        let (commands, next) = match ctx.query(halo.clone(), &asked)? {
            halo_contract::Reply::Commands { commands, next, .. } => (commands, next),
            other => return Err(unexpected_reply(&halo, "Commands", &other)),
        };
        let ours = commands.iter().filter_map(|found| found.read());
        let mut ours = ours.take_while(|found| found.program == *own);
        let found = ours.find(|found| found.name == command);
        let goes_on = next.as_ref().is_some_and(|(program, _)| program == own);
        if found.is_some() || !goes_on {
            return Ok(found);
        }
        after = next;
    }
}

pub(crate) fn tie(
    ctx: &ExecCtx,
    agent: AccountNumber,
    node: Vec<u8>,
    command: String,
    questions_allowed: bool,
) -> Result<(), Error> {
    let by = its_manager(ctx, agent, "says what it runs by")?;
    let computer = abi::hex(&node);
    let Some(approved) = approved(ctx, &node, &command)? else {
        let own = &ctx.env().program;
        return Err(wrong_state(format!(
            "nobody approved a command named {command:?} for {own} on computer {computer}: whoever owns it does, with halo's ApproveCommand"
        )));
    };
    if approved.by != by {
        let ask = ctx.ask_account_to_sign(approved.by, "this op")?;
        return Err(unauthorized(format!(
            "account {} approved {command:?} on computer {computer}, and an agent runs by it only where they manage that agent and say so. {ask}",
            approved.by
        )));
    }
    identity_contract::in_person_or_agreed(ctx)?;
    let before = TIES.get(ctx, &agent)?;
    let same = before.filter(|before| (before.node == node) & (before.command == command));
    let tie = Tie {
        node,
        command,
        questions_allowed,
        by,
        since: same.map_or(ctx.env().height, |before| before.since),
    };
    TIES.put(ctx, &agent, &tie);
    Ok(())
}

pub(crate) fn untie(ctx: &ExecCtx, agent: AccountNumber) -> Result<(), Error> {
    its_manager(ctx, agent, "takes it off its computer")?;
    TIES.remove(ctx, &agent);
    Ok(())
}

pub(crate) fn page(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Tied>, Error> {
    TIES.range(ctx, page)?
        .try_map(|(agent, tie)| Ok(Tied { agent, tie }))
}

fn answers_anyone(ctx: &QueryCtx, agent: AccountNumber) -> Result<bool, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_contract::Query::Answers { account: agent };
    match ctx.query(identity.clone(), &asked)? {
        identity_contract::Reply::Answers(answers) => Ok(answers == Some(Ownership::Anyone)),
        other => Err(unexpected_reply(&identity, "Answers", &other)),
    }
}

/// Where a turn of the agent runs now, or why it doesn't.
pub(crate) fn runs_by(ctx: &QueryCtx, agent: AccountNumber) -> Result<Tie, Error> {
    let Some(tie) = TIES.get(ctx, &agent)? else {
        return Err(wrong_state(format!(
            "account {agent} runs by no command: whoever manages it says by which, and on which computer (Tie)"
        )));
    };
    if manager(ctx, agent)? != Some(tie.by) {
        return Err(wrong_state(format!(
            "account {agent} is no longer managed by account {}, who let it run on their computer: whoever manages it now says where it runs (Tie)",
            tie.by
        )));
    }
    if answers_anyone(ctx, agent)? {
        return Err(wrong_state(format!(
            "account {agent} answers anyone, and it works on somebody's own computer with their sign-in: name whom it answers first (identity's SetOwnership)"
        )));
    }
    if halo_queue::placed_on(ctx, &tie.node)?.is_none() {
        return Err(wrong_state(format!(
            "computer {} runs {} no more, and account {agent} runs there alone",
            abi::hex(&tie.node),
            ctx.env().program
        )));
    }
    Ok(tie)
}

/// Asks the person who approved a command to approve it with the file that is on their computer now.
/// Whatever they answer, they are not asked for that file again while the same approval stands.
pub(crate) fn changed(ctx: &ExecCtx, id: u64, sha256: [u8; 32]) -> Result<(), Error> {
    let (call, turn) = turns::mine(ctx, id)?;
    if turn.stage != Stage::Handed {
        return Err(wrong_state(format!("the command of turn {id} runs")));
    }
    let handed = turns::handed_of(&call)?;
    let Some(approved) = approved(ctx, &call.node, &handed.command)? else {
        return Ok(());
    };
    let command = (call.node.clone(), handed.command);
    let asks = AskedFor {
        approved_at: approved.at,
        sha256,
    };
    let is_known = ASKED_FOR.get(ctx, &command)?.as_ref() == Some(&asks);
    let is_approved = approved.command.sha256 == Some(sha256);
    if is_known || is_approved {
        return Ok(());
    }
    let seat = filled_by::<Asked>(ctx);
    let Some((seat, from)) = seat.zip(profile_of(ctx, turn.agent)) else {
        return Ok(());
    };
    ASKED_FOR.put(ctx, &command, &asks);
    let why = why(&command.1, approved.command.sha256.is_some());
    let approve = halo_contract::Op::ApproveCommand {
        node: command.0,
        program: approved.program,
        name: approved.name,
        command: halo_contract::Command {
            sha256: Some(sha256),
            ..approved.command
        },
    };
    let to_sign = ToSign {
        program: ctx.env().role(abi::role::HALO)?.clone(),
        op: abi::encode(&approve),
        why,
        signers: vec![approved.by],
        from,
    };
    call_of(ctx, seat, &Asked::AskToSign(to_sign));
    Ok(())
}

fn why(command: &str, had_a_file: bool) -> String {
    match had_a_file {
        true => format!(
            "Let the command {command:?} start on your computer again\nIts file there is another one than you approved, as after an update of its own, so it doesn't start. Approving allows the file as it is now, under all that you approved before. If you didn't update it, look at that computer first. You can take it back at any time."
        ),
        false => format!(
            "Let the command {command:?} start on your computer\nYou approved it before anybody knew which file it is, so nothing has started yet. Your computer has now said which one is there. Approving lets exactly that file start, under all that you approved before. You can take it back at any time."
        ),
    }
}

fn profile_of(ctx: &QueryCtx, agent: AccountNumber) -> Option<String> {
    let chain = messaging_trait::this_chain(ctx)?;
    let identity = ctx.env().role(abi::role::IDENTITY).ok()?.clone();
    let path = ducklink::path(&identity, &[&agent.to_string()])?;
    ducklink::on_chain(&chain.authority(), &path)
}
