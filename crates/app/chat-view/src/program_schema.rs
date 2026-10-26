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
    let section = custom_section(&code, ::program::schema::SECTION)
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

fn custom_section<'m>(module: &'m [u8], name: &str) -> Option<&'m [u8]> {
    let mut rest = module.strip_prefix(b"\0asm\x01\0\0\0")?;
    while let Some((&id, after)) = rest.split_first() {
        let (size, after) = leb(after)?;
        let body = after.get(..size)?;
        rest = &after[size..];
        if id == 0 {
            let (length, named) = leb(body)?;
            if named.get(..length)? == name.as_bytes() {
                return Some(&named[length..]);
            }
        }
    }
    None
}

fn leb(bytes: &[u8]) -> Option<(usize, &[u8])> {
    let mut value = 0u32;
    for (index, byte) in bytes.iter().take(5).enumerate() {
        value |= u32::from(byte & 0x7f).checked_shl(7 * index as u32)?;
        if byte & 0x80 == 0 {
            return Some((value as usize, &bytes[index + 1..]));
        }
    }
    None
}
