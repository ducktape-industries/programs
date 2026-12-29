//! Where a name in a Rust file is defined across its repository, by a token
//! scan and no compiler: the file's own items first, then the files its `use`
//! paths and module tree name, read at the commit being browsed.
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;

use view::Host;
use view::host::Error;
use view::prelude::*;

use crate::api::Ask;
use crate::blob::Lines;
use crate::editor::{Definition, Editor, Found, Pointed, definitions};
use forge_contract::{EntryKind, Query, Reply, TreeInfo};
use symbols::Item;

/// A name a file's `use` brings in: what it is called here, its own name and the module path before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Import {
    pub(crate) name: String,
    pub(crate) real: String,
    pub(crate) module: Vec<String>,
}

/// The open file as the editor reads it.
pub(crate) struct Opened {
    pub(crate) path: Rc<[u8]>,
    pub(crate) oid: Rc<str>,
    pub(crate) lines: Rc<Lines>,
    pub(crate) items: Rc<Vec<Item>>,
}

/// The name under the pointer: its key among lookups, and what the open file itself defines for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Aim {
    pub(crate) key: String,
    pub(crate) name: String,
    pub(crate) local: Vec<Definition>,
}

fn split_top(inner: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut from = 0;
    for (at, c) in inner.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(inner[from..at].trim());
                from = at + 1;
            }
            _ => {}
        }
    }
    parts.push(inner[from..].trim());
    parts.retain(|part| !part.is_empty());
    parts
}

fn expand(prefix: &[String], tree: &str, out: &mut Vec<Import>) {
    if let Some(open) = tree.find('{') {
        let head = tree[..open].trim_end_matches("::");
        let close = tree.rfind('}').unwrap_or(tree.len());
        let mut prefix = prefix.to_vec();
        prefix.extend(
            head.split("::")
                .filter(|segment| !segment.is_empty())
                .map(str::to_owned),
        );
        for part in split_top(&tree[open + 1..close]) {
            match (part, prefix.split_last()) {
                ("self", Some((last, module))) => out.push(Import {
                    name: last.clone(),
                    real: last.clone(),
                    module: module.to_vec(),
                }),
                _ => expand(&prefix, part, out),
            }
        }
        return;
    }
    let (path, alias) = match tree.split_once(" as ") {
        Some((path, alias)) => (path, Some(alias.trim())),
        None => (tree, None),
    };
    let mut module = prefix.to_vec();
    module.extend(
        path.split("::")
            .filter(|segment| !segment.is_empty())
            .map(str::to_owned),
    );
    let Some(real) = module.pop() else {
        return;
    };
    let name = alias.map(str::to_owned).unwrap_or_else(|| real.clone());
    if name != "_" {
        out.push(Import { name, real, module });
    }
}

pub(crate) fn imports(text: &str) -> Vec<Import> {
    let mut out = Vec::new();
    let mut held: Option<String> = None;
    for line in text.lines() {
        let trimmed = line.trim();
        let statement = match held.take() {
            Some(mut so_far) => {
                so_far.push(' ');
                so_far.push_str(trimmed);
                so_far
            }
            None => {
                let leads = ["", "pub ", "pub(crate) ", "pub(super) "];
                let uses = leads
                    .iter()
                    .filter_map(|lead| trimmed.strip_prefix(lead))
                    .find_map(|statement| statement.strip_prefix("use "));
                match uses {
                    Some(body) => body.to_owned(),
                    None => continue,
                }
            }
        };
        if !statement.ends_with(';') {
            held = Some(statement);
            continue;
        }
        let spaced = statement
            .trim_end_matches(';')
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let compact = spaced
            .replace(" ::", "::")
            .replace(":: ", "::")
            .replace("{ ", "{")
            .replace(" }", "}")
            .replace(" ,", ",")
            .replace(", ", ",");
        expand(&[], &compact, &mut out);
    }
    out
}

pub(crate) fn qualifier(row: &str, start: usize) -> Vec<String> {
    let mut segments = Vec::new();
    let mut end = start;
    while row[..end].ends_with("::") {
        let before = end - 2;
        let from = row[..before]
            .char_indices()
            .rev()
            .take_while(|(_, c)| *c == '_' || c.is_alphanumeric())
            .last()
            .map_or(before, |(at, _)| at);
        if from == before {
            break;
        }
        segments.push(row[from..before].to_owned());
        end = from;
    }
    segments.reverse();
    segments
}

fn dir(path: &str) -> String {
    path.rfind('/')
        .map_or(String::new(), |at| path[..at].to_owned())
}

fn join(dir: &str, name: &str) -> String {
    match dir.is_empty() {
        true => name.to_owned(),
        false => format!("{dir}/{name}"),
    }
}

fn crate_root(file: &str) -> String {
    let at = file
        .match_indices("src/")
        .map(|(at, _)| at)
        .find(|at| *at == 0 || file.as_bytes()[at - 1] == b'/');
    match at {
        Some(at) => file[..at + 3].to_owned(),
        None => dir(file),
    }
}

fn module_dir(file: &str) -> String {
    let name = file.rsplit('/').next().unwrap_or(file);
    let stem = name.strip_suffix(".rs").unwrap_or(name);
    match stem {
        "lib" | "main" | "mod" => dir(file),
        _ => join(&dir(file), stem),
    }
}

pub(crate) fn module_files(file: &str, module: &[String]) -> Vec<String> {
    let root = crate_root(file);
    let mut segments = module.iter().map(String::as_str).peekable();
    let mut at = match segments.peek() {
        Some(&"crate") => {
            segments.next();
            root.clone()
        }
        _ => module_dir(file),
    };
    let mut rest = Vec::new();
    for segment in segments {
        match segment {
            "self" => {}
            "super" => at = dir(&at),
            named => rest.push(named),
        }
    }
    if rest.is_empty() {
        return match at == root {
            true => vec![join(&at, "lib.rs"), join(&at, "main.rs")],
            false => vec![format!("{at}.rs"), join(&at, "mod.rs")],
        };
    }
    let base = join(&at, &rest.join("/"));
    vec![format!("{base}.rs"), format!("{base}/mod.rs")]
}

pub(crate) fn candidates(
    file: &str,
    imports: &[Import],
    qualifier: &[String],
    word: &str,
) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut add = |module: &[String], wanted: &str| {
        for path in module_files(file, module) {
            let pair = (path, wanted.to_owned());
            if !out.contains(&pair) {
                out.push(pair);
            }
        }
    };
    let globs: Vec<&Import> = imports.iter().filter(|import| import.real == "*").collect();
    let Some((first, rest)) = qualifier.split_first() else {
        for import in imports.iter().filter(|import| import.name == word) {
            add(&import.module, &import.real);
        }
        for glob in &globs {
            add(&glob.module, word);
        }
        return out;
    };
    let typed = format!("{}::{word}", qualifier[qualifier.len() - 1]);
    let relative = matches!(first.as_str(), "crate" | "self" | "super");
    let mut modules: Vec<Vec<String>> = match relative {
        true => vec![qualifier.to_vec()],
        false => imports
            .iter()
            .filter(|import| import.name == *first)
            .map(|import| {
                let mut module = import.module.clone();
                module.push(import.real.clone());
                module.extend(rest.iter().cloned());
                module
            })
            .collect(),
    };
    if modules.is_empty() {
        modules.push(
            std::iter::once("self".to_owned())
                .chain(qualifier.iter().cloned())
                .collect(),
        );
    }
    for module in modules {
        add(&module, word);
        add(&module[..module.len() - 1], &typed);
    }
    if !relative {
        for glob in &globs {
            add(&glob.module, &typed);
        }
    }
    out
}

async fn resolve(
    host: Host,
    repo: String,
    at: String,
    lookups: Vec<(String, String)>,
) -> Result<Vec<Definition>, Error> {
    let mut listed: BTreeMap<String, Vec<TreeInfo>> = BTreeMap::new();
    let mut found = Vec::new();
    for (file, wanted) in lookups {
        let folder = dir(&file);
        let name = file.rsplit('/').next().unwrap_or(&file).as_bytes().to_vec();
        if !listed.contains_key(&folder) {
            let entries =
                crate::commit::directory(&host, &repo, &at, folder.clone().into_bytes()).await?;
            listed.insert(folder.clone(), entries);
        }
        let Some(entry) = listed[&folder]
            .iter()
            .find(|entry| entry.name == name && entry.kind != EntryKind::Directory)
        else {
            continue;
        };
        let query = Query::Blob {
            repo: repo.clone(),
            oid: entry.oid.clone(),
            range: None,
        };
        let Reply::Blob { blob, .. } = host.ask::<Ask>(query).await? else {
            continue;
        };
        let text = String::from_utf8_lossy(&blob.bytes).into_owned();
        let rows: Vec<String> = text.split('\n').map(str::to_owned).collect();
        let lines = Lines::of(rows);
        let items = symbols::items(&text);
        found.extend(definitions(
            file.as_bytes(),
            &entry.oid,
            &lines,
            &items,
            &wanted,
            false,
        ));
    }
    Ok(found)
}

impl Editor {
    /// `at` is the commit browsed: a name is looked up in the files as they are there.
    pub(crate) fn aim(
        &mut self,
        pointed: Option<Pointed>,
        opened: &Opened,
        at: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(pointed) = pointed else {
            self.target = None;
            self.point(None, cx);
            return;
        };
        let same = (self.pointed.as_ref()).is_some_and(|was| was.names(&pointed));
        let Some(row) = opened.lines.rows.get(pointed.line - 1) else {
            return;
        };
        let word = row[pointed.word.clone()].to_owned();
        let qualifier = qualifier(row, pointed.word.start);
        self.point(Some(pointed), cx);
        if same && self.target.is_some() {
            return;
        }
        let qualified = match qualifier.last() {
            Some(last) => format!("{last}::{word}"),
            None => word.clone(),
        };
        let local = definitions(
            &opened.path,
            &opened.oid,
            &opened.lines,
            &opened.items,
            &qualified,
            qualifier.is_empty(),
        );
        let key = format!(
            "{} {} {}::{word}",
            at.as_deref().unwrap_or_default(),
            opened.oid,
            qualifier.join("::")
        );
        self.follow_when_found = false;
        self.target = Some(Aim {
            key: key.clone(),
            name: word.clone(),
            local: local.clone(),
        });
        let asked = matches!(
            self.resolved.get(&key),
            Some(Found::Asking | Found::Defined(_))
        );
        let known = !local.is_empty() || asked;
        if known {
            return;
        }
        let path = String::from_utf8_lossy(&opened.path).into_owned();
        let lookups = candidates(
            &path,
            &imports(&opened.lines.rows.join("\n")),
            &qualifier,
            &word,
        );
        let Some(at) = at.filter(|_| !lookups.is_empty()) else {
            self.resolved.insert(key, Found::Defined(Vec::new()));
            return;
        };
        self.resolved.insert(key.clone(), Found::Asking);
        cx.land(
            resolve(cx.host(), self.repo.clone(), at, lookups),
            move |editor, found, cx| editor.resolved(key, word, found, cx),
        )
        .detach();
    }

    fn resolved(
        &mut self,
        key: String,
        name: String,
        found: Result<Vec<Definition>, Error>,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        let is_aimed = (self.target.as_ref()).is_some_and(|aim| aim.key == key);
        let follows = is_aimed && std::mem::take(&mut self.follow_when_found);
        let found = match found {
            Ok(found) => found,
            Err(error) => {
                let why = view::design::failure(&Err(error)).unwrap_or_default();
                self.resolved.insert(key, Found::Failed(why));
                return;
            }
        };
        self.resolved.insert(key, Found::Defined(found.clone()));
        if follows {
            self.go_to(found, self.pointed_at(), &name, cx);
        }
    }

    fn pointed_at(&self) -> (f32, f32) {
        (self.pointed.as_ref()).map_or((0., 0.), |pointed| pointed.at)
    }

    pub(crate) fn step_name(
        &mut self,
        step: design::CellStep,
        names: &[Range<usize>],
        opened: &Opened,
        browsed: Option<String>,
        at: (f32, f32),
        cx: &mut Context<Self>,
    ) {
        let line = self.stands_in(&opened.oid);
        let to = step.land(self.name_on(line, names), names.len());
        let word = to.checked_sub(1).and_then(|at| names.get(at)).cloned();
        let pointed = word.map(|word| Pointed { line, word, at });
        self.aim(pointed, opened, browsed, cx);
    }

    pub(crate) fn aimed(&self) -> Option<(String, Found)> {
        let aim = self.target.as_ref()?;
        self.pointed.as_ref()?;
        let found = match aim.local.is_empty() {
            false => Found::Defined(aim.local.clone()),
            true => (self.resolved.get(&aim.key))
                .cloned()
                .unwrap_or(Found::Asking),
        };
        Some((aim.name.clone(), found))
    }

    pub(crate) fn follow(&mut self, cx: &mut Context<Self>) {
        let Some((name, found)) = self.aimed() else {
            return;
        };
        match found {
            Found::Defined(found) => self.go_to(found, self.pointed_at(), &name, cx),
            Found::Asking => self.follow_when_found = true,
            Found::Failed(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(found: &[Import]) -> Vec<(String, String, String)> {
        found
            .iter()
            .map(|import| {
                (
                    import.name.clone(),
                    import.real.clone(),
                    import.module.join("::"),
                )
            })
            .collect()
    }

    #[test]
    fn use_statements_name_what_they_bring_in_through_groups_aliases_and_globs() {
        let text = "use crate::blob::{self, Lines};\nuse super::{a::B as C, *};\npub(crate) use std::rc::Rc;\nuse forge::{\n    Query,\n    Reply,\n};\nfn main() {}\n";
        let expected = [
            ("blob", "blob", "crate"),
            ("Lines", "Lines", "crate::blob"),
            ("C", "B", "super::a"),
            ("*", "*", "super"),
            ("Rc", "Rc", "std::rc"),
            ("Query", "Query", "forge"),
            ("Reply", "Reply", "forge"),
        ]
        .map(|(name, real, module)| (name.to_owned(), real.to_owned(), module.to_owned()));
        assert_eq!(named(&imports(text)), expected);
    }

    #[test]
    fn a_qualifier_is_the_path_written_before_a_name() {
        let row = "let x = crate::blob::Lines::new();";
        let start = row.find("new").unwrap();
        assert_eq!(qualifier(row, start), ["crate", "blob", "Lines"]);
        assert!(qualifier(row, row.find("crate").unwrap()).is_empty());
    }

    #[test]
    fn a_module_path_is_the_files_that_may_hold_it() {
        let file = "crates/app/forge-view/src/ui/editor.rs";
        let path = |module: &[&str]| {
            module_files(
                file,
                &module.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            )
        };
        assert_eq!(
            path(&["crate", "blob"]),
            [
                "crates/app/forge-view/src/blob.rs",
                "crates/app/forge-view/src/blob/mod.rs"
            ]
        );
        assert_eq!(
            path(&["super", "components"]),
            [
                "crates/app/forge-view/src/ui/components.rs",
                "crates/app/forge-view/src/ui/components/mod.rs"
            ]
        );
        assert_eq!(
            path(&["crate"]),
            [
                "crates/app/forge-view/src/lib.rs",
                "crates/app/forge-view/src/main.rs"
            ]
        );
    }

    #[test]
    fn a_type_qualified_name_is_looked_up_beside_its_type() {
        let found = imports("use crate::config::Config;\n");
        let lookups = candidates("src/main.rs", &found, &["Config".to_owned()], "parse");
        assert!(
            lookups.contains(&("src/config.rs".to_owned(), "Config::parse".to_owned())),
            "{lookups:?}"
        );
        let plain = candidates("src/main.rs", &found, &[], "Config");
        assert_eq!(plain[0], ("src/config.rs".to_owned(), "Config".to_owned()));
    }
}
