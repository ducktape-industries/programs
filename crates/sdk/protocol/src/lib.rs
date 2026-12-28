//! What crosses a link to a protocol role (`crosspond/<name>`): an op written in one version of
//! the role's protocol, the peer it comes from, the records each version is written in, the entry
//! of a program that implements it ([`entry!`]), and [`send`], which writes an op to another network.
use borsh::schema::{BorshSchemaContainer, Declaration, Definition};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use crosspond_contract::LinkId;
use program::{
    AccountNumber, Error, ExecCtx, MessageId, QueryCtx, Reply as Wanted, invalid, not_found,
    unauthorized, unexpected_reply,
};

pub use program;
pub use program::crosspond::{
    Delivered, Entry, EveryLink, PROTOCOL_ROLES, Version, is_protocol_role,
};

#[cfg(not(target_arch = "wasm32"))]
pub mod versions;

/// What a packet to a protocol role carries: the version its op is written in and the op's borsh.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Envelope {
    pub version: Version,
    pub op: Vec<u8>,
}

/// Who a delivery comes from: the link, their account on their network, the account identity
/// issued them here, and the version they wrote in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    pub link: LinkId,
    pub account: AccountNumber,
    pub here: AccountNumber,
    pub version: Version,
}

/// A protocol, by its wire op: the role the op crosses a link to, the answer to it, and each
/// version the two were written in, oldest first, by the sha256 of its record (the baseline JSON
/// of `(Op, Answer)`). Its crate holds beside the op the trait a program implements it by, a method
/// for each op, and the `take` that runs an op by its method.
pub trait Protocol: BorshSerialize + BorshDeserialize + BorshSchema {
    const ROLE: &'static str;
    const VERSIONS: &'static [Version];
    type Answer: BorshSerialize + BorshDeserialize + BorshSchema;

    fn records() -> &'static [&'static [u8]];

    /// Whether any account of the other network may say this op by itself, as a post is its author's.
    /// Every other op is that network's own word, taken only from the program filling the role there.
    fn is_an_accounts_word(&self) -> bool {
        false
    }
}

/// A protocol crate's `take` for one program that implements it.
pub type Take<P> = fn(&ExecCtx, &Peer, P) -> Result<<P as Protocol>::Answer, Error>;

pub fn recorded<P: Protocol>() -> (String, Vec<Vec<u8>>) {
    let records = P::records().iter().map(|record| record.to_vec()).collect();
    (P::ROLE.to_owned(), records)
}

pub fn record<P: Protocol>() -> BorshSchemaContainer {
    BorshSchemaContainer::for_type::<(P, P::Answer)>()
}

pub fn version_of(record: &[u8]) -> Version {
    use sha2::{Digest, Sha256};
    Sha256::digest(record).into()
}

pub fn baseline(schema: &BorshSchemaContainer) -> Result<Vec<u8>, String> {
    let container = BorshSchemaContainer::for_type::<BorshSchemaContainer>();
    let bytes = borsh::to_vec(schema).map_err(|error| error.to_string())?;
    let json = borsh_json::decode(&container, container.declaration(), "interface", &bytes)
        .map_err(|fault| format!("the interface reads as no baseline: {fault}"))?;
    let mut text = serde_json::to_vec_pretty(&in_key_order(json)).map_err(|e| e.to_string())?;
    text.push(b'\n');
    Ok(text)
}

fn in_key_order(value: serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut entries: Vec<(String, serde_json::Value)> = map.into_iter().collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            let sorted = entries
                .into_iter()
                .map(|(key, value)| (key, in_key_order(value)))
                .collect();
            serde_json::Value::Object(sorted)
        }
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.into_iter().map(in_key_order).collect())
        }
        other => other,
    }
}

pub fn from_baseline(text: &[u8]) -> Result<BorshSchemaContainer, String> {
    let container = BorshSchemaContainer::for_type::<BorshSchemaContainer>();
    let json: serde_json::Value = serde_json::from_slice(text).map_err(|e| e.to_string())?;
    let bytes = borsh_json::encode(&container, container.declaration(), "baseline", &json)
        .map_err(|fault| format!("the baseline names no interface: {fault}"))?;
    let schema = BorshSchemaContainer::try_from_slice(&bytes).map_err(|error| error.to_string())?;
    schema
        .validate()
        .map_err(|error| format!("the baseline does not hold together: {error:?}"))?;
    let hollow = schema
        .definitions()
        .find(|(name, _)| only_wraps_itself(&schema, name))
        .map(|(name, _)| name.clone());
    match hollow {
        Some(name) => Err(format!(
            "{name} is only lists and options of itself, so it holds no value"
        )),
        None => Ok(schema),
    }
}

fn wrapped<'a>(schema: &'a BorshSchemaContainer, name: &str) -> Option<&'a Declaration> {
    match schema.get_definition(name)? {
        Definition::Sequence { elements, .. } => Some(elements),
        Definition::Enum { variants, .. } => match variants.as_slice() {
            [(_, none, _), (_, some, held)]
                if (none.as_str(), some.as_str()) == ("None", "Some") =>
            {
                Some(held)
            }
            _ => None,
        },
        _ => None,
    }
}

fn only_wraps_itself(schema: &BorshSchemaContainer, name: &str) -> bool {
    let within = std::iter::successors(wrapped(schema, name), |held| wrapped(schema, held));
    let named = schema.definitions().count();
    within.take(named).any(|held| held == name)
}

fn written_in<P: Protocol>(version: &Version) -> Result<&'static [u8], Error> {
    let at = P::VERSIONS.iter().position(|spoken| spoken == version);
    at.and_then(|at| P::records().get(at).copied())
        .ok_or_else(|| unspoken::<P>(version))
}

fn unspoken<P: Protocol>(version: &Version) -> Error {
    Error::new(
        program::code::UNSUPPORTED,
        format!(
            "{} speaks no version {}",
            P::ROLE,
            abi::hex(version.as_slice())
        ),
    )
}

pub const OP: usize = 0;
pub const ANSWER: usize = 1;

pub fn written(record: &[u8], bytes: &[u8]) -> Result<(), Error> {
    let container = from_baseline(record).map_err(invalid)?;
    borsh_json::decode(&container, container.declaration(), "wire", bytes)
        .map(drop)
        .map_err(|fault| {
            invalid(format!(
                "the bytes are not written in that version: {fault}"
            ))
        })
}

pub fn fits(record: &[u8], part: usize, bytes: &[u8]) -> Result<(), Error> {
    let container = from_baseline(record).map_err(invalid)?;
    let element = part_of(&container, part)?;
    borsh_json::decode(&container, &element, "wire", bytes)
        .map(drop)
        .map_err(|fault| {
            invalid(format!(
                "the bytes are not written in that version: {fault}"
            ))
        })
}

fn part_of(container: &BorshSchemaContainer, part: usize) -> Result<Declaration, Error> {
    match container.get_definition(container.declaration()) {
        Some(Definition::Tuple { elements }) => elements
            .get(part)
            .cloned()
            .ok_or_else(|| invalid("a record is an op and its answer")),
        _ => Err(invalid("a record is an op and its answer")),
    }
}

pub fn opened(bytes: &[u8]) -> Result<Envelope, Error> {
    let unread = || {
        invalid(
            "another network reaches this program only by a protocol it implements, and what came is no op of one",
        )
    };
    let delivered = Delivered::read(bytes).ok_or_else(unread)?;
    abi::open::read(&delivered.op).ok_or_else(unread)
}

pub fn speaks<P: Protocol>(envelope: &Envelope) -> bool {
    P::VERSIONS.contains(&envelope.version)
}

pub fn unheard(envelope: &Envelope, spoken: &[(&str, &[Version])]) -> Error {
    let named = |version: &Version| abi::hex(version.as_slice());
    let spoken: Vec<String> = spoken
        .iter()
        .map(|(role, versions)| {
            let versions: Vec<String> = versions.iter().map(named).collect();
            format!("{role} in {}", versions.join(", "))
        })
        .collect();
    Error::new(
        program::code::UNSUPPORTED,
        format!(
            "this program speaks no protocol in version {}: it speaks {}",
            named(&envelope.version),
            spoken.join("; ")
        ),
    )
}

fn peer_of(ctx: &ExecCtx, here: AccountNumber, version: Version) -> Result<Peer, Error> {
    use identity_contract::{Kind, Query, Reply};
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    match ctx.query::<Query, Reply>(&identity, &Query::Profile { number: here })? {
        Reply::Profile(Some(profile)) => match profile.kind {
            Kind::Foreign { link, account } => Ok(Peer {
                link,
                account,
                here,
                version,
            }),
            _ => Err(unauthorized(format!(
                "account {here} is no account of another network"
            ))),
        },
        Reply::Profile(None) => Err(not_found(format!("no account {here}"))),
        other => Err(unexpected_reply(&identity, "Profile", &other)),
    }
}

/// Refuses an op its sender may not say. Who sent it is crosspond's answer, from the packet it proved,
/// never what the bytes claim.
fn said_by_whom_it_is_for<P: Protocol>(ctx: &ExecCtx, peer: &Peer, op: &P) -> Result<(), Error> {
    if op.is_an_accounts_word() || crosspond_contract::delegated(ctx, P::ROLE)?.is_some() {
        return Ok(());
    }
    Err(unauthorized(format!(
        "link {} says this only through the program filling {} there, not by a plain Send from its account {}",
        peer.link,
        P::ROLE,
        peer.account
    )))
}

pub fn take<P: Protocol>(
    ctx: &ExecCtx,
    here: AccountNumber,
    envelope: Envelope,
    run: Take<P>,
) -> Result<(), Error> {
    let record = written_in::<P>(&envelope.version)?;
    fits(record, OP, &envelope.op)?;
    let op: P = abi::decode(&envelope.op).map_err(program::kernel::error_from)?;
    let peer = peer_of(ctx, here, envelope.version)?;
    said_by_whom_it_is_for(ctx, &peer, &op)?;
    let answered = abi::encode(&run(ctx, &peer, op)?);
    fits(record, ANSWER, &answered)?;
    ctx.set_return_data(answered);
    Ok(())
}

/// The entry of a program that implements the protocols named by their crates, which compiles only
/// for a program with each one's trait: `const CROSSPOND: Option<Entry> =
/// Some(protocol::entry!(Release: release_protocol));`. One that takes a role from every linked
/// network says so over it: `Entry { every_link: &[..], ..protocol::entry!(..) }`.
#[macro_export]
macro_rules! entry {
    ($program:ty: $($protocol:ident),+ $(,)?) => {
        $crate::Entry {
            speaks: &[$((
                <$protocol::Op as $crate::Protocol>::ROLE,
                <$protocol::Op as $crate::Protocol>::VERSIONS,
            )),+],
            records: {
                fn records() -> $crate::program::crosspond::Records {
                    ::std::vec![$($crate::recorded::<$protocol::Op>()),+]
                }
                records
            },
            run: {
                fn run(
                    ctx: &$crate::program::ExecCtx,
                    from: $crate::program::AccountNumber,
                    bytes: &[u8],
                ) -> ::core::result::Result<(), $crate::program::Error> {
                    let envelope = $crate::opened(bytes)?;
                    $(
                        if $crate::speaks::<$protocol::Op>(&envelope) {
                            let run: $crate::Take<$protocol::Op> = $protocol::take::<$program>;
                            return $crate::take(ctx, from, envelope, run);
                        }
                    )+
                    Err($crate::unheard(&envelope, &[$((
                        <$protocol::Op as $crate::Protocol>::ROLE,
                        <$protocol::Op as $crate::Protocol>::VERSIONS,
                    )),+]))
                }
                run
            },
            every_link: &[],
        }
    };
}

/// The newest version of the protocol both ends speak, as far as the other end has proved to
/// crosspond which it speaks. It says how to write there, never whether to: the other network takes
/// what comes or refuses it with its reason.
pub fn common<P: Protocol>(ctx: &QueryCtx, link: LinkId) -> Result<Option<Version>, Error> {
    use crosspond_contract::{Query, Reply};
    let crosspond = ctx.env().role(abi::role::CROSSPOND)?.clone();
    let asked = Query::Heard {
        link,
        role: P::ROLE.to_owned(),
    };
    let heard = match ctx.query::<Query, Reply>(&crosspond, &asked)? {
        Reply::Spoken(heard) => heard.unwrap_or_default(),
        other => return Err(unexpected_reply(&crosspond, "Heard", &other)),
    };
    let newest = P::VERSIONS.iter().rev().find(|ours| heard.contains(ours));
    Ok(newest.copied())
}

/// Whether the version both ends speak has a word for `op`, for a reader that waits until the other end
/// says it: one that has no such word never will.
pub fn can_say<P: Protocol>(ctx: &QueryCtx, link: LinkId, op: &P) -> Result<bool, Error> {
    let Some(version) = common::<P>(ctx, link)? else {
        return Ok(false);
    };
    let record = written_in::<P>(&version)?;
    Ok(fits(record, OP, &abi::encode(op)).is_ok())
}

/// A send of an op in its protocol over a link, for an account of this network, told back with
/// `told` (the sending program's own op prefix) once the other network acks it, carrying the card
/// of each account of this network in `about`.
pub struct Sending<'o, P: Protocol> {
    pub link: LinkId,
    pub op: &'o P,
    pub account: AccountNumber,
    pub told: Option<Vec<u8>>,
    pub about: Vec<AccountNumber>,
}

/// The op in the version both ends speak, or, where none is known or that one has no word for the
/// op, in the oldest that has, which the most networks read.
fn enveloped<P: Protocol>(common: Option<Version>, op: &P) -> Result<Envelope, Error> {
    let bytes = abi::encode(op);
    let mut unwritten = invalid(format!("{} is written in no version", P::ROLE));
    for version in common.into_iter().chain(P::VERSIONS.iter().copied()) {
        match fits(written_in::<P>(&version)?, OP, &bytes) {
            Ok(()) => return Ok(Envelope { version, op: bytes }),
            Err(why) => unwritten = why,
        }
    }
    Err(unwritten)
}

pub fn send<P: Protocol>(ctx: &ExecCtx, sending: Sending<P>) -> Result<MessageId, Error> {
    let Sending {
        link,
        op,
        account,
        told,
        about,
    } = sending;
    let envelope = enveloped(common::<P>(ctx, link)?, op)?;
    let crosspond = ctx.env().role(abi::role::CROSSPOND)?.clone();
    let sent = crosspond_contract::Op::SendAbout {
        to: link,
        port: P::ROLE.to_owned(),
        op: abi::encode(&envelope),
        deadline: None,
        account,
        told,
        about,
    };
    Ok(ctx.emit(crosspond, &sent, Wanted::None))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
