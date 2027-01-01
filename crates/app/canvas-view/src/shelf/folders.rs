//! Where each canvas stands on the shelf: by its folder, or by what a person types of its name.
use std::collections::BTreeMap;
use std::rc::Rc;

use canvas_files::EXTENSION;
use files_trait::BlobId;

const SHARED: &str = "/shared/";

/// A canvas as files lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub path: String,
    pub file: BlobId,
    pub changed: Option<u64>,
}

impl Listed {
    pub fn name(&self) -> &str {
        let file = &self.path[self.folder().len()..];
        let name = file.strip_suffix(EXTENSION);
        name.and_then(|name| name.strip_suffix('.')).unwrap_or(file)
    }

    pub fn folder(&self) -> &str {
        self.path.rfind('/').map_or("", |at| &self.path[..=at])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Folder {
        path: String,
        name: String,
        count: usize,
        deep: usize,
    },
    Canvas {
        canvas: Rc<Listed>,
        folder: Option<String>,
    },
}

impl Line {
    pub fn of(canvas: &Rc<Listed>, folder: &str) -> Line {
        let within = within(canvas.folder(), folder);
        Line::Canvas {
            canvas: canvas.clone(),
            folder: (!within.is_empty()).then(|| within.to_owned()),
        }
    }

    pub fn is_a_folder(&self) -> bool {
        matches!(self, Line::Folder { .. })
    }

    pub fn canvas(&self) -> Option<&Rc<Listed>> {
        match self {
            Line::Folder { .. } => None,
            Line::Canvas { canvas, .. } => Some(canvas),
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Line::Folder { name, .. } => name,
            Line::Canvas { canvas, .. } => canvas.name(),
        }
    }

    pub fn path(&self) -> &str {
        match self {
            Line::Folder { path, .. } => path,
            Line::Canvas { canvas, .. } => &canvas.path,
        }
    }
}

pub fn shown(folder: &str) -> &str {
    let within = folder.strip_prefix(SHARED).unwrap_or(folder);
    match within.trim_matches('/') {
        "" => folder,
        within => within,
    }
}

fn within<'p>(path: &'p str, folder: &str) -> &'p str {
    match folder {
        "" if matches!(path, SHARED | "/") => "",
        "" => shown(path),
        folder => path[folder.len()..].trim_end_matches('/'),
    }
}

pub fn depth(folder: &str) -> usize {
    folder.split('/').filter(|name| !name.is_empty()).count()
}

/// How many screens over the first one the list of a folder stands, one for each level `above` climbs.
/// The app draws the screen under a swipe by this number, so it counts screens and never parts of a path.
pub fn screens_over(canvases: &[Rc<Listed>], folder: &str) -> usize {
    let levels = std::iter::successors(Some(folder.to_owned()), |at| Some(above(canvases, at)));
    levels.take_while(|at| !at.is_empty()).count()
}

fn common<'a>(held: &[&'a Rc<Listed>]) -> &'a str {
    let first = held.first().map_or("", |canvas| canvas.folder());
    held.iter().fold(first, |common, canvas| {
        let pairs = common.bytes().zip(canvas.path.bytes());
        let alike = pairs.take_while(|(one, other)| one == other).count();
        let slash = common.as_bytes()[..alike]
            .iter()
            .rposition(|one| *one == b'/');
        slash.map_or("", |at| &common[..=at])
    })
}

fn beneath<'c>(canvases: &'c [Rc<Listed>], folder: &str) -> impl Iterator<Item = &'c Rc<Listed>> {
    canvases
        .iter()
        .filter(move |one| one.path.starts_with(folder))
}

pub fn all_in(canvases: &[Rc<Listed>], folder: &str) -> Vec<Line> {
    let lines = beneath(canvases, folder).map(|canvas| Line::of(canvas, folder));
    lines.collect()
}

fn holder<'c>(canvas: &'c Listed, folder: &str) -> Option<&'c str> {
    let from = match folder {
        "" if canvas.path.starts_with(SHARED) => SHARED.len(),
        "" => 1,
        folder => folder.len(),
    };
    let at = canvas.path[from..].find('/')?;
    Some(&canvas.path[..=from + at])
}

pub fn level(canvases: &[Rc<Listed>], folder: &str) -> Vec<Line> {
    let mut folders: BTreeMap<&str, Vec<&Rc<Listed>>> = BTreeMap::new();
    for canvas in beneath(canvases, folder) {
        if let Some(holder) = holder(canvas, folder) {
            folders.entry(holder).or_default().push(canvas);
        }
    }
    if !folder.is_empty() {
        folders.retain(|_, held| held.len() > 1);
    }
    let lines = folders.values().map(|held| {
        let path = common(held);
        Line::Folder {
            path: path.to_owned(),
            name: within(path, folder).to_owned(),
            count: held.len(),
            deep: 0,
        }
    });
    let mut lines: Vec<Line> = lines.collect();
    lines.sort_by_cached_key(|line| words::fold(line.name()));
    let own = beneath(canvases, folder).filter(|canvas| {
        let holder = holder(canvas, folder);
        holder.is_none_or(|holder| !folders.contains_key(holder))
    });
    let own = own.map(|canvas| Line::of(canvas, folder));
    lines.extend(own);
    lines
}

pub fn tree(canvases: &[Rc<Listed>], chosen: &str) -> Vec<Line> {
    let mut tree = Vec::new();
    grow(canvases, "", chosen, 0, &mut tree);
    tree
}

fn grow(canvases: &[Rc<Listed>], folder: &str, chosen: &str, inside: usize, tree: &mut Vec<Line>) {
    for mut line in level(canvases, folder) {
        let Line::Folder { path, deep, .. } = &mut line else {
            continue;
        };
        *deep = inside;
        let path = path.clone();
        tree.push(line);
        if chosen.starts_with(&path) {
            grow(canvases, &path, chosen, inside + 1, tree);
        }
    }
}

pub fn above(canvases: &[Rc<Listed>], folder: &str) -> String {
    let mut above = String::new();
    loop {
        let lines = level(canvases, &above).into_iter();
        let next = lines.map(|line| line.path().to_owned());
        let next = next.filter(|path| path.ends_with('/') && path != folder);
        match next.into_iter().find(|path| folder.starts_with(path)) {
            Some(next) => above = next,
            None => return above,
        }
    }
}

pub fn found(canvases: &[Rc<Listed>], folder: &str, typed: &str) -> Vec<Line> {
    let terms = words::search_terms(typed);
    let holds = |text: &str| {
        let text = words::fold(text);
        terms.iter().all(|term| text.contains(term))
    };
    let (named, others): (Vec<_>, Vec<_>) =
        beneath(canvases, folder).partition(|canvas| holds(canvas.name()));
    let others = others.into_iter().filter(|canvas| {
        let place = format!("{}/{}", shown(canvas.folder()), canvas.name());
        holds(&place)
    });
    let found = named.into_iter().chain(others);
    found.map(|canvas| Line::of(canvas, "")).collect()
}

#[cfg(test)]
mod tests;
