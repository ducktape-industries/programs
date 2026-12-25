//! A program's interface as its live code's schema section packs it, read once per code and kept
//! in the view's store, so a view asks any program a query by its names.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use abi::BlobId;
use borsh_json::{Fault, Interface};
use futures::FutureExt as _;
use futures::future::{LocalBoxFuture, Shared};
use serde_json::Value;

use crate::host::{Error, Host, malformed};
use crate::methods::{BlobSection, Call, NamedQuery, SectionAsk};
use crate::store;

/// Why a program's interface did not read.
#[derive(Clone, Debug)]
pub enum Unread {
    /// The host refused a read on the way.
    Refused(Error),
    /// No program runs under the name.
    NoProgram,
    /// The program's code is held nowhere the host reads.
    NoCode,
    /// Its code packs no schema section.
    NoSchema,
    /// Its schema section does not read as an interface.
    BadSchema,
}

pub type Schema = Result<Rc<Interface>, Unread>;

/// Why a question written by a program's interface has no answer.
#[derive(Clone, Debug)]
pub enum Unanswered {
    /// The program has no such query.
    Unfit(Fault),
    /// The host or the program refused it.
    Refused(Error),
    /// The answer does not read by the interface.
    Illegible(Fault),
}

impl From<Unanswered> for Error {
    fn from(unanswered: Unanswered) -> Self {
        match unanswered {
            Unanswered::Refused(refusal) => refusal,
            Unanswered::Unfit(fault) | Unanswered::Illegible(fault) => malformed(fault.to_string()),
        }
    }
}

/// What `program` answers `query`, both as its interface names them.
pub async fn ask(
    host: &Host,
    program: &str,
    interface: &Interface,
    query: &Value,
) -> Result<Value, Unanswered> {
    let body = interface.encode_query(query).map_err(Unanswered::Unfit)?;
    let call = Call {
        target: program.to_owned(),
        body,
    };
    let answer = host.ask::<NamedQuery>(call).await;
    let answer = answer.map_err(Unanswered::Refused)?;
    interface
        .decode_reply(&answer)
        .map_err(Unanswered::Illegible)
}

type Reading = Shared<LocalBoxFuture<'static, Schema>>;

/// The interfaces a view has read or is reading, one read per code, held by the view's host so
/// every reader in the view shares it.
#[derive(Clone, Default)]
pub(crate) struct Schemas(Rc<RefCell<BTreeMap<BlobId, Reading>>>);

const KEPT_SCHEMA: &str = "widget-schema/";

pub async fn read(host: &Host, program: &str) -> Schema {
    let schemas = host.schemas();
    let asked = programs_contract::ask::Program(program.to_owned());
    let (_, entry) = host.query(asked).await.map_err(Unread::Refused)?;
    let entry = entry.ok_or(Unread::NoProgram)?;
    let reading = schemas
        .0
        .borrow_mut()
        .entry(entry.code)
        .or_insert_with(|| {
            let (host, program) = (host.standing_nothing(), program.to_owned());
            async move { code_schema(&host, &program, entry.code).await }
                .boxed_local()
                .shared()
        })
        .clone();
    let schema = reading.clone().await;
    let asks_again = matches!(schema, Err(Unread::Refused(_) | Unread::NoCode));
    if asks_again {
        host.heard_what_may_change();
        let mut held = schemas.0.borrow_mut();
        let still_this_read = held
            .get(&entry.code)
            .is_some_and(|held| held.ptr_eq(&reading));
        if still_this_read {
            held.remove(&entry.code);
        }
    }
    schema
}

async fn code_schema(host: &Host, program: &str, code: BlobId) -> Schema {
    let key = format!("{KEPT_SCHEMA}{program}");
    let kept = store::get::<(BlobId, Vec<u8>)>(host, &key)
        .await
        .ok()
        .flatten()
        .filter(|(kept_code, _)| *kept_code == code)
        .and_then(|(_, section)| interface_of(&section).ok());
    if let Some(interface) = kept {
        return Ok(interface);
    }
    let id = match code {
        BlobId::Sha256(digest) => format!("sha256:{}", abi::hex(&digest)),
        BlobId::Sha1(digest) => format!("sha1:{}", abi::hex(&digest)),
    };
    let asked = SectionAsk {
        id,
        name: ::program::schema::SECTION.to_owned(),
    };
    let sectioned = host
        .ask::<BlobSection>(asked)
        .await
        .map_err(Unread::Refused)?
        .ok_or(Unread::NoCode)?;
    let section = sectioned.section.ok_or(Unread::NoSchema)?;
    let interface = interface_of(&section)?;
    store::set(host, &key, Some(&(code, section)));
    Ok(interface)
}

fn interface_of(section: &[u8]) -> Schema {
    let read = Interface::read(section).map_err(|_| Unread::BadSchema)?;
    Ok(Rc::new(read))
}

#[cfg(test)]
pub(crate) mod tests;
