//! What a program's code carries beside it: each part a file its crate writes, `<name>.<part>`, and a
//! custom section of its packed code. A writer writes every one of [`PARTS`] and a packer reads
//! every one, so a part added here is carried by every program, in whichever repository it is built.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use borsh::BorshDeserialize;
use borsh::schema::BorshSchemaContainer;
use borsh_json::tools;
use program::Program;
use program::crosspond::{self, Records, Spoken};
use program::ends;
use program::requires;
use program::schema;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub name: &'static str,
    pub section: &'static str,
}

const fn part(name: &'static str, section: &'static str) -> Part {
    Part { name, section }
}

pub const SCHEMA: Part = part("schema", schema::SECTION);
pub const TOOLS: Part = part("tools", program::tools::SECTION);
pub const FLUSHES: Part = part("flushes", "ducktape.flushes");
pub const ANYONE: Part = part("anyone", abi::section::anyone::SECTION);
pub const PROTOCOLS: Part = part("protocols", crosspond::SECTION);
pub const RECORDS: Part = part("records", crosspond::RECORDS_SECTION);
pub const DELIVERED: Part = part("delivered", crosspond::DELIVERED_SECTION);
pub const CALLS: Part = part("calls", schema::CALLS_SECTION);
pub const GUIDE: Part = part("guide", program::tools::GUIDE_SECTION);

pub const REQUIRES: Part = part("requires", requires::SECTION);
pub const TOOL_FILES: Part = part("tool-files", program::tools::FILES_SECTION);

pub const PARTS: [Part; 11] = [
    SCHEMA, TOOLS, FLUSHES, ANYONE, PROTOCOLS, RECORDS, DELIVERED, CALLS, GUIDE, REQUIRES,
    TOOL_FILES,
];

pub type Written = Vec<(Part, Vec<u8>)>;

pub fn of<P: Program>(guide: &str) -> Result<Written, String>
where
    P::Op: borsh::BorshSchema,
    P::Query: borsh::BorshSchema,
    P::Reply: borsh::BorshSchema,
{
    ends::<P>()?;
    let (schema, tools) = tools::sections_of(&schema::interface::<P>(), &schema::tools::<P>())?;
    let written = PARTS.map(|part| {
        let bytes = match part {
            SCHEMA => schema.clone(),
            TOOLS => tools.clone(),
            FLUSHES => schema::flushes::<P>(),
            ANYONE => schema::anyone::<P>(),
            PROTOCOLS => some(crosspond::spoken::<P>()),
            RECORDS => some(crosspond::records::<P>()),
            DELIVERED => {
                crosspond::delivered::<P>().map_or_else(Vec::new, |shape| abi::encode(&shape))
            }
            CALLS => abi::encode(&calls::<P>()?),
            GUIDE => guide.as_bytes().to_vec(),
            REQUIRES => requires::write(&requires::of::<P>()),
            TOOL_FILES => some(P::TOOL_FILES.to_vec()),
            Part { name, .. } => return Err(format!("nothing writes the part {name}")),
        };
        check(part, &bytes)?;
        Ok((part, bytes))
    });
    written.into_iter().collect()
}

// The whole `main` of a program crate's `interface` example, `cargo run --example interface FOLDER`:
// writes every part of the program into FOLDER for tools/pack.sh.
#[macro_export]
macro_rules! interface {
    ($program:ty) => {
        fn main() -> std::process::ExitCode {
            $crate::main::<$program>(env!("CARGO_MANIFEST_DIR"))
        }
    };
}

// `home` is the crate's folder, whose README.md is the program's guide.
pub fn main<P: Program>(home: &str) -> ExitCode
where
    P::Op: borsh::BorshSchema,
    P::Query: borsh::BorshSchema,
    P::Reply: borsh::BorshSchema,
{
    let Some(folder) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: interface FOLDER");
        return ExitCode::FAILURE;
    };
    let name = P::NAME.rsplit('/').next().unwrap_or(P::NAME);
    let written = guide(Path::new(home))
        .and_then(|guide| of::<P>(&guide))
        .and_then(|written| write(&folder, name, &written));
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{}: {why}", P::NAME);
            ExitCode::FAILURE
        }
    }
}

fn calls<P: Program>() -> Result<schema::Calls, String> {
    P::calls().ok_or_else(|| {
        format!(
            "{} does not say what it calls: fn calls() -> Option<Calls> {{ program::calls!() }}",
            P::NAME
        )
    })
}

fn ends<P: Program>() -> Result<(), String> {
    let unsaid = ends::unsaid(&P::tools(), P::ENDS).map_err(|error| error.message)?;
    match unsaid.as_slice() {
        [] => Ok(()),
        unsaid => Err(format!(
            "{} does not say when these ops' work is over (`ends = at_once` or `ends = later` beside \
             the description, and `const ENDS: &'static str = Op::ENDS` in the program): {}",
            P::NAME,
            unsaid.join(", ")
        )),
    }
}

fn guide(home: &Path) -> Result<String, String> {
    let readme = home.join("README.md");
    match readme.is_file() {
        true => {
            fs::read_to_string(&readme).map_err(|error| format!("{}: {error}", readme.display()))
        }
        false => Ok(String::new()),
    }
}

fn some<T: borsh::BorshSerialize>(listed: Vec<T>) -> Vec<u8> {
    match listed.is_empty() {
        true => Vec::new(),
        false => abi::encode(&listed),
    }
}

// Whether `bytes` are what a reader of the part's section takes; an empty part is packed as none.
pub fn check(part: Part, bytes: &[u8]) -> Result<(), String> {
    if bytes.is_empty() {
        return match part {
            SCHEMA | TOOLS | CALLS | REQUIRES => Err(format!("the {} are empty", part.name)),
            _ => Ok(()),
        };
    }
    let unread = |what: &str| format!("the {} read as no {what}", part.name);
    match part {
        SCHEMA => {
            let schema =
                BorshSchemaContainer::try_from_slice(bytes).map_err(|_| unread("borsh schema"))?;
            schema
                .validate()
                .map_err(|error| format!("the schema is not valid: {error:?}"))?;
            schema::roots(&schema)
                .map(drop)
                .ok_or_else(|| "a schema names an op, a query and a reply".to_owned())
        }
        TOOLS => tools::read(bytes).map(drop),
        ANYONE => abi::decode::<abi::section::anyone::Anyone>(bytes)
            .map(drop)
            .map_err(|_| unread("queries and rows")),
        PROTOCOLS => abi::decode::<Spoken>(bytes)
            .map(drop)
            .map_err(|_| unread("roles and versions")),
        RECORDS => abi::decode::<Records>(bytes)
            .map(drop)
            .map_err(|_| unread("roles and records")),
        DELIVERED => BorshSchemaContainer::try_from_slice(bytes)
            .map(drop)
            .map_err(|_| unread("borsh schema")),
        CALLS => {
            let called =
                abi::decode::<schema::Calls>(bytes).map_err(|_| unread("names and interfaces"))?;
            called.iter().try_for_each(|(callee, schema)| {
                BorshSchemaContainer::try_from_slice(schema)
                    .map(drop)
                    .map_err(|_| format!("the schema {callee:?} is called by is no interface"))
            })
        }
        GUIDE => std::str::from_utf8(bytes)
            .map(drop)
            .map_err(|_| unread("text")),
        REQUIRES => requires::read(bytes)
            .map(drop)
            .map_err(|_| unread("programs and grants")),
        TOOL_FILES => abi::decode::<Vec<(String, String)>>(bytes)
            .map(drop)
            .map_err(|_| unread("names and files")),
        _ => Ok(()),
    }
}

pub fn write(folder: &Path, name: &str, written: &Written) -> Result<(), String> {
    fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    written.iter().try_for_each(|(part, bytes)| {
        let path = folder.join(format!("{name}.{}", part.name));
        fs::write(&path, bytes).map_err(|error| format!("{}: {error}", path.display()))
    })
}

pub fn read(folder: &Path, name: &str) -> Result<Written, String> {
    let read = PARTS.map(|part| {
        let path = folder.join(format!("{name}.{}", part.name));
        let bytes = fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        check(part, &bytes).map_err(|why| format!("{}: {why}", path.display()))?;
        Ok((part, bytes))
    });
    read.into_iter().collect()
}

#[cfg(test)]
mod tests;
