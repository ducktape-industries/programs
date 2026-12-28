//! Reading a network context's folder: its tree, its context.toml's sections and their texts.
use ::program::{BlobId, Error, Principal, QueryCtx, code, unexpected_reply};
use identity_contract::{AccountNumber, Kind, Profile, Standing};

use serde::Deserialize;

use super::{ContextPiece as Piece, ContextTold as Told, MANIFEST};
use crate::config::LIGHT;

const UNTOLD: &str = "untold";

pub(super) struct Section {
    name: String,
    file: Option<String>,
    folder: Option<String>,
}

pub(super) fn tree(ctx: &QueryCtx, root: &str) -> Result<Option<BlobId>, Error> {
    let asked = files_contract::Query::Stat {
        path: root.to_owned(),
        at: None,
    };
    let entry = match ctx.query(files_contract::PROGRAM, &asked)? {
        files_contract::Reply::Stat { entry, .. } => entry,
        other => return Err(unexpected_reply(files_contract::PROGRAM, "Stat", &other)),
    };
    Ok(entry.and_then(|entry| match entry.node {
        files_contract::Node::Dir { tree, .. } => Some(tree),
        files_contract::Node::File { .. } | files_contract::Node::Symlink { .. } => None,
    }))
}

pub(super) fn context(ctx: &QueryCtx, root: &str, tree: BlobId) -> Result<Told, Error> {
    let mut told = Told {
        root: root.to_owned(),
        tree,
        pieces: Vec::new(),
        entry_folders: Vec::new(),
    };
    let sections = match sections(ctx, root)? {
        Ok(sections) => sections,
        Err(why) => {
            told.pieces.push(problem(&manifest(root), &why));
            return Ok(told);
        }
    };
    for section in sections {
        let name = section.name;
        if let Some(file) = section.file {
            let path = format!("{root}/{file}");
            let said = text(ctx, &path)?.unwrap_or_else(|| format!("({path} is not there)"));
            told.pieces.push(Piece {
                section: name.clone(),
                key: String::new(),
                text: said,
            });
        }
        if let Some(folder) = section.folder {
            let path = format!("{root}/{folder}");
            told.entry_folders.push((name.clone(), path.clone()));
            for (key, said) in entries(ctx, &path)? {
                told.pieces.push(Piece {
                    section: name.clone(),
                    key,
                    text: said,
                });
            }
        }
    }
    Ok(told)
}

fn sections(ctx: &QueryCtx, root: &str) -> Result<Result<Vec<Section>, String>, Error> {
    Ok(match text(ctx, &manifest(root))? {
        Some(text) => parse(&text),
        None => Err("is not there".to_owned()),
    })
}

pub(super) fn parse(text: &str) -> Result<Vec<Section>, String> {
    let table = text
        .parse::<toml::Table>()
        .map_err(|error| error.to_string())?;
    let Some(listed) = table.get("section") else {
        return Ok(Vec::new());
    };
    let Some(listed) = listed.as_array() else {
        return Err("section is not a list of [[section]] tables".to_owned());
    };
    Ok(listed.iter().map(section).collect())
}

/// The light agents a context leaves out.
pub(super) enum Untold {
    Nobody,
    EveryLightOne,
    These(Vec<AccountNumber>),
}

pub(super) fn untold(text: &str) -> Result<Untold, String> {
    let mut table = text
        .parse::<toml::Table>()
        .map_err(|error| error.to_string())?;
    let Some(said) = table.remove(UNTOLD) else {
        return Ok(Untold::Nobody);
    };
    if said.as_str() == Some(LIGHT) {
        return Ok(Untold::EveryLightOne);
    }
    let these = Vec::<AccountNumber>::deserialize(said).map_err(|_| {
        format!("{UNTOLD} is a list of the light agents' account numbers, or \"{LIGHT}\" for each of them")
    })?;
    Ok(Untold::These(these))
}

// one that does not read leaves nobody out, and the sections stand
pub(super) fn leaves_out(ctx: &QueryCtx, root: &str, agent: AccountNumber) -> Result<bool, Error> {
    let said = text(ctx, &manifest(root))?.unwrap_or_default();
    Ok(match untold(&said).unwrap_or(Untold::Nobody) {
        Untold::Nobody => false,
        Untold::EveryLightOne => true,
        Untold::These(these) => these.contains(&agent),
    })
}

pub(super) fn manifest(root: &str) -> String {
    format!("{root}/{MANIFEST}")
}

fn section(listed: &toml::Value) -> Section {
    let field = |name: &str| {
        listed
            .get(name)
            .and_then(toml::Value::as_str)
            .map(str::to_owned)
    };
    Section {
        name: field("name").unwrap_or_else(|| "context".to_owned()),
        file: field("file"),
        folder: field("folder"),
    }
}

pub(super) fn active_agents_only(ctx: &QueryCtx, mut told: Told) -> Result<Told, Error> {
    let mut kept = Vec::with_capacity(told.pieces.len());
    for piece in told.pieces {
        let left_out = match agent_of(&piece) {
            Some(agent) => is_not_active(ctx, agent)?,
            None => false,
        };
        if !left_out {
            kept.push(piece);
        }
    }
    told.pieces = kept;
    Ok(told)
}

fn agent_of(piece: &Piece) -> Option<AccountNumber> {
    piece.key.parse().ok()
}

pub(super) fn agents(told: &Told) -> Vec<AccountNumber> {
    told.pieces.iter().filter_map(agent_of).collect()
}

pub(super) fn is_not_active(ctx: &QueryCtx, number: AccountNumber) -> Result<bool, Error> {
    let standing = match crate::agents::profile(ctx, number)? {
        Some(Profile {
            kind: Kind::Program { standing, .. },
            ..
        }) => standing,
        _ => return Ok(false),
    };
    Ok(standing != Standing::Active)
}

fn problem(path: &str, why: &str) -> Piece {
    Piece {
        section: "context".to_owned(),
        key: String::new(),
        text: format!("{path} {why}: the context's sections can't be read."),
    }
}

fn text(ctx: &QueryCtx, path: &str) -> Result<Option<String>, Error> {
    match crate::copies::read(ctx, path, None) {
        Ok((_, bytes)) => Ok(Some(String::from_utf8_lossy(&bytes).trim().to_owned())),
        Err(error) if error.code == code::NOT_FOUND => Ok(None),
        Err(error) => Ok(Some(format!(
            "({path} does not read: {})",
            crate::calls::refusal(&error)
        ))),
    }
}

fn entries(ctx: &QueryCtx, folder: &str) -> Result<Vec<(String, String)>, Error> {
    let mut entries = Vec::new();
    for path in listed(ctx, folder)? {
        let name = path.rsplit('/').next().unwrap_or_default();
        let key = name.strip_suffix(".md").unwrap_or(name).to_owned();
        let said = text(ctx, &path)?.unwrap_or_default();
        let who = match key.parse::<AccountNumber>() {
            Ok(number) => crate::agents::name_of(ctx, &Principal::Account(number)),
            Err(_) => key.clone(),
        };
        entries.push((key, format!("{who}: {said}")));
    }
    Ok(entries)
}

fn listed(ctx: &QueryCtx, folder: &str) -> Result<Vec<String>, Error> {
    let asked = files_contract::Query::List {
        path: folder.to_owned(),
        at: None,
        page: store::PageRequest::every(),
    };
    let listing = match ctx.query(files_contract::PROGRAM, &asked) {
        Ok(files_contract::Reply::Listing { entries, .. }) => entries,
        Ok(other) => return Err(unexpected_reply(files_contract::PROGRAM, "List", &other)),
        Err(refused) if refused.code == code::NOT_FOUND => return Ok(Vec::new()),
        Err(refused) => return Err(refused),
    };
    let files = listing.items.into_iter().filter_map(|entry| {
        let file = matches!(entry.node, files_contract::Node::File { .. });
        file.then_some(entry.path)
    });
    Ok(files.collect())
}

// the files a context is read from: its context.toml, and what its sections name once that reads
pub(super) fn files(ctx: &QueryCtx, root: &str) -> Result<Vec<String>, Error> {
    let mut files = vec![manifest(root)];
    let Ok(sections) = sections(ctx, root)? else {
        return Ok(files);
    };
    for section in sections {
        files.extend(section.file.map(|file| format!("{root}/{file}")));
        if let Some(folder) = section.folder {
            files.extend(listed(ctx, &format!("{root}/{folder}"))?);
        }
    }
    Ok(files)
}
