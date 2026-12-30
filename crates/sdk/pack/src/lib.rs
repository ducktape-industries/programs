//! Packs a program's code with every part its crate wrote, and a founding from packed programs
//! (`found`). It reads files and links no program: a program built in any repository packs with it.

pub mod catalog;
mod found;
pub mod records;
pub mod together;
mod view;

use std::borrow::Cow;
use std::fs;
use std::path::Path;

use abi::began::FIRST;
use borsh::BorshDeserialize;
use borsh::schema::BorshSchemaContainer;
use parts::{Part, Written};
use wasm_encoder::{CustomSection, Encode, Section};
use wasmparser::{Encoding, Parser, Payload, Validator};

use program::asks;
use program::requires;
use program::schema::{Calls, taken_by_trait};
use program::since;
use program::view::{
    ANSWERS_MANIFEST_SECTION, MANIFEST_SECTION, NOTIFIER_MANIFEST_SECTION, WORDS_SECTION,
};

pub use found::{Codes, found, granted, said};
pub use program::schema::diff::delivered as deliveries;
pub use program::schema::diff::{
    Change, Difference, Request, Routes, decoded, differences, met, protocol, sent,
};
pub use program::schema::judge::{RunsAgain, runs_again};
pub use program::source::Source;
pub use view::{Interfaces, View};

use program::answers;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub const VIEW_SECTION: &str = "ducktape.view";
pub const DESCRIBE_SECTION: &str = describe::SECTION;
pub const WARNING_SECTION: &str = describe::WARNING_SECTION;
pub const SOURCE_SECTION: &str = program::source::SECTION;
const CODE_KIND: &str = "program";

pub struct Built {
    pub code: Vec<u8>,
    pub describe: Vec<u8>,
    pub warning: Option<Vec<u8>>,
    pub parts: Written,
    view: Option<view::Read>,
}

impl Built {
    // What a build left in `folder` for the program `name`: `<name>.wasm` and `<name>.describe.wasm`,
    // each `-` written `_` as cargo names them, `<name>.warning.wasm` where its crate `warns` of what
    // an op takes away, every part its crate wrote, and its view with whom that asks.
    pub fn read(folder: &Path, name: &str, view: Option<View>, warns: bool) -> Result<Built> {
        let stem = name.replace('-', "_");
        let warning = warns.then(|| folder.join(format!("{stem}.warning.wasm")));
        let parts = parts::read(folder, name)?;
        let written = |part: Part| parts.iter().find(|(written, _)| *written == part);
        let calls = written(parts::CALLS).map(|(_, calls)| abi::decode::<Calls>(calls));
        let takes = written(parts::SCHEMA).map(|(_, schema)| interface(schema));
        let needs = written(parts::REQUIRES).map(|(_, needs)| requires::read(needs));
        let needs = needs.transpose()?;
        let of_program = view::Rides {
            fills: (needs.as_ref()).map_or_else(Vec::new, |needs| needs.fills.clone()),
            program: needs.and_then(|needs| needs.id),
            calls: calls.transpose()?.unwrap_or_default(),
            takes: (takes.transpose()?)
                .map_or_else(Vec::new, |takes| taken_by_trait(&takes.schema)),
        };
        let view = view.map(|view| view.read(&of_program)).transpose()?;
        Ok(Built {
            code: read(&folder.join(format!("{stem}.wasm")))?,
            describe: read(&folder.join(format!("{stem}.describe.wasm")))?,
            warning: warning.as_deref().map(read).transpose()?,
            parts,
            view,
        })
    }

    pub fn pack(&self, source: Option<&Source>) -> Result<Vec<u8>> {
        let mut packed = self.code.clone();
        if let Some(view) = &self.view {
            packed = embed_view(&packed, &view.code)?;
            packed = embed_section(&packed, asks::SECTION, &abi::encode(&view.asks))?;
        }
        packed = embed_describe(&packed, &self.describe)?;
        if let Some(warning) = &self.warning {
            packed = embed_warning(&packed, warning)?;
        }
        for (part, bytes) in &self.parts {
            packed = embed_part(&packed, *part, bytes)?;
        }
        packed = embed_since(&packed, &self.code)?;
        match source {
            Some(source) => embed_source(&packed, source),
            None => Ok(packed),
        }
    }
}

/// The code of a view with no program behind it, with whom it asks.
pub fn alone(view: View, source: Option<&Source>) -> Result<Vec<u8>> {
    let view = view.read(&view::Rides::default())?;
    let packed = embed_section(&view.code, asks::SECTION, &abi::encode(&view.asks))?;
    match source {
        Some(source) => embed_source(&packed, source),
        None => Ok(packed),
    }
}

fn read(path: &Path) -> Result<Vec<u8>> {
    Ok(fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?)
}

pub fn code_id(code: &[u8]) -> Result<abi::BlobId> {
    let framed = blob::frame(CODE_KIND, code).map_err(|refusal| refusal.sentence)?;
    let entry = blob::contract::Entry::of(&framed).ok_or("the framed code does not parse")?;
    Ok(entry.id)
}

pub fn validate(bytes: &[u8]) -> Result<()> {
    let module = matches!(
        Parser::new(0).parse_all(bytes).next(),
        Some(Ok(Payload::Version {
            encoding: Encoding::Module,
            ..
        }))
    );
    if !module {
        return Err("expected a core WebAssembly module".into());
    }
    Validator::new().validate_all(bytes)?;
    Ok(())
}

pub fn strip_section(program: &[u8], name: &str) -> Result<Vec<u8>> {
    validate(program)?;
    let mut output = Vec::with_capacity(program.len());
    let mut keep = 0;
    let mut section_start = 8;
    for payload in Parser::new(0).parse_all(program) {
        let payload = payload?;
        let Some((_, range)) = payload.as_section() else {
            continue;
        };
        let named = matches!(&payload, Payload::CustomSection(s) if s.name() == name);
        if named {
            output.extend_from_slice(&program[keep..section_start]);
            keep = range.end;
        }
        section_start = range.end;
    }
    output.extend_from_slice(&program[keep..]);
    Ok(output)
}

pub fn embed_view(program: &[u8], view: &[u8]) -> Result<Vec<u8>> {
    validate(view)?;
    let mut packed = embed_section(program, VIEW_SECTION, view)?;
    for beside in [
        MANIFEST_SECTION,
        NOTIFIER_MANIFEST_SECTION,
        ANSWERS_MANIFEST_SECTION,
        WORDS_SECTION,
    ] {
        packed = match section(view, beside)? {
            Some(text) => embed_section(&packed, beside, &text)?,
            None => strip_section(&packed, beside)?,
        };
    }
    Ok(packed)
}

pub fn embed_describe(program: &[u8], module: &[u8]) -> Result<Vec<u8>> {
    pure(module, "describe")?;
    embed_section(program, DESCRIBE_SECTION, module)
}

pub fn embed_warning(program: &[u8], module: &[u8]) -> Result<Vec<u8>> {
    pure(module, "warning")?;
    embed_section(program, WARNING_SECTION, module)
}

fn pure(module: &[u8], shape: &str) -> Result<()> {
    validate(module)?;
    for payload in Parser::new(0).parse_all(module) {
        if let Payload::ImportSection(imports) = payload?
            && imports.count() > 0
        {
            return Err(format!("a {shape} module imports nothing").into());
        }
    }
    Ok(())
}

pub fn embed_part(program: &[u8], part: Part, bytes: &[u8]) -> Result<Vec<u8>> {
    parts::check(part, bytes)?;
    match bytes.is_empty() {
        true => Ok(program.to_vec()),
        false => embed_section(program, part.section, bytes),
    }
}

// Writes the protocol version the host calls of `code` run since, where not every version has them.
fn embed_since(program: &[u8], code: &[u8]) -> Result<Vec<u8>> {
    let version = since::of(code).ok_or(
        "the code holds no version mark: it asks its host nothing through the program SDK, \
         or its build dropped the marks",
    )?;
    match version > FIRST {
        true => embed_section(program, since::SECTION, &abi::encode(&version)),
        false => Ok(program.to_vec()),
    }
}

// Stamps `program` as built from `source`: a full commit id, never a branch or a short id.
pub fn embed_source(program: &[u8], source: &Source) -> Result<Vec<u8>> {
    let commit = &source.commit;
    let hex = commit
        .bytes()
        .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    if !(hex && matches!(commit.len(), 40 | 64)) {
        return Err(
            format!("{commit:?} is no full commit id: 40 or 64 lowercase hex digits").into(),
        );
    }
    embed_section(program, SOURCE_SECTION, &abi::encode(source))
}

// The payload of the first custom section called `name` in `module`.
pub fn section(module: &[u8], name: &str) -> Result<Option<Vec<u8>>> {
    for payload in Parser::new(0).parse_all(module) {
        if let Payload::CustomSection(custom) = payload?
            && custom.name() == name
        {
            return Ok(Some(custom.data().to_vec()));
        }
    }
    Ok(None)
}

// A program's interface and where its code was built from, read from its code (a module, by
// its schema and source sections) or from a schema its crate wrote.
pub struct Interface {
    pub schema: BorshSchemaContainer,
    pub code: bool,
    pub source: Option<Source>,
    pub answers: Routes,
}

pub fn interface(bytes: &[u8]) -> Result<Interface> {
    let written = |schema| Interface {
        schema,
        code: false,
        source: None,
        answers: Routes::new(),
    };
    if bytes.starts_with(b"{") {
        return Ok(written(protocol::from_baseline(bytes)?));
    }
    if !bytes.starts_with(b"\0asm") {
        return Ok(written(BorshSchemaContainer::try_from_slice(bytes)?));
    }
    let schema = section(bytes, parts::SCHEMA.section)?
        .ok_or_else(|| format!("the code carries no {} section", parts::SCHEMA.section))?;
    let source = match section(bytes, SOURCE_SECTION)? {
        Some(stamp) => Some(abi::decode::<Source>(&stamp)?),
        None => None,
    };
    let answers = match section(bytes, answers::SECTION)? {
        Some(routes) => answers::read(&routes)?,
        None => Routes::new(),
    };
    Ok(Interface {
        schema: BorshSchemaContainer::try_from_slice(&schema)?,
        code: true,
        source,
        answers,
    })
}

// The shape of a delivery, read from a program's code or from the part its crate wrote; `None` for
// one that neither hands nor takes any.
pub fn delivered(bytes: &[u8]) -> Result<Option<BorshSchemaContainer>> {
    let recorded = match bytes.starts_with(b"\0asm") {
        true => section(bytes, parts::DELIVERED.section)?,
        false => Some(bytes.to_vec()),
    };
    let recorded = recorded.filter(|recorded| !recorded.is_empty());
    Ok(recorded
        .map(|recorded| BorshSchemaContainer::try_from_slice(&recorded))
        .transpose()?)
}

fn embed_section(program: &[u8], name: &str, payload: &[u8]) -> Result<Vec<u8>> {
    let mut output = strip_section(program, name)?;
    let section = CustomSection {
        name: Cow::Borrowed(name),
        data: Cow::Borrowed(payload),
    };
    output.push(section.id());
    section.encode(&mut output);
    Ok(output)
}
