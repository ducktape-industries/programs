//! What a file written in the network's context, or as one, comes to: the parts of a context.toml
//! that no agent is told, and a file in the context's folder that no part of it names.
use ::program::{Error, QueryCtx};

use super::{MANIFEST, read};
use crate::written::opens_no_file;

pub(crate) fn written(ctx: &QueryCtx, path: &str, text: &str) -> Result<Option<String>, Error> {
    let root = super::root(ctx)?;
    let Some((folder, name)) = path.rsplit_once('/') else {
        return Ok(None);
    };
    if name == MANIFEST {
        return Ok(Some(manifest(ctx, root.as_deref(), folder, text)));
    }
    match root {
        Some(root) => beside_it(ctx, &root, path),
        None => Ok(None),
    }
}

fn manifest(ctx: &QueryCtx, root: Option<&str>, folder: &str, text: &str) -> String {
    let mut said = match read::parse(text) {
        Err(why) => vec![format!(
            "No agent is told any of this, since it does not read: {why}"
        )],
        Ok(sections) if sections.is_empty() => vec![
            "No agent is told any of this: it lists no [[section]] with a name and the file its words are in"
                .to_owned(),
        ],
        Ok(sections) => {
            let untold = read::untold(text).err();
            let untold = untold.map(|why| format!("Every agent is told it, the light ones too: {why}"));
            let lacking = sections.iter().filter_map(|section| lacks(ctx, folder, section));
            lacking.chain(untold).collect()
        }
    };
    said.push(match root {
        Some(root) if root == folder => {
            "This is the network's context, read again before each agent's next turn".to_owned()
        }
        Some(root) => format!(
            "No agent is told what {folder} holds, since the network's context is {root}: write it there"
        ),
        None => format!(
            "No agent is told what {folder} holds until harness's SetContext names that folder: harness's guide shows who sends it, under ## Rules every agent is told"
        ),
    });
    said.join(". ")
}

fn lacks(ctx: &QueryCtx, folder: &str, section: &read::Section) -> Option<String> {
    let name = &section.name;
    let file = section.file.as_ref().map(|file| read::within(folder, file));
    let entries = (section.folder.as_ref()).map(|entries| read::within(folder, entries));
    if file.is_none() && entries.is_none() {
        return Some(format!(
            "No agent is told anything of the section {name}: it names neither a file nor a folder, and only what stands in one is told"
        ));
    }
    let file = file.and_then(|path| {
        let why = opens_no_file(ctx, &path)?;
        Some(format!("the section {name} names {path}, and {why}"))
    });
    let entries = entries.and_then(|path| {
        let why = match read::tree(ctx, &path) {
            Ok(Some(_)) => return None,
            Ok(None) => "no folder is there".to_owned(),
            Err(refused) => crate::calls::refusal(&refused),
        };
        Some(format!("the section {name} names {path}, and {why}"))
    });
    let lacking: Vec<String> = file.into_iter().chain(entries).collect();
    (!lacking.is_empty()).then(|| {
        format!(
            "Until it is written, no agent is told the words meant here: {}",
            lacking.join("; ")
        )
    })
}

fn beside_it(ctx: &QueryCtx, root: &str, path: &str) -> Result<Option<String>, Error> {
    let Some(named) = (path.strip_prefix(root)).and_then(|named| named.strip_prefix('/')) else {
        return Ok(None);
    };
    if crate::prompts::READ_BESIDE_A_CONTEXT.contains(&named) {
        return Ok(None);
    }
    let manifest = read::manifest(root);
    Ok(match read::sections_now(ctx, root)? {
        None => Some(format!(
            "Whether an agent is told this file is not known here, since {manifest} did not read as this was written: see that a [[section]] of it names this file"
        )),
        Some(Err(why)) => Some(format!(
            "No agent is told this file, since {manifest} does not read: {why}"
        )),
        Some(Ok(sections)) if sections.iter().any(|section| section.tells(root, path)) => None,
        Some(Ok(_)) => Some(format!(
            "No agent is told this file: it stands in the folder of the network's context, and no [[section]] of {manifest} names it. One with file = \"{named}\" would"
        )),
    })
}
