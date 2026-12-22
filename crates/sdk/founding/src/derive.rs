//! Founding's program lists, from the crates' own folders: a crate under crates/system, crates/app
//! or an extension's chain (crates/halo-extension-<name>/chain, named <name>) whose folder holds its
//! program/ and describe/ crates is a program, and one with a warning/ crate marks what its ops
//! take away; a view that ships says so (`ships`, `rides`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

pub const GROUPS: [&str; 2] = ["system", "app"];
pub const EXTENSION: &str = "halo-extension-";

#[derive(Debug, Default)]
pub struct Crates {
    pub programs: BTreeSet<String>,
    pub warned: BTreeSet<String>,
    pub rides: BTreeMap<String, String>,
    pub alone: BTreeSet<String>,
    pub manifests: Vec<PathBuf>,
    pub guides: BTreeMap<String, PathBuf>,
    pub homes: BTreeMap<String, PathBuf>,
}

#[derive(Debug, Default)]
pub struct Lists {
    pub viewed: Vec<(String, String)>,
    pub unviewed: Vec<String>,
    pub unfounded: Vec<String>,
    pub warned: Vec<String>,
    pub rides: Vec<(String, String)>,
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
    Ok(found)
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

pub fn calls(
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
    let mut calls = BTreeMap::new();
    for (name, manifest) in &crates.homes {
        let at = |why: String| format!("{}: {why}", manifest.display());
        let text = fs::read_to_string(manifest).map_err(|why| at(why.to_string()))?;
        let table: Table = toml::from_str(&text).map_err(|why| at(why.to_string()))?;
        let Some(dependencies) = table.get("dependencies").and_then(Value::as_table) else {
            continue;
        };
        let home = manifest.parent().unwrap_or(Path::new("."));
        let mut called = BTreeSet::new();
        for (dependency, spec) in dependencies {
            let own = spec
                .get("path")
                .and_then(Value::as_str)
                .map(|path| home.join(path));
            let inherited = spec.get("workspace").and_then(Value::as_bool) == Some(true);
            let listed = shared
                .and_then(|shared| shared.get(dependency))
                .and_then(|listed| listed.get("path"))
                .and_then(Value::as_str)
                .filter(|_| inherited)
                .map(|path| workspace_dir.join(path));
            let Some(folder) = own.or(listed).and_then(|path| path.canonicalize().ok()) else {
                continue;
            };
            if let Some(callee) = program_at(&folders, &folder) {
                called.insert(callee.to_owned());
            }
        }
        called.remove(name);
        if !called.is_empty() {
            calls.insert(name.clone(), called.into_iter().collect());
        }
    }
    Ok(calls)
}

fn program_at<'a>(folders: &'a BTreeMap<PathBuf, String>, folder: &Path) -> Option<&'a str> {
    if let Some(program) = folders.get(folder) {
        return Some(program);
    }
    if folder.file_name()? != "contract" {
        return None;
    }
    let parent = folder.parent()?;
    let owner = folders
        .get(parent)
        .or_else(|| folders.get(&parent.join("chain")))?;
    Some(owner)
}

pub fn crate_of(id: &str) -> &str {
    id.rsplit_once('/').map_or(id, |(_, name)| name)
}

pub fn founded(founding: &str) -> Result<Vec<String>, String> {
    let table: Table = toml::from_str(founding).map_err(|why| format!("founding.toml: {why}"))?;
    let programs = table
        .get("programs")
        .and_then(Value::as_array)
        .ok_or("founding.toml founds no [[programs]]")?;
    programs
        .iter()
        .map(|program| {
            let id = program.get("id").and_then(Value::as_str);
            id.map(|id| crate_of(id).to_owned())
                .ok_or_else(|| "founding.toml: a [[programs]] entry has no id".to_owned())
        })
        .collect()
}

pub fn lists(crates: &Crates, founded: &[String]) -> Result<Lists, String> {
    let mut view_of: BTreeMap<&str, &str> = BTreeMap::new();
    for (view, program) in &crates.rides {
        if !crates.programs.contains(program) {
            return Err(format!(
                "{view} rides {program}, which is no program: no crate of that name under crates/system, crates/app or an extension's chain holds program/ and describe/ crates"
            ));
        }
        if let Some(other) = view_of.insert(program, view) {
            return Err(format!(
                "{other} and {view} both ride {program}: a program packs one view"
            ));
        }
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
    lists.alone = crates.alone.iter().map(|view| module(view)).collect();
    Ok(lists)
}

pub fn unlinked(crates: &Crates, manifest: &str) -> Result<Vec<String>, String> {
    let table: Table =
        toml::from_str(manifest).map_err(|why| format!("founding's Cargo.toml: {why}"))?;
    let links = table.get("dependencies").and_then(Value::as_table);
    let linked =
        |program: &&String| links.is_some_and(|links| links.contains_key(program.as_str()));
    Ok(crates
        .programs
        .iter()
        .filter(|program| !linked(program))
        .cloned()
        .collect())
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
                "        {program:?} => of::<{}::{}>(),\n",
                module(program),
                title(program)
            )
        })
        .collect();
    format!(
        "fn interface(program: &str) -> Option<Interface> {{\n    let interface = match program {{\n{arms}        _ => return None,\n    }};\n    Some(interface)\n}}\n"
    )
}

pub fn called(calls: &BTreeMap<String, Vec<String>>) -> String {
    let arms: String = calls
        .iter()
        .map(|(program, callees)| {
            let callees: String = callees
                .iter()
                .map(|callee| format!("{callee:?}, "))
                .collect();
            format!("        {program:?} => &[{callees}],\n")
        })
        .collect();
    format!(
        "fn calls(program: &str) -> &'static [&'static str] {{\n    match program {{\n{arms}        _ => &[],\n    }}\n}}\n"
    )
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
        "fn guide(program: &str) -> &'static str {{\n    match program {{\n{arms}        _ => \"\",\n    }}\n}}\n"
    )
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

    fn derived(root: &Path) -> Result<Lists, String> {
        lists(&read(root)?, &founded(FOUNDING)?)
    }

    #[test]
    fn a_program_calls_each_program_crate_or_contract_its_manifest_links() {
        let root = tree();
        let path = root.path();
        let chat = "[dependencies]\nbase-contract = { path = \"../../system/base/contract\" }\nlone = { workspace = true }\nview = { path = \"../chat-view\" }\nmissing = { path = \"../gone\" }\nchat = { path = \".\" }\n";
        program(path, "app/chat", "chat");
        write(path, "app/chat", "chat", chat);
        write(path, "system/base/contract", "base-contract", "");
        let workspace = "[workspace.dependencies]\nlone = { path = \"app/lone\" }\n";
        let calls = calls(&read(path).unwrap(), workspace, path).unwrap();
        let chat = calls.get("chat").cloned().unwrap_or_default();
        assert_eq!(chat, ["base", "lone"]);
        assert_eq!(calls.len(), 1, "base and lone call nothing");
        let written = called(&calls);
        assert!(written.contains("\"chat\" => &[\"base\", \"lone\", ],"));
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
            unlinked(&read(root.path()).unwrap(), links)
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
        assert_eq!(unlinked(&crates, links).unwrap(), ["zed-pad"]);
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
            "chat-pad and chat-view both ride chat: a program packs one view"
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
        assert_eq!(founded(&owned).unwrap(), ["base", "chat"]);
        let lists = lists(&read(root.path()).unwrap(), &founded(&owned).unwrap()).unwrap();
        assert_eq!(lists.viewed, [pair("chat", "chat_view")]);
        assert_eq!(crate_of("base"), "base");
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
}
