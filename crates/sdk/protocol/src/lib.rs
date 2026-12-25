//! What crosses a link to a protocol role (`crosspond/<name>`): an op written in one version of
//! the role's protocol, the peer it comes from, the records each version is written in, the entry
//! a program takes another network's deliveries by ([`entry!`]), and [`send`].
use borsh::schema::{BorshSchemaContainer, Declaration, Definition};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use crosspond_contract::LinkId;
use program::{
    AccountNumber, Error, ExecCtx, MessageId, Need, QueryCtx, Reply as Wanted, invalid, not_found,
    unauthorized, unexpected_reply,
};

pub use program;
pub use program::crosspond::{Delivered, Entry, PROTOCOL_ROLES, Version, is_protocol_role};

#[cfg(not(target_arch = "wasm32"))]
pub mod versions;

/// What a packet to a protocol role carries: the version its op is written in and the op's borsh.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Envelope {
    pub version: Version,
    pub op: Vec<u8>,
}

/// Who a delivery comes from: the link, their account on their network, the account identity
/// issued them here, the version they wrote in, and the role it came through there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    pub link: LinkId,
    pub account: AccountNumber,
    pub here: AccountNumber,
    pub version: Version,
    pub via: Option<String>,
}

/// A protocol: its role, its wire op and the answer to it, and each version it was written in,
/// oldest first, by the sha256 of its record (the baseline JSON of `(Op, Answer)`).
pub trait Protocol {
    const ROLE: &'static str;
    const VERSIONS: &'static [Version];
    type Op: BorshSerialize + BorshDeserialize + BorshSchema;
    type Answer: BorshSerialize + BorshDeserialize + BorshSchema;

    fn records() -> &'static [&'static [u8]];
}

/// What a program that fills a protocol role does with each op a peer sends in it.
pub trait Speaks<P: Protocol> {
    fn take(ctx: &ExecCtx, peer: &Peer, op: P::Op) -> Result<P::Answer, Error>;

    fn needs(_ctx: &QueryCtx, _peer: &Peer, _op: &P::Op) -> Result<Vec<Need>, Error> {
        Ok(Vec::new())
    }
}

pub fn recorded<P: Protocol>() -> (String, Vec<Vec<u8>>) {
    let records = P::records().iter().map(|record| record.to_vec()).collect();
    (P::ROLE.to_owned(), records)
}

pub fn record<P: Protocol>() -> BorshSchemaContainer {
    BorshSchemaContainer::for_type::<(P::Op, P::Answer)>()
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

pub fn opened(bytes: &[u8]) -> Result<(Option<String>, Envelope), Error> {
    let unread = || invalid("what crosspond handed over does not read");
    let Delivered { via, op } = Delivered::read(bytes).ok_or_else(unread)?;
    let envelope = abi::open::read(&op).ok_or_else(unread)?;
    Ok((via, envelope))
}

pub fn speaks<P: Protocol>(envelope: &Envelope) -> bool {
    P::VERSIONS.contains(&envelope.version)
}

pub fn unheard(envelope: &Envelope) -> Error {
    Error::new(
        program::code::UNSUPPORTED,
        format!(
            "this program speaks no protocol in version {}",
            abi::hex(envelope.version.as_slice())
        ),
    )
}

pub fn peer_of(
    ctx: &QueryCtx,
    here: AccountNumber,
    via: Option<String>,
    version: Version,
) -> Result<Peer, Error> {
    use identity_contract::{Kind, Query, Reply};
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    match ctx.query::<Query, Reply>(&identity, &Query::Profile { number: here })? {
        Reply::Profile(Some(profile)) => match profile.kind {
            Kind::Foreign { link, account } => Ok(Peer {
                link,
                account,
                here,
                version,
                via,
            }),
            _ => Err(unauthorized(format!(
                "account {here} is no account of another network"
            ))),
        },
        Reply::Profile(None) => Err(not_found(format!("no account {here}"))),
        other => Err(unexpected_reply(&identity, "Profile", &other)),
    }
}

pub fn take<M: Speaks<P>, P: Protocol>(
    ctx: &ExecCtx,
    here: AccountNumber,
    via: Option<String>,
    envelope: Envelope,
) -> Result<(), Error> {
    let record = written_in::<P>(&envelope.version)?;
    fits(record, OP, &envelope.op)?;
    let op: P::Op = abi::decode(&envelope.op).map_err(program::kernel::error_from)?;
    let peer = peer_of(ctx, here, via, envelope.version)?;
    let answered = abi::encode(&M::take(ctx, &peer, op)?);
    fits(record, ANSWER, &answered)?;
    ctx.set_return_data(answered);
    Ok(())
}

pub fn judge<M: Speaks<P>, P: Protocol>(
    ctx: &QueryCtx,
    here: AccountNumber,
    via: Option<String>,
    envelope: Envelope,
) -> Result<Vec<Need>, Error> {
    let op: P::Op = abi::decode(&envelope.op).map_err(program::kernel::error_from)?;
    let peer = peer_of(ctx, here, via, envelope.version)?;
    M::needs(ctx, &peer, &op)
}

/// The entry of a program that speaks the protocols named: `const CROSSPOND: Option<Entry> =
/// Some(protocol::entry!(Release: release_protocol::Release));`.
#[macro_export]
macro_rules! entry {
    ($program:ty: $($protocol:ty),+ $(,)?) => {
        $crate::Entry {
            speaks: &[$((
                <$protocol as $crate::Protocol>::ROLE,
                <$protocol as $crate::Protocol>::VERSIONS,
            )),+],
            records: {
                fn records() -> $crate::program::crosspond::Records {
                    ::std::vec![$($crate::recorded::<$protocol>()),+]
                }
                records
            },
            run: {
                fn run(
                    ctx: &$crate::program::ExecCtx,
                    from: $crate::program::AccountNumber,
                    bytes: &[u8],
                ) -> ::core::result::Result<(), $crate::program::Error> {
                    let (via, envelope) = $crate::opened(bytes)?;
                    $(
                        if $crate::speaks::<$protocol>(&envelope) {
                            return $crate::take::<$program, $protocol>(ctx, from, via, envelope);
                        }
                    )+
                    Err($crate::unheard(&envelope))
                }
                run
            },
            needs: {
                fn needs(
                    ctx: &$crate::program::QueryCtx,
                    from: $crate::program::AccountNumber,
                    bytes: &[u8],
                ) -> ::core::result::Result<
                    ::std::vec::Vec<$crate::program::Need>,
                    $crate::program::Error,
                > {
                    let (via, envelope) = $crate::opened(bytes)?;
                    $(
                        if $crate::speaks::<$protocol>(&envelope) {
                            return $crate::judge::<$program, $protocol>(ctx, from, via, envelope);
                        }
                    )+
                    Err($crate::unheard(&envelope))
                }
                needs
            },
        }
    };
}

pub fn heard<P: Protocol>(ctx: &QueryCtx, link: LinkId) -> Result<Vec<Version>, Error> {
    use crosspond_contract::{Query, Reply};
    let crosspond = ctx.env().role(abi::role::CROSSPOND)?.clone();
    let asked = Query::Heard {
        link,
        role: P::ROLE.to_owned(),
    };
    match ctx.query::<Query, Reply>(&crosspond, &asked)? {
        Reply::Spoken(heard) => Ok(heard.unwrap_or_default()),
        other => Err(unexpected_reply(&crosspond, "Heard", &other)),
    }
}

pub fn chosen<P: Protocol>(heard: &[Version]) -> Option<Version> {
    P::VERSIONS
        .iter()
        .rev()
        .find(|ours| heard.contains(ours))
        .copied()
}

/// A send of an op in a protocol over a link, for an account of this network, told back with
/// `told` (the sending program's own op prefix) once the other network acks it, carrying the card
/// of each account of this network in `about`.
pub struct Sending<'o, P: Protocol> {
    pub link: LinkId,
    pub op: &'o P::Op,
    pub account: AccountNumber,
    pub told: Option<Vec<u8>>,
    pub about: Vec<AccountNumber>,
}

fn no_shared_version(heard: &[Version], link: LinkId, role: &str) -> String {
    match heard.is_empty() {
        true => format!(
            "the network over link {link} has not told what it speaks for {role} yet. It is asked once this network takes {role} from that link, and takes this network's packets once it takes {role} from its own end: whoever sets crosspond's ports (its Holder) names the link in Port {{ role, from }}, on each of the two networks. The answer comes some blocks later (crosspond Hears)"
        ),
        false => format!(
            "the network over link {link} speaks no version of {role} that this program speaks: one of the two networks runs too old a program for the role, and puts the newer one up first"
        ),
    }
}

fn enveloped<P: Protocol>(heard: &[Version], link: LinkId, op: &P::Op) -> Result<Envelope, Error> {
    let Some(version) = chosen::<P>(heard) else {
        return Err(Error::new(
            program::code::NOT_YET,
            no_shared_version(heard, link, P::ROLE),
        ));
    };
    let record = written_in::<P>(&version)?;
    let bytes = abi::encode(op);
    fits(record, OP, &bytes)?;
    Ok(Envelope { version, op: bytes })
}

pub fn untold<P: Protocol>(
    ctx: &QueryCtx,
    link: LinkId,
    op: &P::Op,
) -> Result<Option<Error>, Error> {
    let heard = heard::<P>(ctx, link)?;
    Ok(enveloped::<P>(&heard, link, op).err())
}

pub fn send<P: Protocol>(ctx: &ExecCtx, sending: Sending<P>) -> Result<MessageId, Error> {
    let Sending {
        link,
        op,
        account,
        told,
        about,
    } = sending;
    let heard = heard::<P>(ctx, link)?;
    let envelope = enveloped::<P>(&heard, link, op)?;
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
