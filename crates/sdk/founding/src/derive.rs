//! Founding's program lists, from the crates' own folders: a crate under crates/system, crates/app
//! or an extension's chain (crates/halo-extension-<name>/chain, named <name>) whose folder holds its
//! program/ and describe/ crates is a program, and one with a warning/ crate marks what its ops
//! take away; a view that ships says so (`ships`, `rides`), and a program several ride names its `view`.
//! A crate under crates/roles is what a role is asked, by whichever program fills it.
//! Whatever speaks to a program links its contract crate, never the program (`coupled`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

pub const GROUPS: [&str; 2] = ["system", "app"];
const ROLES: &str = "roles";
pub const EXTENSION: &str = "halo-extension-";

#[derive(Debug, Default)]
pub struct Crates {
    pub programs: BTreeSet<String>,
    pub roles: BTreeSet<String>,
    pub warned: BTreeSet<String>,
    pub rides: BTreeMap<String, String>,
    pub packs: BTreeMap<String, String>,
    pub alone: BTreeSet<String>,
    pub manifests: Vec<PathBuf>,
    pub homes: BTreeMap<String, PathBuf>,
    pub guides: BTreeMap<String, PathBuf>,
    pub views: BTreeMap<String, PathBuf>,
    pub asks_first: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Default)]
pub struct Lists {
    pub viewed: Vec<(String, String)>,
    pub unviewed: Vec<String>,
    pub unfounded: Vec<String>,
    pub warned: Vec<String>,
    pub rides: Vec<(String, String)>,
    pub riders: Vec<(String, String)>,
    pub alone: Vec<String>,
}

pub fn read(crates: &Path) -> Result<Crates, String> {
    let mut found = Crates::default();
    for group in GROUPS {
        let dir = crates.join(group);
        let entries = fs::read_dir(&dir).map_err(|why| format!("{}: {why}", dir.display()))?;
        let mut folders: Vec<PathBuf> = entries
            .filter_map(|entry| Some(entry.ok()?.path()))
            .collect();
        folders.sort();
        for folder in folders {
            let manifest = folder.join("Cargo.toml");
            let named = folder.file_name().and_then(|folder| folder.to_str());
            if let (true, Some(named)) = (manifest.is_file(), named) {
                found.add(named, &manifest, "make names a crate by its folder")?;
            }
        }
    }
    for (extension, chain) in extensions(crates)? {
        let why = "an extension's chain crate is named by its extension";
        found.add(&extension, &chain.join("Cargo.toml"), why)?;
    }
    found.roles = roles(&crates.join(ROLES))?;
    Ok(found)
}

/// The crates of the roles, each by its package: `validators-role`, in the folder `validators`.
fn roles(folder: &Path) -> Result<BTreeSet<String>, String> {
    if !folder.is_dir() {
        return Ok(BTreeSet::new());
    }
    let entries = fs::read_dir(folder).map_err(|why| format!("{}: {why}", folder.display()))?;
    let folders = entries.filter_map(|entry| Some(entry.ok()?.path()));
    let folders = folders.filter(|folder| folder.join("Cargo.toml").is_file());
    let named = folders.filter_map(|folder| {
        let role = folder.file_name()?.to_str()?;
        Some(format!("{role}-role"))
    });
    Ok(named.collect())
}

pub fn extensions(crates: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let entries = fs::read_dir(crates).map_err(|why| format!("{}: {why}", crates.display()))?;
    let mut found: Vec<(String, PathBuf)> = entries
        .filter_map(|entry| {
            let folder = entry.ok()?.path();
            let name = folder
                .file_name()?
                .to_str()?
                .strip_prefix(EXTENSION)?
                .to_owned();
            let chain = folder.join("chain");
            chain.join("Cargo.toml").is_file().then_some((name, chain))
        })
        .collect();
    found.sort();
    Ok(found)
}

impl Crates {
    fn add(&mut self, named: &str, manifest: &Path, rule: &str) -> Result<(), String> {
        let at = |why: String| format!("{}: {why}", manifest.display());
        let text = fs::read_to_string(manifest).map_err(|why| at(why.to_string()))?;
        let table: Table = toml::from_str(&text).map_err(|why| at(why.to_string()))?;
        let package = table.get("package").and_then(Value::as_table);
        let name = package
            .and_then(|package| package.get("name"))
            .and_then(Value::as_str)
            .ok_or_else(|| at("no package name".to_owned()))?
            .to_owned();
        if named != name {
            return Err(at(format!("{name} sits in another folder; {rule}")));
        }
        let ducktape = package
            .and_then(|package| package.get("metadata"))
            .and_then(|metadata| metadata.get("ducktape"));
        let ships = ducktape
            .and_then(|ducktape| ducktape.get("ships"))
            .and_then(Value::as_bool);
        let rides = ducktape
            .and_then(|ducktape| ducktape.get("rides"))
            .and_then(Value::as_str);
        let packs = ducktape
            .and_then(|ducktape| ducktape.get("view"))
            .and_then(Value::as_str);
        if let Some(view) = packs {
            self.packs.insert(name.clone(), view.to_owned());
        }
        self.manifests.push(manifest.to_path_buf());
        let shapes = shapes(manifest, &name).map_err(at)?;
        if let Some(shapes) = shapes {
            self.programs.insert(name.clone());
            if shapes.warns {
                self.warned.insert(name.clone());
            }
            self.homes.insert(name.clone(), manifest.to_path_buf());
            let readme = manifest.with_file_name("README.md");
            if readme.is_file() {
                self.guides.insert(name.clone(), readme);
            }
        }
        if ships != Some(true) {
            return Ok(());
        }
        self.views.insert(name.clone(), manifest.to_path_buf());
        let asks_first = ducktape
            .and_then(|ducktape| ducktape.get("asks_first"))
            .and_then(Value::as_array);
        for program in asks_first.into_iter().flatten() {
            let program = program
                .as_str()
                .ok_or_else(|| at("asks_first lists a non-string".to_owned()))?;
            self.asks_first
                .entry(name.clone())
                .or_default()
                .push(program.to_owned());
        }
        match rides {
            Some(program) => {
                self.rides.insert(name.clone(), program.to_owned());
            }
            None => {
                self.alone.insert(name.clone());
            }
        }
        Ok(())
    }
}

struct Shapes {
    warns: bool,
}

fn shapes(manifest: &Path, name: &str) -> Result<Option<Shapes>, String> {
    let program = shape(manifest, name, "program")?;
    let describe = shape(manifest, name, "describe")?;
    let warns = shape(manifest, name, "warning")?;
    match (program, describe, warns) {
        (true, true, warns) => Ok(Some(Shapes { warns })),
        (false, false, false) => Ok(None),
        _ => {
            Err("a program's folder holds both its wasm crates, program/ and describe/".to_owned())
        }
    }
}

fn shape(manifest: &Path, name: &str, shape: &str) -> Result<bool, String> {
    let wasm = manifest.with_file_name(shape).join("Cargo.toml");
    if !wasm.is_file() {
        return Ok(false);
    }
    let at = |why: String| format!("{}: {why}", wasm.display());
    let text = fs::read_to_string(&wasm).map_err(|why| at(why.to_string()))?;
    let table: Table = toml::from_str(&text).map_err(|why| at(why.to_string()))?;
    let named = table
        .get("package")
        .and_then(|package| package.get("name"))
        .and_then(Value::as_str);
    let wanted = format!("{name}-{shape}");
    if named != Some(wanted.as_str()) {
        return Err(format!("its {shape}/ crate is named {wanted}"));
    }
    Ok(true)
}

pub fn reads(
    crates: &Crates,
    workspace: &str,
    workspace_dir: &Path,
) -> Result<BTreeMap<String, Vec<String>>, String> {
    let shared: Table =
        toml::from_str(workspace).map_err(|why| format!("the workspace's Cargo.toml: {why}"))?;
    let shared = shared
        .get("workspace")
        .and_then(|workspace| workspace.get("dependencies"))
        .and_then(Value::as_table);
    let mut folders = BTreeMap::new();
    for (name, manifest) in &crates.homes {
        if let Some(folder) = manifest
            .parent()
            .and_then(|folder| folder.canonicalize().ok())
        {
            folders.insert(folder, name.clone());
        }
    }
    let mut reads = BTreeMap::new();
    for (name, manifest) in &crates.views {
        let mut read = BTreeSet::new();
        let table = table(manifest)?;
        let Some(dependencies) = table.get("dependencies").and_then(Value::as_table) else {
            continue;
        };
        let folder = manifest.parent().unwrap_or(Path::new("."));
        for (dependency, spec) in dependencies {
            let named = spec
                .get("path")
                .and_then(Value::as_str)
                .map(|path| folder.join(path));
            let inherited = spec.get("workspace").and_then(Value::as_bool) == Some(true);
            let listed = shared
                .and_then(|shared| shared.get(dependency))
                .and_then(|listed| listed.get("path"))
                .and_then(Value::as_str)
                .filter(|_| inherited)
                .map(|path| workspace_dir.join(path));
            let linked = named.or(listed).and_then(|path| path.canonicalize().ok());
            let Some(linked) = linked else {
                continue;
            };
            if let Some(callee) = program_at(&folders, &linked) {
                read.insert(callee.to_owned());
            }
        }
        read.remove(name);
        if !read.is_empty() {
            reads.insert(name.clone(), read.into_iter().collect());
        }
    }
    Ok(reads)
}

pub fn founded_views(founding: &str) -> Result<Vec<String>, String> {
    let table: Table = toml::from_str(founding).map_err(|why| format!("founding.toml: {why}"))?;
    let views = table.get("blobs").and_then(Value::as_array);
    let code = |view: &Value| {
        Some(
            view.get("code")?
                .as_str()?
                .strip_suffix(".wasm")?
                .to_owned(),
        )
    };
    views
        .into_iter()
        .flatten()
        .map(|view| code(view).map(|code| code.replace('_', "-")))
        .collect::<Option<_>>()
        .ok_or_else(|| "founding.toml: a [[blobs]] entry names no .wasm code".to_owned())
}

pub fn reads_the_absent(
    crates: &Crates,
    reads: &BTreeMap<String, Vec<String>>,
    founded: &[String],
    views: &[String],
) -> Option<String> {
    let none = Vec::new();
    let shown = |view: &String| {
        let rides = crates.rides.get(view);
        views.contains(view) || rides.is_some_and(|program| founded.contains(program))
    };
    for (view, asked) in &crates.asks_first {
        let read = reads.get(view).unwrap_or(&none);
        if let Some(program) = asked.iter().find(|program| !read.contains(program)) {
            return Some(format!(
                "{view} says it asks for {program} first (asks_first), which it does not read"
            ));
        }
    }
    for (view, read) in reads.iter().filter(|(view, _)| shown(view)) {
        let asked = crates.asks_first.get(view).unwrap_or(&none);
        let absent = |program: &&String| !founded.contains(program) && !asked.contains(program);
        if let Some(program) = read.iter().find(absent) {
            return Some(format!(
                "founding.toml founds what {view} draws but not {program}, which {view} reads: found it, or have the view offer that part only where the roster lists {program} and say so in its asks_first"
            ));
        }
    }
    None
}

pub const SEATS: [&str; 3] = ["founding", "program-parts", "rig"];

pub fn coupled(roots: &[&Path], workspaces: &[&Path]) -> Result<Vec<String>, String> {
    let mut shared = Vec::new();
    for workspace in workspaces {
        let table = table(&workspace.join("Cargo.toml"))?;
        let listed = table
            .get("workspace")
            .and_then(|workspace| workspace.get("dependencies"))
            .and_then(Value::as_table)
            .cloned();
        shared.push((canonical(workspace)?, listed.unwrap_or_default()));
    }
    let mut manifests = Vec::new();
    for root in roots {
        walk(&canonical(root)?, &mut manifests)?;
    }
    let homes: Vec<&Path> = manifests
        .iter()
        .filter_map(|manifest| manifest.parent())
        .filter(|home| {
            ["program", "describe"]
                .iter()
                .all(|shape| home.join(shape).join("Cargo.toml").is_file())
        })
        .collect();
    let mut faults = Vec::new();
    for home in &homes {
        let contract = contract(home).join("Cargo.toml");
        if !contract.is_file() {
            faults.push(format!("{} has no contract crate", home.display()));
            continue;
        }
        let table = table(&contract)?;
        let name = table
            .get("package")
            .and_then(|package| package.get("name"))
            .and_then(Value::as_str);
        if !name.is_some_and(|name| name.ends_with("-contract")) {
            let why = "is not named <program>-contract, which program::calls!() reads callees by";
            faults.push(format!("{} {why}", contract.display()));
        }
    }
    for manifest in &manifests {
        let table = table(manifest)?;
        let Some(name) = table
            .get("package")
            .and_then(|package| package.get("name"))
            .and_then(Value::as_str)
            .filter(|name| !SEATS.contains(name))
        else {
            continue;
        };
        let folder = manifest.parent().unwrap_or(Path::new("."));
        let (workspace, listed) = shared
            .iter()
            .filter(|(workspace, _)| folder.starts_with(workspace))
            .max_by_key(|(workspace, _)| workspace.as_os_str().len())
            .ok_or_else(|| format!("{} is in no workspace", manifest.display()))?;
        let targets = table.get("target").and_then(Value::as_table);
        let sections = targets
            .into_iter()
            .flat_map(|targets| targets.values())
            .filter_map(Value::as_table)
            .chain([&table])
            .flat_map(|section| {
                [
                    section.get("dependencies"),
                    section.get("build-dependencies"),
                ]
            })
            .filter_map(|dependencies| dependencies?.as_table());
        for (dependency, spec) in sections.flatten() {
            let inherited = spec.get("workspace").and_then(Value::as_bool) == Some(true);
            let (base, spec) = match listed.get(dependency) {
                Some(listed) if inherited => (workspace.as_path(), listed),
                _ => (folder, spec),
            };
            let Some(linked) = spec
                .get("path")
                .and_then(Value::as_str)
                .and_then(|path| base.join(path).canonicalize().ok())
            else {
                continue;
            };
            let program = homes.iter().find(|home| ***home == linked);
            if program.is_some_and(|home| linked != folder && !inside(home, folder)) {
                faults.push(format!("{name} links {dependency}"));
            }
        }
    }
    faults.sort();
    Ok(faults)
}

fn own(home: &Path) -> &Path {
    match home.parent() {
        Some(extension) if home.ends_with("chain") => extension,
        _ => home,
    }
}

fn contract(home: &Path) -> PathBuf {
    own(home).join("contract")
}

pub fn contracts(crates: &Crates, root: &Path) -> Result<String, String> {
    let mut rows = String::new();
    for (program, manifest) in &crates.homes {
        let folder = contract(manifest.parent().unwrap_or(Path::new(".")));
        let at = folder
            .strip_prefix(root)
            .map_err(|why| format!("{}: {why}", folder.display()))?;
        rows.push_str(&format!("({program:?}, {at:?}), "));
    }
    Ok(format!(
        "pub const CONTRACTS: &[(&str, &str)] = &[{rows}];\n"
    ))
}

fn inside(home: &Path, folder: &Path) -> bool {
    let node = home
        .file_name()
        .map(|name| format!("halo-extension-{}", name.to_string_lossy()));
    let extension = folder.parent().and_then(Path::file_name);
    folder.starts_with(own(home))
        || extension.map(|name| name.to_string_lossy().into_owned()) == node
}

fn canonical(path: &Path) -> Result<PathBuf, String> {
    path.canonicalize()
        .map_err(|why| format!("{}: {why}", path.display()))
}

fn table(manifest: &Path) -> Result<Table, String> {
    let at = |why: String| format!("{}: {why}", manifest.display());
    let text = fs::read_to_string(manifest).map_err(|why| at(why.to_string()))?;
    toml::from_str(&text).map_err(|why| at(why.to_string()))
}

fn walk(folder: &Path, manifests: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(folder).map_err(|why| format!("{}: {why}", folder.display()))?;
    let manifest = folder.join("Cargo.toml");
    if manifest.is_file() {
        manifests.push(manifest);
    }
    let mut folders: Vec<PathBuf> = entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.is_dir() && !path.is_symlink())
        .collect();
    folders.sort();
    for folder in folders {
        let named = folder.file_name().and_then(|name| name.to_str());
        if !matches!(named, Some("vendor" | "target" | "src" | ".git")) {
            walk(&folder, manifests)?;
        }
    }
    Ok(())
}

fn program_at<'a>(folders: &'a BTreeMap<PathBuf, String>, folder: &Path) -> Option<&'a str> {
    folders
        .iter()
        .find(|(home, _)| *home == folder || contract(home) == folder)
        .map(|(_, program)| program.as_str())
}

// The crates whose code a founding runs, `crate_of` each id it founds, each once however many names run it.
pub fn founded(founding: &str, crate_of: impl Fn(&str) -> String) -> Result<Vec<String>, String> {
    let table: Table = toml::from_str(founding).map_err(|why| format!("founding.toml: {why}"))?;
    let programs = table
        .get("programs")
        .and_then(Value::as_array)
        .ok_or("founding.toml founds no [[programs]]")?;
    let mut crates = Vec::new();
    for program in programs {
        let id = program.get("id").and_then(Value::as_str);
        let name = crate_of(id.ok_or("founding.toml: a [[programs]] entry has no id")?);
        if !crates.contains(&name) {
            crates.push(name);
        }
    }
    Ok(crates)
}

pub fn lists(crates: &Crates, founded: &[String]) -> Result<Lists, String> {
    let mut riders: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (view, program) in &crates.rides {
        if !crates.programs.contains(program) {
            return Err(format!(
                "{view} rides {program}, which is no program: no crate of that name under crates/system, crates/app or an extension's chain holds program/ and describe/ crates"
            ));
        }
        riders.entry(program).or_default().push(view);
    }
    for (program, view) in &crates.packs {
        let rides = riders
            .get(program.as_str())
            .is_some_and(|riders| riders.contains(&view.as_str()));
        if !rides {
            return Err(format!(
                "{program} packs {view}, which does not ride it: no shipping view of that name says rides = \"{program}\""
            ));
        }
    }
    let mut view_of: BTreeMap<&str, &str> = BTreeMap::new();
    for (program, riders) in &riders {
        let named = crates.packs.get(*program).map(String::as_str);
        let view = match (named, riders.as_slice()) {
            (Some(view), _) => view,
            (None, [view]) => view,
            (None, many) => {
                return Err(format!(
                    "{} ride {program}, and a program packs one view: {program}'s Cargo.toml names it (view)",
                    many.join(" and ")
                ));
            }
        };
        view_of.insert(program, view);
    }
    if let Some(id) = founded.iter().find(|id| !crates.programs.contains(*id)) {
        return Err(format!(
            "founding.toml founds {id}, which is no program crate"
        ));
    }
    let mut lists = Lists::default();
    for id in founded {
        match view_of.get(id.as_str()) {
            Some(view) => lists.viewed.push((id.clone(), module(view))),
            None => lists.unviewed.push(id.clone()),
        }
    }
    let unfounded = crates
        .programs
        .iter()
        .filter(|program| !founded.contains(*program));
    lists.unfounded = unfounded.cloned().collect();
    lists.warned = crates.warned.iter().cloned().collect();
    lists.rides = view_of
        .iter()
        .map(|(program, view)| ((*program).to_owned(), module(view)))
        .collect();
    lists.riders = crates
        .rides
        .iter()
        .map(|(view, program)| (program.clone(), module(view)))
        .collect();
    lists.alone = crates.alone.iter().map(|view| module(view)).collect();
    Ok(lists)
}

/// The programs `manifest` does not link, and where it links each of them whole, the roles too.
pub fn unlinked(crates: &Crates, manifest: &str, optional: bool) -> Result<Vec<String>, String> {
    let table: Table = toml::from_str(manifest).map_err(|why| why.to_string())?;
    let links = table.get("dependencies").and_then(Value::as_table);
    let linked = |program: &&String| {
        let link = links.and_then(|links| links.get(program.as_str()));
        link.is_some_and(|link| {
            link.get("optional").and_then(Value::as_bool) == optional.then_some(true)
        })
    };
    let roles = crates.roles.iter().filter(|_| !optional);
    let each = crates.programs.iter().chain(roles);
    Ok(each.filter(|name| !linked(name)).cloned().collect())
}

pub fn rust(lists: &Lists) -> String {
    let names =
        |names: &[String]| -> String { names.iter().map(|name| format!("{name:?}, ")).collect() };
    let pairs = |pairs: &[(String, String)]| -> String {
        pairs
            .iter()
            .map(|(program, view)| format!("({program:?}, {view:?}), "))
            .collect()
    };
    [
        format!(
            "pub const PROGRAMS: [(&str, &str); {}] = [{}];\n",
            lists.viewed.len(),
            pairs(&lists.viewed)
        ),
        format!(
            "pub const UNVIEWED: &[&str] = &[{}];\n",
            names(&lists.unviewed)
        ),
        format!(
            "pub const UNFOUNDED: &[&str] = &[{}];\n",
            names(&lists.unfounded)
        ),
        format!("pub const WARNED: &[&str] = &[{}];\n", names(&lists.warned)),
        format!(
            "pub const RIDES: &[(&str, &str)] = &[{}];\n",
            pairs(&lists.rides)
        ),
        format!(
            "pub const RIDERS: &[(&str, &str)] = &[{}];\n",
            pairs(&lists.riders)
        ),
        format!(
            "pub const VIEWS: [&str; {}] = [{}];\n",
            lists.alone.len(),
            names(&lists.alone)
        ),
    ]
    .concat()
}

pub fn interfaces(programs: &[String]) -> String {
    let arms: String = programs
        .iter()
        .map(|program| {
            format!(
                "        {program:?} => of::<{}>(),\n",
                program_type(program)
            )
        })
        .collect();
    format!(
        "fn interface(program: &str) -> Option<Interface> {{\n    let interface = match program {{\n{arms}        _ => return None,\n    }};\n    Some(interface)\n}}\n"
    )
}

pub fn roles_interfaces(roles: &BTreeSet<String>) -> String {
    let arms: String = roles
        .iter()
        .map(|role| {
            let contract = format!("{}::Contract", module(role));
            format!("        {role:?} => program::schema::contract::<{contract}>(),\n")
        })
        .collect();
    let names: String = roles.iter().map(|role| format!("{role:?}, ")).collect();
    format!(
        "pub const ROLES: &[&str] = &[{names}];\n\n\
         /// What a role is asked, by the name of its own crate.\n\
         pub fn role(name: &str) -> Option<BorshSchemaContainer> {{\n    let asked = match name {{\n{arms}        _ => return None,\n    }};\n    Some(asked)\n}}\n"
    )
}

pub fn seats(crates: &Crates) -> Result<String, String> {
    let mut arms = String::new();
    for (program, manifest) in &crates.homes {
        let wasm = manifest.with_file_name("program").join("src/lib.rs");
        let exports =
            fs::read_to_string(&wasm).map_err(|why| format!("{}: {why}", wasm.display()))?;
        let seat = match exports.contains("export_awaiting!") {
            true => "seat_awaiting",
            false => "seat",
        };
        let line = format!(
            "        {program:?} => chain.{seat}::<{}>(id),\n",
            program_type(program)
        );
        arms.push_str(&line);
    }
    Ok(format!(
        "fn seat(chain: &mut program::MockChain, program: &str, id: &str) {{\n    match program {{\n{arms}        _ => panic!(\"no crate here builds {{program}}\"),\n    }};\n}}\n"
    ))
}

pub fn guides(guides: &BTreeMap<String, PathBuf>) -> String {
    let arms: String = guides
        .iter()
        .map(|(program, readme)| {
            let readme = readme.display().to_string();
            format!("        {program:?} => include_str!({readme:?}),\n")
        })
        .collect();
    format!(
        "pub fn guide(program: &str) -> &'static str {{\n    match program {{\n{arms}        _ => \"\",\n    }}\n}}\n"
    )
}

pub fn program_type(name: &str) -> String {
    format!("{}::{}", module(name), title(name))
}

fn module(name: &str) -> String {
    name.replace('-', "_")
}

fn title(name: &str) -> String {
    let word = |word: &str| {
        let mut chars = word.chars();
        let first = chars
            .next()
            .map(|first| first.to_ascii_uppercase().to_string());
        first.unwrap_or_default() + chars.as_str()
    };
    name.split('-').map(word).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIDES_CHAT: &str = "[package.metadata.ducktape]\nships = true\nrides = \"chat\"\n";
    const FOUNDING: &str = "[[programs]]\nid = \"base\"\n\n[[programs]]\nid = \"chat\"\n";

    fn write(root: &Path, at: &str, name: &str, body: &str) {
        let dir = root.join(at);
        fs::create_dir_all(&dir).unwrap();
        let manifest = format!("[package]\nname = \"{name}\"\n{body}");
        fs::write(dir.join("Cargo.toml"), manifest).unwrap();
    }

    fn program(root: &Path, at: &str, name: &str) {
        write(root, at, name, "");
        for shape in ["program", "describe"] {
            write(
                root,
                &format!("{at}/{shape}"),
                &format!("{name}-{shape}"),
                "",
            );
        }
    }

    fn tree() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let path = root.path();
        program(path, "system/base", "base");
        program(path, "app/chat", "chat");
        program(path, "app/lone", "lone");
        write(path, "app/chat-view", "chat-view", RIDES_CHAT);
        let alone = "[package.metadata.ducktape]\nships = true\n";
        write(path, "app/explorer-view", "explorer-view", alone);
        write(path, "app/example-view", "example-view", "[dependencies]\n");
        root
    }

    fn pair(program: &str, view: &str) -> (String, String) {
        (program.to_owned(), view.to_owned())
    }

    fn named(id: &str) -> String {
        pack::catalog::crate_of(id).to_owned()
    }

    fn derived(root: &Path) -> Result<Lists, String> {
        lists(&read(root)?, &founded(FOUNDING, named)?)
    }

    #[test]
    fn a_code_that_runs_under_several_names_is_founded_once() {
        let founding = "[[programs]]\nid = \"o/one\"\n\n[[programs]]\nid = \"o/two\"\n";
        let crates = founded(founding, |_| "hosted".to_owned());
        assert_eq!(crates.unwrap(), ["hosted"]);
    }

    #[test]
    fn a_founded_view_reads_no_absent_program_it_does_not_say_it_asks_for_first() {
        let root = tree();
        let path = root.path();
        let refusal = |asks_first: &str| {
            let links =
                "[dependencies]\nchat = { path = \"../chat\" }\nlone = { path = \"../lone\" }\n";
            let view = format!("{links}{RIDES_CHAT}{asks_first}");
            write(path, "app/chat-view", "chat-view", &view);
            let crates = read(path).unwrap();
            let reads = reads(&crates, "", path).unwrap();
            let founded = founded(FOUNDING, named).unwrap();
            reads_the_absent(&crates, &reads, &founded, &[])
        };
        let unsaid = refusal("").unwrap();
        assert!(
            unsaid.contains("not lone, which chat-view reads"),
            "{unsaid}"
        );
        assert_eq!(refusal("asks_first = [\"lone\"]\n"), None);
        let stale = refusal("asks_first = [\"lone\", \"base\"]\n").unwrap();
        assert!(stale.contains("which it does not read"), "{stale}");
    }

    #[test]
    fn a_program_is_seated_as_its_wasm_exports_it() {
        let root = tree();
        for (at, export) in [
            ("system/base", "export!"),
            ("app/chat", "export_awaiting!"),
            ("app/lone", "export!"),
        ] {
            let src = root.path().join(at).join("program/src");
            fs::create_dir_all(&src).unwrap();
            fs::write(src.join("lib.rs"), export).unwrap();
        }
        let seats = seats(&read(root.path()).unwrap()).unwrap();
        assert!(seats.contains("\"chat\" => chain.seat_awaiting::<chat::Chat>(id),"));
        assert!(seats.contains("\"base\" => chain.seat::<base::Base>(id),"));
    }

    #[test]
    fn a_role_is_recorded_by_its_own_crate() {
        let root = tree();
        assert!(read(root.path()).unwrap().roles.is_empty());
        write(root.path(), "roles/bells", "bells-role", "");
        let found = read(root.path()).unwrap();
        let recorded = roles_interfaces(&found.roles);
        assert!(recorded.contains("pub const ROLES: &[&str] = &[\"bells-role\", ];"));
        let arm = "\"bells-role\" => program::schema::contract::<bells_role::Contract>(),";
        assert!(recorded.contains(arm), "{recorded}");
        let links = "[dependencies]\nbase = { path = \"\" }\nchat = { path = \"\" }\nlone = { path = \"\" }\n";
        assert_eq!(unlinked(&found, links, false).unwrap(), ["bells-role"]);
        let parts = links.replace("path = \"\"", "path = \"\", optional = true");
        assert!(unlinked(&found, &parts, true).unwrap().is_empty());
    }

    #[test]
    fn a_founded_view_is_known_by_its_crate() {
        let founding = "[[blobs]]\nname = \"o/lens\"\ncode = \"a_lens_view.wasm\"\n";
        assert_eq!(founded_views(founding).unwrap(), ["a-lens-view"]);
        assert!(founded_views("[[blobs]]\nname = \"o/lens\"\n").is_err());
    }

    #[test]
    fn the_lists_come_from_the_crates_folders() {
        let root = tree();
        assert_eq!(read(root.path()).unwrap().manifests.len(), 6);
        let lists = derived(root.path()).unwrap();
        assert_eq!(lists.viewed, [pair("chat", "chat_view")]);
        assert_eq!(lists.unviewed, ["base"]);
        assert_eq!(lists.unfounded, ["lone"]);
        assert_eq!(lists.rides, [pair("chat", "chat_view")]);
        assert_eq!(lists.alone, ["explorer_view"]);
    }

    #[test]
    fn a_program_that_marks_what_its_ops_take_away_holds_a_warning_crate() {
        let root = tree();
        assert!(derived(root.path()).unwrap().warned.is_empty());
        write(root.path(), "app/chat/warning", "chat-warning", "");
        let lists = derived(root.path()).unwrap();
        assert_eq!(lists.warned, ["chat"]);
        assert!(rust(&lists).contains("pub const WARNED: &[&str] = &[\"chat\", ];"));
        write(root.path(), "app/chat/warning", "chat-danger", "");
        let refused = read(root.path()).unwrap_err();
        assert!(
            refused.ends_with("its warning/ crate is named chat-warning"),
            "{refused}"
        );
        write(root.path(), "app/chat/warning", "chat-warning", "");
        write(
            root.path(),
            "app/chat-view/warning",
            "chat-view-warning",
            "",
        );
        let refused = read(root.path()).unwrap_err();
        let why = "a program's folder holds both its wasm crates, program/ and describe/";
        assert!(refused.ends_with(why), "{refused}");
    }

    #[test]
    fn a_new_program_crate_is_found_by_its_folder_and_founding_asks_only_its_link() {
        let root = tree();
        let links = "[dependencies]\nbase = { path = \"b\" }\nchat = { path = \"c\" }\nlone = { path = \"l\" }\n";
        assert!(
            unlinked(&read(root.path()).unwrap(), links, false)
                .unwrap()
                .is_empty()
        );
        program(root.path(), "app/zed-pad", "zed-pad");
        let crates = read(root.path()).unwrap();
        let lists = derived(root.path()).unwrap();
        assert_eq!(lists.unfounded, ["lone", "zed-pad"]);
        assert!(
            rust(&lists).contains("pub const UNFOUNDED: &[&str] = &[\"lone\", \"zed-pad\", ];")
        );
        let programs: Vec<String> = crates.programs.iter().cloned().collect();
        assert!(interfaces(&programs).contains("\"zed-pad\" => of::<zed_pad::ZedPad>(),"));
        assert_eq!(unlinked(&crates, links, false).unwrap(), ["zed-pad"]);
        let optional = links.replace("\" }", "\", optional = true }");
        assert_eq!(unlinked(&crates, &optional, true).unwrap(), ["zed-pad"]);
        let every = unlinked(&crates, links, true).unwrap();
        assert_eq!(every, ["base", "chat", "lone", "zed-pad"]);
    }

    #[test]
    fn a_program_crates_readme_is_its_guide() {
        let root = tree();
        fs::write(root.path().join("app/chat/README.md"), "# chat\n").unwrap();
        fs::write(root.path().join("app/chat-view/README.md"), "# chat view\n").unwrap();
        let crates = read(root.path()).unwrap();
        assert_eq!(crates.guides.keys().collect::<Vec<_>>(), ["chat"]);
        let readme = crates.guides["chat"].display().to_string();
        assert_eq!(
            readme,
            root.path().join("app/chat/README.md").display().to_string()
        );
        let arm = format!("        \"chat\" => include_str!({readme:?}),\n");
        assert!(guides(&crates.guides).contains(&arm));
    }

    #[test]
    fn a_view_that_rides_no_program_or_a_taken_one_is_refused() {
        let root = tree();
        write(root.path(), "app/chat-pad", "chat-pad", RIDES_CHAT);
        let refused = derived(root.path()).unwrap_err();
        assert_eq!(
            refused,
            "chat-pad and chat-view ride chat, and a program packs one view: chat's Cargo.toml names it (view)"
        );
        fs::remove_dir_all(root.path().join("app/chat-pad")).unwrap();
        let gone = RIDES_CHAT.replace("chat", "gone");
        write(root.path(), "app/gone-view", "gone-view", &gone);
        let refused = derived(root.path()).unwrap_err();
        assert!(
            refused.starts_with("gone-view rides gone, which is no program"),
            "{refused}"
        );
    }

    #[test]
    fn a_program_several_views_ride_packs_the_one_its_manifest_names() {
        let root = tree();
        write(root.path(), "app/chat-pad", "chat-pad", RIDES_CHAT);
        let packs = |view: &str| format!("[package.metadata.ducktape]\nview = \"{view}\"\n");
        write(root.path(), "app/chat", "chat", &packs("chat-pad"));
        let lists = derived(root.path()).unwrap();
        assert_eq!(lists.rides, [pair("chat", "chat_pad")]);
        assert_eq!(lists.viewed, [pair("chat", "chat_pad")]);
        assert_eq!(
            lists.riders,
            [pair("chat", "chat_pad"), pair("chat", "chat_view")]
        );
        write(root.path(), "app/chat", "chat", &packs("explorer-view"));
        let refused = derived(root.path()).unwrap_err();
        assert!(
            refused.starts_with("chat packs explorer-view, which does not ride it"),
            "{refused}"
        );
    }

    #[test]
    fn a_program_crate_without_both_wasm_crates_or_with_a_misnamed_one_is_refused() {
        let root = tree();
        fs::remove_dir_all(root.path().join("app/lone/describe")).unwrap();
        let refused = read(root.path()).unwrap_err();
        let why = "a program's folder holds both its wasm crates, program/ and describe/";
        assert!(refused.ends_with(why), "{refused}");
        write(root.path(), "app/lone/describe", "lone-module", "");
        let refused = read(root.path()).unwrap_err();
        assert!(
            refused.ends_with("its describe/ crate is named lone-describe"),
            "{refused}"
        );
    }

    #[test]
    fn a_program_founded_under_an_owner_is_its_name_s_crate() {
        let root = tree();
        let owned = FOUNDING.replace("\"chat\"", "\"ducktape-industries/chat\"");
        let founded = founded(&owned, named).unwrap();
        assert_eq!(founded, ["base", "chat"]);
        let lists = lists(&read(root.path()).unwrap(), &founded).unwrap();
        assert_eq!(lists.viewed, [pair("chat", "chat_view")]);
    }

    #[test]
    fn founding_what_no_crate_holds_or_a_crate_out_of_its_folder_is_refused() {
        let root = tree();
        let crates = read(root.path()).unwrap();
        let refused = lists(&crates, &["gone".to_owned()]).unwrap_err();
        assert_eq!(
            refused,
            "founding.toml founds gone, which is no program crate"
        );
        write(root.path(), "app/odd", "even", "");
        let refused = read(root.path()).unwrap_err();
        let why = "even sits in another folder; make names a crate by its folder";
        assert!(refused.ends_with(why), "{refused}");
    }

    #[test]
    fn an_extensions_chain_is_a_program_named_by_its_extension() {
        let root = tree();
        program(root.path(), "halo-extension-run/chain", "run");
        write(
            root.path(),
            "halo-extension-run/contract",
            "run-contract",
            "",
        );
        program(root.path(), "halo-extension-peek/halo", "peek-halo");
        let crates = read(root.path()).unwrap();
        assert!(crates.programs.contains("run"));
        assert!(
            !crates.programs.contains("peek-halo") && !crates.programs.contains("run-contract")
        );
        assert_eq!(derived(root.path()).unwrap().unfounded, ["lone", "run"]);
        program(
            root.path(),
            "halo-extension-odd/chain",
            "halo-extension-odd",
        );
        let refused = read(root.path()).unwrap_err();
        let why = "halo-extension-odd sits in another folder; an extension's chain crate is named by its extension";
        assert!(refused.ends_with(why), "{refused}");
    }

    fn faults(root: &Path) -> Vec<String> {
        coupled(&[&root.join("crates")], &[root]).unwrap()
    }

    #[test]
    fn whatever_speaks_to_a_program_links_its_contract() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path();
        let links = |to: &str| format!("[dependencies]\n{to}\n");
        let chat = "chat = { path = \"../chat\" }";
        fs::write(
            path.join("Cargo.toml"),
            "[workspace.dependencies]\nchat = { path = \"crates/app/chat\" }\n",
        )
        .unwrap();
        program(path, "crates/app/chat", "chat");
        let own = links("chat = { path = \"..\" }");
        write(path, "crates/app/chat/program", "chat-program", &own);
        let bare = faults(path);
        assert_eq!(bare.len(), 1, "{bare:?}");
        assert!(
            bare[0].ends_with("app/chat has no contract crate"),
            "{bare:?}"
        );

        write(path, "crates/app/chat/contract", "chat-contract", "");
        let speaks = links("chat-contract = { path = \"../chat/contract\" }");
        let tested = format!("{speaks}[dev-dependencies]\n{chat}\n");
        write(path, "crates/app/chat-view", "chat-view", &tested);
        write(path, "crates/app/founding", "founding", &links(chat));
        let lent = links("chat = { path = \"../chat\", optional = true }");
        write(path, "crates/app/program-parts", "program-parts", &lent);
        let node = links("chat = { path = \"../../app/chat\" }");
        write(path, "crates/halo-extension-chat/halo", "chat-halo", &node);
        assert!(faults(path).is_empty());

        write(path, "crates/app/a", "a", &links(chat));
        write(
            path,
            "crates/halo-extension-files/halo",
            "files-halo",
            &node,
        );
        let optional = "chat = { path = \"../chat\", optional = true }";
        write(path, "crates/app/b", "b", &links(optional));
        write(path, "crates/app/c", "c", &links("chat.workspace = true"));
        let native = format!("[target.'cfg(unix)'.dependencies]\n{chat}\n");
        write(path, "crates/app/d", "d", &native);
        let all = [
            "a links chat",
            "b links chat",
            "c links chat",
            "d links chat",
            "files-halo links chat",
        ];
        assert_eq!(faults(path), all);
    }

    #[test]
    fn an_extensions_node_code_links_its_own_chain_and_no_other() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path();
        fs::write(path.join("Cargo.toml"), "[workspace]\n").unwrap();
        for name in ["run", "peek"] {
            let folder = format!("crates/halo-extension-{name}");
            program(path, &format!("{folder}/chain"), name);
            write(
                path,
                &format!("{folder}/contract"),
                &format!("{name}-contract"),
                "",
            );
        }
        let halo = "[dependencies]\nrun = { path = \"../chain\" }\npeek = { path = \"../../halo-extension-peek/chain\" }\n";
        write(path, "crates/halo-extension-run/halo", "run-halo", halo);
        assert_eq!(faults(path), ["run-halo links peek"]);
    }

    #[test]
    fn a_programs_contract_sits_in_its_folder_and_an_extensions_beside_its_chain() {
        let root = tree();
        let path = root.path();
        program(path, "halo-extension-run/chain", "run");
        let listed = contracts(&read(path).unwrap(), path).unwrap();
        assert!(
            listed.contains("(\"chat\", \"app/chat/contract\")"),
            "{listed}"
        );
        assert!(
            listed.contains("(\"run\", \"halo-extension-run/contract\")"),
            "{listed}"
        );
    }
}
