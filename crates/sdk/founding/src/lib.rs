//! Packs what `make wasm-modules` builds into a founding: each program with its describe module,
//! its warning module if it ships one, its schema and any view embedded, its programs' params, a founding file `ducktape init` reads,
//! the founding procedure a node runs (founding.wasm) and the onboarding it seeds a network with.

pub mod agents;
pub mod anchors;
pub mod catalog;
pub mod onboarding;

#[cfg(test)]
mod derive;
mod schema;

use std::borrow::Cow;
use std::fs;
use std::path::Path;

use borsh::BorshDeserialize;
use borsh::schema::BorshSchemaContainer;
use halo_contract::{Class, Founded, Genesis, Grants};
use program::requires::Stated;
use program::schema::roots;
use program::view::{MANIFEST_SECTION, NOTIFIER_MANIFEST_SECTION};
use wasm_encoder::{CustomSection, Encode, Section};
use wasmparser::{Encoding, Parser, Payload, Validator};

pub use program::schema::diff::{Change, Difference, decoded, differences, protocol, sent};
pub use program::source::Source;
pub use schema::{baseline, requires, schema, tools, write_schemas};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub const VIEW_SECTION: &str = "ducktape.view";
pub const DESCRIBE_SECTION: &str = describe::SECTION;
pub const WARNING_SECTION: &str = describe::WARNING_SECTION;
pub const SCHEMA_SECTION: &str = program::schema::SECTION;
pub const SOURCE_SECTION: &str = program::source::SECTION;
pub const TOOLS_SECTION: &str = program::tools::SECTION;
pub const GUIDE_SECTION: &str = program::tools::GUIDE_SECTION;
pub const FLUSHES_SECTION: &str = "ducktape.flushes";
pub const PROTOCOLS_SECTION: &str = program::crosspond::SECTION;
pub const RECORDS_SECTION: &str = program::crosspond::RECORDS_SECTION;
pub const CALLS_SECTION: &str = program::schema::CALLS_SECTION;
pub const REQUIRES_SECTION: &str = program::requires::SECTION;
pub const TOOL_FILES_SECTION: &str = program::tools::FILES_SECTION;
// The repository this packer is built in, which every program it stamps names.
pub const REPO: &str = "programs";
pub const FOUNDING: &str = include_str!("../founding.toml");
pub const PROCEDURE: &str = "founding_procedure";
pub const CATALOG: &str = include_str!("../catalog.toml");

include!(concat!(env!("OUT_DIR"), "/lists.rs"));

pub fn forge_bounds() -> forge::Bounds {
    forge::Bounds {
        max_objects: 1_000_000,
        max_delta_depth: 64,
        max_object_size: 256 << 20,
        push_walk: 10_000,
        fetch_walk: 1_000_000,
        merge_cost: 1024,
        page_size: 128,
        log_walk: 10_000,
        tree_walk: 1024,
        diff_bytes: 32 << 20,
        blob_bytes: 256 << 10,
        record_bytes: 64 << 10,
    }
}

pub fn files_roots() -> Vec<files::paths::Root> {
    use files::paths::{Owner, Root};
    vec![
        Root {
            name: "home".into(),
            depth: 1,
            owner: Some(Owner::EachAccount),
        },
        Root {
            name: "shared".into(),
            depth: 0,
            owner: None,
        },
        Root {
            name: chat::FILES_ROOT.into(),
            depth: 2,
            owner: Some(Owner::Program(chat::PROGRAM.into())),
        },
    ]
}

pub fn halo_genesis(stated: &[(String, Stated)]) -> Genesis {
    let lane = |name: &str, cap, pinned| Founded {
        name: name.to_owned(),
        cap,
        pinned,
    };
    let asked =
        || (stated.iter()).filter_map(|(id, stated)| Some((id.clone(), stated.halo.clone()?)));
    Genesis {
        lanes: vec![
            lane("ducktape/blobs", Class::Critical, true),
            lane("ducktape/live", Class::Client, false),
            lane("ducktape/state", Class::Member, false),
            lane("ducktape/halo", Class::Member, false),
        ],
        grants: asked()
            .map(|(id, halo)| {
                let row = Grants {
                    grants: halo.grants,
                    targets: halo.targets,
                };
                (id, row)
            })
            .collect(),
        optional: asked()
            .map(|(id, halo)| (id, halo.optional))
            .filter(|(_, optional)| !optional.is_empty())
            .collect(),
    }
}

pub fn stated(outside: Option<&Path>) -> Result<Vec<(String, Stated)>> {
    let mut stated = Vec::new();
    for offer in catalog::offers(CATALOG)? {
        let states = match (&offer.view, &offer.packed, outside) {
            (None, None, _) => schema::requires(catalog::crate_of(&offer.id)),
            (None, Some(_), Some(dir)) => {
                let code = fs::read(dir.join(offer.code()))?;
                section(&code, REQUIRES_SECTION)?
                    .map(|section| program::requires::read(&section))
                    .transpose()
                    .map_err(|error| format!("{}: {error:?}", offer.id))?
            }
            _ => None,
        };
        stated.extend(states.map(|states| (offer.id, states)));
    }
    Ok(stated)
}

fn needs(stated: &[(String, Stated)]) -> catalog::Needs {
    (stated.iter())
        .map(|(id, stated)| (id.clone(), stated.programs.clone()))
        .collect()
}

pub fn offered(outside: Option<&Path>) -> Result<String> {
    let needs = needs(&stated(outside)?);
    Ok(catalog::written(
        CATALOG,
        FOUNDING,
        outside.is_some(),
        &needs,
    )?)
}

pub fn conversations_proxies() -> Vec<abi::ProgramId> {
    vec![harness::PROGRAM.to_owned()]
}

pub fn bundle(
    release: &Path,
    out: &Path,
    source: &Source,
    outside: Option<&Path>,
    anchors: Option<&Path>,
) -> Result<()> {
    fs::create_dir_all(out)?;
    let viewed = PROGRAMS.iter().map(|(program, _)| *program);
    let founded: Vec<&str> = viewed.chain(UNVIEWED.iter().copied()).collect();
    let offers = catalog::offers(CATALOG)?;
    let unfounded = offers
        .iter()
        .filter(|offer| offer.view.is_none() && offer.packed.is_none())
        .map(|offer| catalog::crate_of(&offer.id))
        .filter(|program| !founded.contains(program));
    let packed: Vec<&str> = founded.iter().copied().chain(unfounded).collect();
    for program in packed {
        let code = pack(release, program, None, source)?;
        fs::write(out.join(format!("{program}.wasm")), code)?;
    }
    if let Some(dir) = outside {
        for offer in offers.iter().filter(|offer| offer.packed.is_some()) {
            fs::write(out.join(offer.code()), packed_outside(dir, offer)?)?;
        }
    }
    for view in VIEWS {
        let code = pack(release, view, None, source)?;
        fs::write(out.join(format!("{view}.wasm")), code)?;
    }
    let procedure = read(release, PROCEDURE, "wasm")?;
    validate(&procedure)?;
    fs::write(out.join(abi::founding::FILE), procedure)?;
    fs::write(out.join("forge.params"), abi::encode(&forge_bounds()))?;
    let halo = halo_genesis(&stated(outside)?);
    fs::write(out.join("halo.params"), abi::encode(&halo))?;
    fs::write(out.join("files.params"), abi::encode(&files_roots()))?;
    fs::write(
        out.join("conversations.params"),
        abi::encode(&conversations_proxies()),
    )?;
    let anchored = anchors.map(fs::read_to_string).transpose()?;
    let crosspond = anchors::founding(FOUNDING, anchored.as_deref().unwrap_or_default())?;
    fs::write(out.join("crosspond.params"), abi::encode(&crosspond))?;
    fs::write(out.join("founding.toml"), FOUNDING)?;
    fs::write(out.join("catalog.toml"), offered(outside)?)?;
    agents::bundle(out)?;
    onboarding::bundle(out)?;
    Ok(())
}

pub fn packed_outside(dir: &Path, offer: &catalog::Offer) -> Result<Vec<u8>> {
    let code = fs::read(dir.join(offer.code()))?;
    validate(&code)?;
    if section(&code, SOURCE_SECTION)?.is_none() {
        return Err(format!(
            "{} names no commit it was built from: pack it with REPO naming its repository, from a checkout git sees no change in",
            offer.code()
        )
        .into());
    }
    Ok(code)
}

pub fn modules(program: &str, named: Option<&str>) -> Result<Option<&'static str>> {
    if let (Some(view), None) = (view_listed_alone(program), named) {
        return Ok(Some(view));
    }
    let founded = PROGRAMS.iter().any(|(name, _)| *name == program);
    let packed = founded || UNVIEWED.contains(&program) || UNFOUNDED.contains(&program);
    if !packed {
        return Err(format!("{program} is not a program or view a founding packs").into());
    }
    let Some(named) = named else {
        let rides = RIDES.iter().find(|(name, _)| *name == program);
        return Ok(rides.map(|(_, view)| *view));
    };
    let module = named.replace('-', "_");
    let rider = RIDERS
        .iter()
        .find(|(name, view)| *name == program && *view == module);
    let Some((_, view)) = rider else {
        return Err(format!("{named} is not a view that rides {program}").into());
    };
    Ok(Some(view))
}

fn view_listed_alone(name: &str) -> Option<&'static str> {
    let module = name.replace('-', "_");
    VIEWS.iter().copied().find(|view| *view == module)
}

pub fn pack(
    release: &Path,
    program: &str,
    named: Option<&str>,
    source: &Source,
) -> Result<Vec<u8>> {
    if let (Some(view), None) = (view_listed_alone(program), named) {
        return embed_source(&read(release, view, "wasm")?, source);
    }
    let view = modules(program, named)?;
    let stem = program.replace('-', "_");
    let view = view.map(|view| read(release, view, "wasm")).transpose()?;
    let warning = WARNED
        .contains(&program)
        .then(|| read(release, &format!("{stem}.warning"), "wasm"))
        .transpose()?;
    pack_parts(&Parts {
        code: &read(release, &stem, "wasm")?,
        view: view.as_deref(),
        describe: &read(release, &format!("{stem}.describe"), "wasm")?,
        warning: warning.as_deref(),
        schema: &read(release, program, "schema")?,
        tools: &read(release, program, "tools")?,
        flushes: &read(release, program, "flushes")?,
        protocols: &read(release, program, "protocols")?,
        records: &read(release, program, "records")?,
        calls: Some(&read(release, program, "calls")?),
        guide: &read(release, program, "guide")?,
        requires: &read(release, program, "requires")?,
        tool_files: &read(release, program, "tool-files")?,
        source: Some(source),
    })
}

pub fn code_id(code: &[u8]) -> Result<abi::BlobId> {
    Ok(code_entry(code)?.id)
}

pub fn code_entry(code: &[u8]) -> Result<blob::contract::Entry> {
    let framed = blob::frame(programs::CODE_KIND, code).map_err(|refusal| refusal.sentence)?;
    let entry = blob::contract::Entry::of(&framed).ok_or("the framed code does not parse")?;
    Ok(entry)
}

pub struct Parts<'a> {
    pub code: &'a [u8],
    pub view: Option<&'a [u8]>,
    pub describe: &'a [u8],
    pub warning: Option<&'a [u8]>,
    pub schema: &'a [u8],
    pub tools: &'a [u8],
    pub flushes: &'a [u8],
    pub protocols: &'a [u8],
    pub records: &'a [u8],
    pub calls: Option<&'a [u8]>,
    pub guide: &'a [u8],
    pub requires: &'a [u8],
    pub tool_files: &'a [u8],
    pub source: Option<&'a Source>,
}

pub fn pack_parts(parts: &Parts) -> Result<Vec<u8>> {
    let mut packed = parts.code.to_vec();
    if let Some(view) = parts.view {
        packed = embed(&packed, view)?;
    }
    packed = embed_describe(&packed, parts.describe)?;
    if let Some(warning) = parts.warning {
        packed = embed_warning(&packed, warning)?;
    }
    packed = embed_schema(&packed, parts.schema)?;
    packed = embed_tools(&packed, parts.tools)?;
    let flushes_any = !parts.flushes.is_empty();
    if flushes_any {
        packed = embed_section(&packed, FLUSHES_SECTION, parts.flushes)?;
    }
    let speaks_any = !parts.protocols.is_empty();
    if speaks_any {
        packed = embed_protocols(&packed, parts.protocols)?;
    }
    let records_any = !parts.records.is_empty();
    if records_any {
        packed = embed_records(&packed, parts.records)?;
    }
    if let Some(calls) = parts.calls {
        packed = embed_calls(&packed, calls)?;
    }
    let guide_any = !parts.guide.is_empty();
    if guide_any {
        packed = embed_guide(&packed, parts.guide)?;
    }
    let requires_any = !parts.requires.is_empty();
    if requires_any {
        packed = embed_requires(&packed, parts.requires)?;
    }
    let brings_any = !parts.tool_files.is_empty();
    if brings_any {
        packed = embed_section(&packed, TOOL_FILES_SECTION, parts.tool_files)?;
    }
    if let Some(source) = parts.source {
        packed = embed_source(&packed, source)?;
    }
    Ok(packed)
}

fn read(release: &Path, name: &str, extension: &str) -> Result<Vec<u8>> {
    let path = release.join(format!("{name}.{extension}"));
    Ok(fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?)
}

fn validate(bytes: &[u8]) -> Result<()> {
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

pub fn embed(program: &[u8], view: &[u8]) -> Result<Vec<u8>> {
    validate(view)?;
    let mut packed = embed_section(program, VIEW_SECTION, view)?;
    for manifest in [MANIFEST_SECTION, NOTIFIER_MANIFEST_SECTION] {
        packed = match section(view, manifest)? {
            Some(text) => embed_section(&packed, manifest, &text)?,
            None => strip_section(&packed, manifest)?,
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

pub fn embed_schema(program: &[u8], schema: &[u8]) -> Result<Vec<u8>> {
    let container = BorshSchemaContainer::try_from_slice(schema)?;
    container
        .validate()
        .map_err(|error| format!("the schema is not valid: {error:?}"))?;
    if roots(&container).is_none() {
        return Err("a schema names an op, a query and a reply".into());
    }
    embed_section(program, SCHEMA_SECTION, schema)
}

// The `ducktape.tools` section `schemas` wrote: JSON a reader takes without the program's schema.
pub fn embed_tools(program: &[u8], tools: &[u8]) -> Result<Vec<u8>> {
    borsh_json::tools::read(tools)?;
    embed_section(program, TOOLS_SECTION, tools)
}

pub fn embed_protocols(program: &[u8], protocols: &[u8]) -> Result<Vec<u8>> {
    abi::decode::<program::crosspond::Spoken>(protocols)
        .map_err(|refusal| format!("the protocols read as no roles and versions: {refusal:?}"))?;
    embed_section(program, PROTOCOLS_SECTION, protocols)
}

pub fn embed_records(program: &[u8], records: &[u8]) -> Result<Vec<u8>> {
    abi::decode::<program::crosspond::Records>(records)
        .map_err(|refusal| format!("the records read as no roles and records: {refusal:?}"))?;
    embed_section(program, RECORDS_SECTION, records)
}

// The `ducktape.calls` section: each program the code calls, by name, with the schema it was built against.
pub fn embed_calls(program: &[u8], calls: &[u8]) -> Result<Vec<u8>> {
    let called = abi::decode::<program::schema::Calls>(calls)
        .map_err(|refusal| format!("the calls read as no names and schemas: {refusal:?}"))?;
    for (callee, schema) in &called {
        BorshSchemaContainer::try_from_slice(schema)
            .map_err(|_| format!("the schema {callee:?} is called by is no interface"))?;
    }
    embed_section(program, CALLS_SECTION, calls)
}

pub fn embed_guide(program: &[u8], guide: &[u8]) -> Result<Vec<u8>> {
    std::str::from_utf8(guide).map_err(|_| "a guide is UTF-8 text")?;
    embed_section(program, GUIDE_SECTION, guide)
}

pub fn embed_requires(program: &[u8], requires: &[u8]) -> Result<Vec<u8>> {
    program::requires::read(requires).map_err(|refusal| format!("{refusal:?}"))?;
    embed_section(program, REQUIRES_SECTION, requires)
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
// its schema and source sections) or from a schema `make wasm-schemas` wrote.
pub struct Interface {
    pub schema: BorshSchemaContainer,
    pub code: bool,
    pub source: Option<Source>,
}

pub fn interface(bytes: &[u8]) -> Result<Interface> {
    if bytes.starts_with(b"{") {
        return Ok(Interface {
            schema: schema::from_baseline(bytes)?,
            code: false,
            source: None,
        });
    }
    if !bytes.starts_with(b"\0asm") {
        let schema = BorshSchemaContainer::try_from_slice(bytes)?;
        return Ok(Interface {
            schema,
            code: false,
            source: None,
        });
    }
    let schema = section(bytes, SCHEMA_SECTION)?
        .ok_or_else(|| format!("the code carries no {SCHEMA_SECTION} section"))?;
    let source = match section(bytes, SOURCE_SECTION)? {
        Some(stamp) => Some(abi::decode::<Source>(&stamp)?),
        None => None,
    };
    Ok(Interface {
        schema: BorshSchemaContainer::try_from_slice(&schema)?,
        code: true,
        source,
    })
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
