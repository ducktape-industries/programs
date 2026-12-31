//! A program's interface as its live code's schema section packs it, read once per code and kept in
//! the view's store, so a view asks any program a query by its names. What one query needs of it goes
//! with the view's state (`read_for`), or alone is kept where every program is asked it (`part_in`).
//! What its view calls itself and its screens is read of the same code and kept the same way (`screens`).
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::{Deref, Range};
use std::rc::Rc;

use ::program::schema::SECTION;
use abi::BlobId;
use abi::open::{self, Open};
use abi::section::schema::Types;
use borsh::schema::{BorshSchemaContainer, Declaration, Definition, Fields};
use borsh_json::{Fault, Interface};
use futures::FutureExt as _;
use futures::future::{LocalBoxFuture, Shared};
use serde_json::Value;

use crate::asks::{Alike, ReadAt, of_the_host};
use crate::host::{Error, Host, malformed};
use crate::methods::{self, BlobSection, Call, Method as _, NamedQuery, SectionAsk};
use crate::screens::Screens;
use crate::store;
use crate::wire::manifest::MANIFEST_SECTION;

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

/// What one query needs of the interface of the code it was read of: another read of that code is
/// the same.
#[derive(Clone)]
pub struct Part {
    code: BlobId,
    interface: Rc<Interface>,
}

impl Deref for Part {
    type Target = Interface;

    fn deref(&self) -> &Interface {
        &self.interface
    }
}

impl PartialEq for Part {
    fn eq(&self, other: &Self) -> bool {
        self.code == other.code
    }
}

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
    ask_alike(host, program, interface, query, Alike::ToTheByte).await
}

/// `ask`, of a page whose reader passes over the block it was read at: once it stands it is another
/// answer only as it lists otherwise.
pub async fn ask_listing(
    host: &Host,
    program: &str,
    interface: &Interface,
    query: &Value,
) -> Result<Value, Unanswered> {
    let named = query.as_object().and_then(|asked| asked.keys().next());
    let read_at = named.and_then(|name| read_at(interface, name));
    let alike = read_at.map_or(Alike::ToTheByte, Alike::ButForTheBlock);
    ask_alike(host, program, interface, query, alike).await
}

async fn ask_alike(
    host: &Host,
    program: &str,
    interface: &Interface,
    query: &Value,
    alike: Alike,
) -> Result<Value, Unanswered> {
    let body = interface.encode_query(query).map_err(Unanswered::Unfit)?;
    let call = Call {
        target: program.to_owned(),
        body,
    };
    let answer = host.ask_alike::<NamedQuery>(call, alike).await;
    let answer = answer.map_err(Unanswered::Refused)?;
    interface
        .decode_reply(&answer)
        .map_err(Unanswered::Illegible)
}

/// The field of a reply that is the block it was read at, as `program::Ask` has it.
const READ_AT: &str = "height";

/// Where the reply to `query` names that block: none where it names none before what has no length
/// of its own.
fn read_at(interface: &Interface, query: &str) -> Option<ReadAt> {
    let schema = &interface.schema;
    let Definition::Enum {
        tag_width,
        variants,
    } = schema.get_definition(&interface.reply)?
    else {
        return None;
    };
    let mut variants = variants.iter();
    let (tag, _, reply) = variants.find(|(_, name, _)| borsh_json::spelled(name) == query)?;
    let tag_width = usize::from(*tag_width);
    Some(ReadAt {
        variant: tag.to_le_bytes().get(..tag_width)?.to_vec(),
        block: block_in(schema, reply, tag_width)?,
    })
}

/// Where a value that begins `at` this many bytes in names its block, itself or as the one field it
/// has.
fn block_in(schema: &dyn Types, value: &Declaration, at: usize) -> Option<Range<usize>> {
    let Definition::Struct { fields } = schema.get_definition(value)? else {
        return None;
    };
    let fields = match fields {
        Fields::NamedFields(fields) => fields,
        Fields::UnnamedFields(fields) => {
            let [only] = fields.as_slice() else {
                return None;
            };
            return block_in(schema, only, at);
        }
        Fields::Empty => return None,
    };
    let mut from = at;
    for (name, field) in fields {
        let Definition::Primitive(bytes) = schema.get_definition(field)? else {
            return None;
        };
        let block = from..from + usize::from(*bytes);
        if name == READ_AT {
            return Some(block);
        }
        from = block.end;
    }
    None
}

type Reading = Shared<LocalBoxFuture<'static, Schema>>;

/// The interfaces a view has read or is reading, one read per code, held by the view's host so
/// every reader in the view shares it.
#[derive(Clone, Default)]
pub(crate) struct Schemas(Rc<RefCell<BTreeMap<BlobId, Reading>>>);

const KEPT_SCHEMA: &str = "widget-schema/";
const KEPT_PART: &str = "schema-part/";
const KEPT_SCREENS: &str = "view-screens-and-icon/";

pub async fn read(host: &Host, program: &str) -> Schema {
    let code = code_of(host, program).await?;
    whole(host, program, code).await
}

pub async fn read_for(host: &Host, program: &str, query: &str) -> Schema {
    let code = code_of(host, program).await?;
    let asked = methods::encode(&(section_ask(code, SECTION), query.to_owned()));
    let asked = of_the_host(BlobSection::KIND, asked);
    if let Some(section) = host.known(&asked) {
        return interface_of(&section);
    }
    let whole = whole(host, program, code).await?;
    let section = methods::encode(&only(&whole, query));
    let interface = interface_of(&section);
    host.learns(asked, section);
    interface
}

/// The screens of `program`'s view by their names, or of the view listed under that name with no program
/// behind it; none where no view is.
pub(crate) async fn screens(host: &Host, program: &str) -> Result<Option<Screens>, Unread> {
    let code = match code_of(host, program).await {
        Err(Unread::NoProgram) => listed_alone(host, program).await?,
        code => Some(code?),
    };
    let Some(code) = code else {
        return Ok(None);
    };
    screens_in(host, program, code).await
}

async fn screens_in(host: &Host, program: &str, code: BlobId) -> Result<Option<Screens>, Unread> {
    let asked = methods::encode(&(section_ask(code, MANIFEST_SECTION), KEPT_SCREENS.to_owned()));
    let asked = of_the_host(BlobSection::KIND, asked);
    let known = host.known(&asked);
    if let Some(Ok(screens)) = known.map(|known| methods::decode(&known)) {
        return Ok(screens);
    }
    let screens = code_screens(&host.standing_nothing(), program, code).await;
    if let Err(unread) = &screens {
        may_be_read_later(host, unread);
    }
    let screens = screens?;
    host.learns(asked, methods::encode(&screens));
    Ok(screens)
}

pub async fn program_title(host: &Host, program: &str) -> Option<String> {
    let code = code_of(host, program).await.ok()?;
    let view = screens_in(host, program, code).await.ok()??;
    view.title().map(str::to_owned)
}

pub async fn introduction_in(
    host: &Host,
    program: &str,
    code: BlobId,
) -> (Option<(String, String)>, Option<String>) {
    let screens = screens_in(host, program, code).await.ok().flatten();
    let name = screens.as_ref().and_then(|view| {
        let title = view.title()?;
        Some((view.name_in_english().to_owned(), title.to_owned()))
    });
    let about = match screens.as_ref().and_then(Screens::about) {
        Some(about) => Some(about.to_owned()),
        None => program_about(host, code).await,
    };
    (name, about)
}

async fn program_about(host: &Host, code: BlobId) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Description {
        about: String,
    }

    let section = ::program::tools::SECTION;
    let asked = methods::encode(&(section_ask(code, section), "about".to_owned()));
    let asked = of_the_host(BlobSection::KIND, asked);
    if let Some(about) = host.known(&asked) {
        return methods::decode(&about).ok().flatten();
    }
    let bytes = packed(host, code, section).await.ok()?;
    let about = bytes.and_then(|bytes| serde_json::from_slice::<Description>(&bytes).ok());
    let about = about.map(|description| description.about);
    host.learns(asked, methods::encode(&about));
    about
}

async fn listed_alone(host: &Host, name: &str) -> Result<Option<BlobId>, Unread> {
    let named = host.query_where_known(programs_role::ask::Names {
        names: vec![name.to_owned()],
        at_height: None,
    });
    let named = named.await.map_err(Unread::Refused)?.unwrap_or_default();
    let listed = named
        .first()
        .and_then(Open::read)
        .and_then(|name| name.view);
    Ok(listed.map(|listed| listed.view))
}

async fn code_screens(host: &Host, program: &str, code: BlobId) -> Result<Option<Screens>, Unread> {
    let key = format!("{KEPT_SCREENS}{program}");
    let keeps = host.has(methods::Capability::Store);
    if keeps {
        let kept = store::get::<(BlobId, Option<Screens>)>(host, &key).await;
        let kept = kept.ok().flatten().filter(|(kept, _)| *kept == code);
        if let Some((_, screens)) = kept {
            return Ok(screens);
        }
    }
    let manifest = packed(host, code, MANIFEST_SECTION).await?;
    let screens = manifest.and_then(|manifest| Screens::read(&manifest));
    if keeps {
        store::set(host, &key, Some(&(code, screens.clone())));
    }
    Ok(screens)
}

pub async fn part_in(
    host: &Host,
    program: &str,
    code: BlobId,
    query: &str,
) -> Result<Option<Part>, Unread> {
    let alone = host.standing_nothing();
    let key = format!("{KEPT_PART}{query}/{program}");
    let kept = store::get::<(BlobId, Option<Vec<u8>>)>(&alone, &key).await;
    let kept = kept.ok().flatten().filter(|(kept, _)| *kept == code);
    let section = match kept {
        Some((_, section)) => section,
        None => {
            let section = part_of(&alone, code, query).await;
            if let Err(unread) = &section {
                may_be_read_later(host, unread);
            }
            let section = section?;
            store::set(&alone, &key, Some(&(code, section.clone())));
            section
        }
    };
    let interface = section.map(|section| interface_of(&section)).transpose()?;
    Ok(interface.map(|interface| Part { code, interface }))
}

async fn part_of(host: &Host, code: BlobId, query: &str) -> Result<Option<Vec<u8>>, Unread> {
    let whole = match schema_section(host, code).await {
        Ok(section) => interface_of(&section),
        Err(unread) => Err(unread),
    };
    match whole {
        Ok(whole) => Ok(has(&whole, query).then(|| methods::encode(&only(&whole, query)))),
        Err(Unread::NoSchema | Unread::BadSchema) => Ok(None),
        Err(unread) => Err(unread),
    }
}

fn has(interface: &Interface, query: &str) -> bool {
    let queries = interface.schema.get_definition(&interface.query);
    let Some(Definition::Enum { variants, .. }) = queries else {
        return false;
    };
    let mut names = variants.iter().map(|(_, name, _)| name);
    names.any(|name| borsh_json::spelled(name) == query)
}

async fn code_of(host: &Host, program: &str) -> Result<BlobId, Unread> {
    let asked = programs_role::ask::Program(program.to_owned());
    let (_, entry) = host.query(asked).await.map_err(Unread::Refused)?;
    Ok(entry.ok_or(Unread::NoProgram)?.code)
}

async fn whole(host: &Host, program: &str, code: BlobId) -> Schema {
    let schemas = host.schemas();
    let reading = schemas
        .0
        .borrow_mut()
        .entry(code)
        .or_insert_with(|| {
            let (host, program) = (host.standing_nothing(), program.to_owned());
            async move { code_schema(&host, &program, code).await }
                .boxed_local()
                .shared()
        })
        .clone();
    let schema = reading.clone().await;
    if let Err(unread @ (Unread::Refused(_) | Unread::NoCode)) = &schema {
        may_be_read_later(host, unread);
        let mut held = schemas.0.borrow_mut();
        let still_this_read = held.get(&code).is_some_and(|held| held.ptr_eq(&reading));
        if still_this_read {
            held.remove(&code);
        }
    }
    schema
}

fn may_be_read_later(host: &Host, unread: &Unread) {
    host.heard_what_may_change();
    if let Unread::Refused(refusal) = unread {
        host.went_unanswered(refusal);
    }
}

fn section_ask(code: BlobId, name: &str) -> SectionAsk {
    SectionAsk {
        id: match code {
            BlobId::Sha256(digest) => format!("sha256:{}", abi::hex(&digest)),
            BlobId::Sha1(digest) => format!("sha1:{}", abi::hex(&digest)),
        },
        name: name.to_owned(),
    }
}

fn only(interface: &Interface, query: &str) -> BorshSchemaContainer {
    let whole = &interface.schema;
    let mut kept = BTreeMap::new();
    let mut fields = Vec::new();
    let sides = [
        ("op", &interface.op),
        ("query", &interface.query),
        ("reply", &interface.reply),
    ];
    for (side, declared) in sides {
        let definition = whole.get_definition(declared);
        let Some(Definition::Enum {
            tag_width,
            variants,
        }) = definition
        else {
            fields.push((side.to_owned(), declared.clone()));
            continue;
        };
        let mut variants = variants.clone();
        variants.retain(|(_, name, _)| (side != "op") & (borsh_json::spelled(name) == query));
        let its_part = Definition::Enum {
            tag_width: *tag_width,
            variants,
        };
        let named = format!("{side} of {query}");
        fields.push((side.to_owned(), named.clone()));
        kept.insert(named, its_part);
    }
    let of_the_sides = fields.iter().map(|(_, declared)| declared.clone());
    let mut reached: Vec<Declaration> = of_the_sides.collect();
    reached.extend(kept.values().flat_map(named_in));
    while let Some(next) = reached.pop() {
        let held = open::held(&next).or_else(|| open::later(&next));
        reached.extend(held.map(str::to_owned));
        let definition = whole.get_definition(&next);
        let unmet = definition.filter(|_| !kept.contains_key(&next));
        if let Some(definition) = unmet {
            reached.extend(named_in(definition));
            kept.insert(next, definition.clone());
        }
    }
    let root = Definition::Struct {
        fields: Fields::NamedFields(fields),
    };
    kept.insert(whole.declaration().to_owned(), root);
    BorshSchemaContainer::new(whole.declaration().to_owned(), kept)
}

fn named_in(definition: &Definition) -> Vec<Declaration> {
    match definition {
        Definition::Primitive(_) => Vec::new(),
        Definition::Sequence { elements, .. } => vec![elements.clone()],
        Definition::Tuple { elements } => elements.clone(),
        Definition::Enum { variants, .. } => variants.iter().map(|(_, _, of)| of.clone()).collect(),
        Definition::Struct { fields } => match fields {
            Fields::NamedFields(fields) => fields.iter().map(|(_, of)| of.clone()).collect(),
            Fields::UnnamedFields(fields) => fields.clone(),
            Fields::Empty => Vec::new(),
        },
    }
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
    let section = schema_section(host, code).await?;
    let interface = interface_of(&section)?;
    store::set(host, &key, Some(&(code, section)));
    Ok(interface)
}

async fn schema_section(host: &Host, code: BlobId) -> Result<Vec<u8>, Unread> {
    let section = packed(host, code, SECTION).await?;
    section.ok_or(Unread::NoSchema)
}

async fn packed(host: &Host, code: BlobId, name: &str) -> Result<Option<Vec<u8>>, Unread> {
    let sectioned = host.ask::<BlobSection>(section_ask(code, name)).await;
    let sectioned = sectioned.map_err(Unread::Refused)?;
    Ok(sectioned.ok_or(Unread::NoCode)?.section)
}

fn interface_of(section: &[u8]) -> Schema {
    let read = Interface::read(section).map_err(|_| Unread::BadSchema)?;
    Ok(Rc::new(read))
}

#[cfg(test)]
pub(crate) mod tests;
