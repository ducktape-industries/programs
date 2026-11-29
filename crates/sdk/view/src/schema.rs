//! A program's interface as its live code's schema section packs it, read once per code and kept
//! in the view's store, so a view encodes a query to any program by its names.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use abi::BlobId;
use borsh_json::Interface;

use crate::host::{Error, Host};
use crate::methods::BlobGet;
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

pub type Schemas = Rc<RefCell<BTreeMap<BlobId, Schema>>>;

const KEPT_SCHEMA: &str = "widget-schema/";

pub async fn read(host: &Host, program: &str, schemas: &Schemas) -> Schema {
    let asked = programs_contract::ask::Program(program.to_owned());
    let (_, entry) = host.query(asked).await.map_err(Unread::Refused)?;
    let entry = entry.ok_or(Unread::NoProgram)?;
    if let Some(known) = schemas.borrow().get(&entry.code) {
        return known.clone();
    }
    let key = format!("{KEPT_SCHEMA}{program}");
    let kept = store::get::<(BlobId, Vec<u8>)>(host, &key)
        .await
        .ok()
        .flatten()
        .filter(|(code, _)| *code == entry.code)
        .and_then(|(_, section)| interface_of(&section).ok());
    if let Some(interface) = kept {
        schemas
            .borrow_mut()
            .insert(entry.code, Ok(interface.clone()));
        return Ok(interface);
    }
    let id = match entry.code {
        BlobId::Sha256(digest) => format!("sha256:{}", abi::hex(&digest)),
        BlobId::Sha1(digest) => format!("sha1:{}", abi::hex(&digest)),
    };
    let code = host
        .ask::<BlobGet>(id)
        .await
        .map_err(Unread::Refused)?
        .ok_or(Unread::NoCode)?;
    let section =
        ::program::section::find(&code, ::program::schema::SECTION).ok_or(Unread::NoSchema);
    let interface = section.and_then(|section| {
        let interface = interface_of(section)?;
        store::set(host, &key, Some(&(entry.code, section.to_vec())));
        Ok(interface)
    });
    schemas.borrow_mut().insert(entry.code, interface.clone());
    interface
}

fn interface_of(section: &[u8]) -> Schema {
    let read = Interface::read(section).map_err(|_| Unread::BadSchema)?;
    Ok(Rc::new(read))
}
