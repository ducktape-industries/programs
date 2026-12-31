//! An agent's settings file as harness reads it, kept at the file its copy is of. The prompt is long and wanted only
//! as what a call opens with is made anew, so it is left out of the row and read from the copy. What did not parse is
//! read from the copy again, so a key that only newer code knows is read as soon as that code runs.
use ::program::{BlobId, Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use files_trait::{Found, Snapshot, file_at};
use store::Map;

use crate::config::{Config, Malformed, PromptConfig};
use crate::copies;

pub(crate) const READ: Map<String, SettingsRead> = Map::new("settings-of/");

/// What the settings file `file` says with its system prompt left out, or why it does not parse.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SettingsRead {
    pub file: BlobId,
    pub said: Result<PromptConfig, Malformed>,
}

fn front(bytes: &[u8]) -> Result<PromptConfig, Malformed> {
    let said = PromptConfig::parse(bytes)?;
    let config = Config {
        system: String::new(),
        ..said.config
    };
    Ok(PromptConfig { config, ..said })
}

pub(crate) fn keep(ctx: &ExecCtx, path: &str) -> Result<(), Error> {
    let path = path.to_owned();
    let Some(Found { file, .. }) = file_at(ctx, &path, None)? else {
        return Ok(());
    };
    let is_kept = READ.get(ctx, &path)?.is_some_and(|read| read.file == file);
    let to_keep = !is_kept && copies::has(ctx, &path, file)?;
    if to_keep {
        let (_, bytes) = copies::read(ctx, &path, None)?;
        let said = front(&bytes);
        READ.put(ctx, &path, &SettingsRead { file, said });
    }
    Ok(())
}

// what the settings file says, its system prompt left out, and the snapshot it was read at
pub(crate) fn read(
    ctx: &QueryCtx,
    path: &str,
) -> Result<(Snapshot, Result<PromptConfig, Malformed>), Error> {
    let named = file_at(ctx, path, None)?;
    let parsed = READ
        .get(ctx, &path.to_owned())?
        .filter(|read| read.said.is_ok());
    match (named, parsed) {
        (Some(Found { snapshot, file }), Some(read)) if read.file == file => {
            Ok((snapshot, read.said))
        }
        _ => {
            let (snapshot, bytes) = copies::read(ctx, path, None)?;
            Ok((snapshot, front(&bytes)))
        }
    }
}

fn whole(ctx: &QueryCtx, path: &str) -> Option<Config> {
    let (_, bytes) = copies::read(ctx, path, None).ok()?;
    Config::parse(&bytes).ok()
}

pub(crate) fn with_system(ctx: &QueryCtx, path: &str, config: Config) -> Config {
    let system = whole(ctx, path).map_or_else(String::new, |whole| whole.system);
    Config { system, ..config }
}

pub(crate) fn paragraphs(ctx: &QueryCtx, path: &str) -> Vec<String> {
    whole(ctx, path).map_or_else(Vec::new, |whole| whole.paragraphs())
}
