//! Reading a network context's folder: its tree, its context.toml's sections and their texts.
use ::program::{BlobId, Error, QueryCtx, code, unexpected_reply};
use identity_contract::{AccountNumber, Kind, Profile, Standing};

use super::{ContextPiece as Piece, ContextTold as Told, MANIFEST};

pub(super) struct Section {
    name: String,
    file: Option<String>,
    folder: Option<String>,
    pub(super) person_only: bool,
}

impl Section {
    pub(super) fn holds(&self, root: &str, path: &str) -> bool {
        let file = self
            .file
            .as_ref()
            .is_some_and(|file| path == format!("{root}/{file}"));
        let folder = self
            .folder
            .as_ref()
            .is_some_and(|folder| crate::prompts::beneath(&format!("{root}/{folder}"), path));
        file || folder
    }
}

pub(super) fn tree(ctx: &QueryCtx, root: &str) -> Result<Option<BlobId>, Error> {
    let asked = files::Query::Stat {
        path: root.to_owned(),
        at: None,
    };
    let entry = match ctx.query(files::PROGRAM, &asked)? {
        files::Reply::Stat { entry, .. } => entry,
        other => return Err(unexpected_reply(files::PROGRAM, "Stat", &other)),
    };
    Ok(entry.and_then(|entry| match entry.node {
        files::Node::Dir { tree, .. } => Some(tree),
        files::Node::File { .. } | files::Node::Symlink { .. } => None,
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
            told.pieces
                .push(problem(&format!("{root}/{MANIFEST}"), &why));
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

pub(super) fn sections(ctx: &QueryCtx, root: &str) -> Result<Result<Vec<Section>, String>, Error> {
    let manifest = format!("{root}/{MANIFEST}");
    Ok(match text(ctx, &manifest)? {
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
    listed.iter().map(section).collect()
}

fn section(listed: &toml::Value) -> Result<Section, String> {
    let field = |name: &str| {
        listed
            .get(name)
            .and_then(toml::Value::as_str)
            .map(str::to_owned)
    };
    let person_only = match listed.get("person_only") {
        None => false,
        Some(value) => value
            .as_bool()
            .ok_or("person_only is neither true nor false")?,
    };
    Ok(Section {
        name: field("name").unwrap_or_else(|| "context".to_owned()),
        file: field("file"),
        folder: field("folder"),
        person_only,
    })
}

pub(super) fn active_agents_only(ctx: &QueryCtx, mut told: Told) -> Result<Told, Error> {
    let mut kept = Vec::with_capacity(told.pieces.len());
    for piece in told.pieces {
        if !an_agent_not_active(ctx, &piece.key)? {
            kept.push(piece);
        }
    }
    told.pieces = kept;
    Ok(told)
}

fn an_agent_not_active(ctx: &QueryCtx, key: &str) -> Result<bool, Error> {
    let Ok(number) = key.parse::<AccountNumber>() else {
        return Ok(false);
    };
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
    if let Some(reason) = crate::prompts::left_out(ctx, path)? {
        return Ok(Some(format!("({path} left out: {reason})")));
    }
    match crate::agents::read(ctx, path, None) {
        Ok((_, bytes)) => Ok(Some(String::from_utf8_lossy(&bytes).trim().to_owned())),
        Err(error) if error.code == code::NOT_FOUND => Ok(None),
        Err(error) => Ok(Some(format!(
            "({path} does not read: {})",
            crate::calls::refusal(&error)
        ))),
    }
}

fn entries(ctx: &QueryCtx, folder: &str) -> Result<Vec<(String, String)>, Error> {
    let asked = files::Query::List {
        path: folder.to_owned(),
        at: None,
        page: store::PageRequest::every(),
    };
    let listing = match ctx.query(files::PROGRAM, &asked) {
        Ok(files::Reply::Listing { entries, .. }) => entries,
        Ok(other) => return Err(unexpected_reply(files::PROGRAM, "List", &other)),
        Err(refused) if refused.code == code::NOT_FOUND => return Ok(Vec::new()),
        Err(refused) => return Err(refused),
    };
    let mut entries = Vec::new();
    for entry in listing.items {
        let files::Node::File { .. } = entry.node else {
            continue;
        };
        let name = entry.path.rsplit('/').next().unwrap_or_default();
        let key = name.strip_suffix(".md").unwrap_or(name).to_owned();
        let said = text(ctx, &entry.path)?.unwrap_or_default();
        let who = match key.parse::<AccountNumber>() {
            Ok(number) => agent_name(ctx, number)?,
            Err(_) => key.clone(),
        };
        entries.push((key, format!("{who}: {said}")));
    }
    Ok(entries)
}

fn agent_name(ctx: &QueryCtx, number: AccountNumber) -> Result<String, Error> {
    let profile = crate::agents::profile(ctx, number)?;
    Ok(match profile {
        Some(profile) => format!("{} (account {number})", profile.name),
        None => format!("account {number}"),
    })
}
