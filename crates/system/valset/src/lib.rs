//! The `valset` program: who validates and who resides on a network. A key enrolls as a
//! resident, by invite or through an open door; the validators' vote changes the rest. A
//! validator votes with its node key, or through the user who manages the program account its
//! node key sits on: any of that user's devices votes for it.
mod announced;
mod asked;
mod kept;
mod links;
mod notices;
mod program;
mod ready;
mod rules;
mod schedule;
mod serving;
mod stands;
#[cfg(test)]
mod tests;
mod together;
mod turns;
mod upgrade;

pub use program::Valset;
pub use valset_contract::*;

/// The ask another program makes of valset, at the program genesis bound to
/// the validators role.
pub fn role(ctx: &::program::QueryCtx, key: &[u8]) -> Result<Option<Role>, ::program::Error> {
    let validators = &ctx.env().role(abi::role::VALIDATORS)?.clone();
    match ctx.query::<Query, Reply>(validators, &Query::Membership { key: key.to_vec() })? {
        Reply::Membership(membership) => Ok(membership.map(|membership| membership.role)),
        other => Err(::program::unexpected_reply(
            validators,
            "Membership",
            &other,
        )),
    }
}

/// An op as a person reads it: a title and its fields. The source of the
/// `ducktape.describe` module this program ships (`make wasm-programs`).
pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Enroll {
            address,
            halo,
            invite,
        } => (
            address
                .as_ref()
                .map_or("Enroll".into(), |address| format!("Enroll · {address}")),
            vec![
                field("address", Value::text(address.as_deref().unwrap_or("none"))),
                field("halo", Value::text(halo)),
                field(
                    "invite",
                    invite.as_ref().map_or(Value::text("none"), |invite| {
                        Value::Key(invite.issuer.clone())
                    }),
                ),
            ],
        ),
        Op::Leave => ("Leave".into(), vec![]),
        Op::SetHalo { halo } => (
            format!("Halo · {halo}"),
            vec![field("halo", Value::text(halo))],
        ),
        Op::ClearHalo => ("No direct halo".into(), vec![]),
        Op::Declare { speaks } => (
            match speaks.is_empty() {
                true => "Declare nothing spoken".into(),
                false => format!("Declare · {}", speaks.join(", ")),
            },
            vec![field("speaks", Value::text(speaks.join(", ")))],
        ),
        Op::WithdrawInvite { nonce } => (
            "Take an invite back".into(),
            vec![field("nonce", Value::bytes(nonce))],
        ),
        Op::Vote(motion) => voted("Vote", motion),
        Op::Unvote(motion) => voted("Take back the vote", motion),
        Op::Carry { role, op } => {
            let motion = Motion::Role {
                role: role.clone(),
                op: op.clone(),
            };
            voted("Send on what passed", &motion)
        }
        Op::Lapse => ("End what can no longer pass".into(), vec![]),
        Op::Tell => ("Tell who still has to vote".into(), vec![]),
        Op::VoteSince { motion, .. } => voted("Vote", motion),
        Op::Ask { motion, note } => {
            let (title, mut fields) = voted("Ask for votes", motion);
            fields.push(field("note", Value::text(note)));
            (title, fields)
        }
        Op::Decline(motion) => voted("Decline to vote", motion),
        Op::TellAsked { .. } => ("Ask who still has to vote".into(), vec![]),
        Op::CarryTogether(parts) => voted("Send on what passed", &Motion::Together(parts.clone())),
        Op::Begun => ("Tell that newer rules began".into(), vec![]),
        Op::ReplaceAsked { motion, .. } => voted("Take back the requests it replaces", motion),
        Op::CarryOn => ("Move valset's older rows on by a page".into(), vec![]),
    };
    describe::Description { title, fields }
}

fn binaries(platforms: &[protocol::Platform]) -> Vec<describe::Field> {
    use describe::{Value, field};
    platforms
        .iter()
        .flat_map(|platform| {
            [("node", &platform.node), ("halo", &platform.halo)].map(|(what, binary)| {
                let digest = binary.blob.digest().to_vec();
                field(&format!("{} {what}", platform.name), Value::Hash(digest))
            })
        })
        .collect()
}

fn built_from(source: Option<&Open<protocol::Source>>) -> Vec<describe::Field> {
    use describe::{Value, field};
    let Some(source) = source else {
        return Vec::new();
    };
    let Some(read) = source.read() else {
        return vec![field("source", Value::bytes(source.bytes()))];
    };
    let inputs = read.inputs.iter();
    [
        field("repository", Value::text(&read.repository)),
        field("commit", Value::Hash(read.commit.digest().to_vec())),
        field("executes up to version", Value::count(read.executes)),
    ]
    .into_iter()
    .chain(inputs.map(|input| field(&input.name, Value::text(&input.value))))
    .collect()
}

fn voted(act: &str, motion: &Motion) -> (String, Vec<describe::Field>) {
    use describe::{Value, field};
    let key = |key: &Vec<u8>| vec![field("key", Value::Key(key.clone()))];
    let (verb, fields) = match motion {
        Motion::Promote { key: promoted } => ("promote".into(), key(promoted)),
        Motion::Demote { key: demoted } => ("demote".into(), key(demoted)),
        Motion::Remove { key: removed } => ("remove".into(), key(removed)),
        Motion::Door { open: true } => ("open the door".into(), vec![]),
        Motion::Door { open: false } => ("close the door".into(), vec![]),
        Motion::Role { role, op } => {
            let to = describe::To::Role(role.clone());
            let op = op.clone();
            return (act.into(), vec![field("op", Value::Op { to, op })]);
        }
        Motion::Queries { policy } => (queries_word(*policy).into(), vec![]),
        Motion::ImportProtocol(proposal) => (
            "record protocol history".into(),
            vec![
                field("terms", Value::text(proposal.terms())),
                field("version", Value::count(proposal.founding.version)),
                field("requested block", Value::count(proposal.requested)),
            ],
        ),
        Motion::Core(core) => (
            format!("adopt the binaries of protocol {}", core.version),
            binaries(&core.platforms),
        ),
        Motion::Web { archive } => ("serve this web app".into(), vec![served(archive)]),
        Motion::WebUpdate(update) => {
            let instead = update.previous.as_ref().map(served);
            let previous = instead.map_or(Value::text("none"), |field| field.value);
            let fields = vec![served(&update.archive), field("in place of", previous)];
            ("serve this web app".into(), fields)
        }
        Motion::Together(parts) => (
            format!("{} changes at once", parts.len()),
            parts.iter().flat_map(|part| of_part(act, part)).collect(),
        ),
        Motion::Setting(Setting::Limits(Some(limits))) => (
            "limit what a run and a block may spend".to_owned(),
            vec![
                field("fuel for a frame", Value::count(limits.fuel)),
                field("memory for a run", Value::count(limits.memory_bytes)),
                field("fuel for a block", Value::count(limits.block_fuel)),
            ],
        ),
        Motion::Setting(Setting::Limits(None)) => (
            "let runs and blocks spend without a limit".to_owned(),
            Vec::new(),
        ),
        Motion::Setting(Setting::MemberCap { members }) => (
            format!("admit at most {members} members"),
            vec![field("members", Value::count(u64::from(*members)))],
        ),
        Motion::Setting(Setting::BlockTime { millis }) => (
            format!("make a block every {millis} ms"),
            vec![field("milliseconds", Value::count(*millis))],
        ),
        Motion::Setting(Setting::PreparationMemory { bytes }) => (
            "bound the memory one new code may take to prepare".to_owned(),
            vec![field("bytes", Value::count(*bytes))],
        ),
        Motion::CoreUpdate(update) => (
            "move every node and halo to a new core".into(),
            match update.read() {
                Some(update) => [field("previous decision", Value::count(update.previous))]
                    .into_iter()
                    .chain(binaries(&update.platforms))
                    .chain(built_from(update.source.0.as_ref()))
                    .collect(),
                None => vec![field("core", Value::bytes(update.bytes()))],
            },
        ),
        Motion::Upgrade(change) => (
            format!("adopt protocol {}", change.next.version),
            activation(change),
        ),
        Motion::UpgradeVouched(change) => (
            format!(
                "adopt protocol {}, which this validator's node executes",
                change.next.version
            ),
            activation(change),
        ),
        Motion::Begin(begin) => (
            format!("adopt protocol {}", begin.version),
            previous(begin.previous).to_vec(),
        ),
    };
    (format!("{act} · {verb}"), fields)
}

fn served(archive: &abi::BlobId) -> describe::Field {
    describe::field("archive", describe::Value::Hash(archive.digest().to_vec()))
}

fn of_part(act: &str, part: &Part) -> Vec<describe::Field> {
    use describe::{Value, field};
    let (_, mut fields) = voted(act, &part.motion());
    if let Part::Role { with, .. } = part {
        let with = with.iter().cloned().map(Value::Program);
        fields.extend(with.map(|program| field("goes with", program)));
    }
    fields
}

fn previous(previous: protocol::Activation) -> [describe::Field; 2] {
    use describe::{Value, field};
    [
        field("previous version", Value::count(previous.version)),
        field("previous start", Value::count(previous.from)),
    ]
}

fn activation(change: &protocol::Upgrade) -> Vec<describe::Field> {
    use describe::{Value, field};
    let begins = field("first block", Value::count(change.next.from));
    previous(change.previous)
        .into_iter()
        .chain([begins])
        .collect()
}

fn queries_word(policy: QueryPolicy) -> &'static str {
    match policy {
        QueryPolicy::Signed => "answer signed queries only",
        QueryPolicy::Open => "answer unsigned queries too",
    }
}
