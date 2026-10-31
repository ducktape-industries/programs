//! Destination interfaces shared by program-backed chat features.
use crate::words;
use abi::BlobId;
use borsh_json::Interface;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use view::design;
use view::methods::BlobGet;
use view::{Host, store};
type Schema = Result<Rc<Interface>, String>;
pub(crate) type Schemas = Rc<RefCell<BTreeMap<BlobId, Schema>>>;
const KEPT_SCHEMA: &str = "widget-schema/";
pub(crate) async fn read(host: &Host, program: &str, schemas: &Schemas) -> Schema {
    let reading = |refusal| words::widget_code_unread(program, &design::sentence(&refusal));
    let asked = programs::ask::Program(program.to_owned());
    let (_, entry) = host.query(asked).await.map_err(reading)?;
    let entry = entry.ok_or_else(|| words::widget_no_program(program))?;
    if let Some(known) = schemas.borrow().get(&entry.code) {
        return known.clone();
    }
    let key = format!("{KEPT_SCHEMA}{program}");
    let kept = store::get::<(BlobId, Vec<u8>)>(host, &key)
        .await
        .ok()
        .flatten()
        .filter(|(code, _)| *code == entry.code)
        .and_then(|(_, section)| interface_of(program, &section).ok());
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
        .map_err(reading)?
        .ok_or_else(|| words::widget_no_code(program))?;
    let section = ::program::section::find(&code, ::program::schema::SECTION)
        .ok_or_else(|| words::widget_no_schema(program));
    let interface = section.and_then(|section| {
        let interface = interface_of(program, section)?;
        store::set(host, &key, Some(&(entry.code, section.to_vec())));
        Ok(interface)
    });
    schemas.borrow_mut().insert(entry.code, interface.clone());
    interface
}

fn interface_of(program: &str, section: &[u8]) -> Schema {
    let read = Interface::read(section).map_err(|_| words::widget_bad_schema(program))?;
    Ok(Rc::new(read))
}
