//! What one commit may come to. forge stores a commit in one run, all of it or nothing, so what it
//! brings has to fit what the network lets a run use up (the validators' `Limits`), and a commit that brings
//! more is refused before any of it is read. A push goes in as many runs as it takes, so only its
//! largest object is bound so.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, capacity};
use validators_role::Limits;

// What a run spends, as forge's wasm was measured, on a byte of a file it commits, on the file itself and
// on a folder written anew: each is handed over or read, hashed as git names it, asked after and put.
const BYTE_COMMITTED: u64 = 100;
const FILE_COMMITTED: u64 = 1_450_000;
const FOLDER_COMMITTED: u64 = 350_000;
// How many times over a run holds the largest file as it takes it in.
const TIMES_HELD: u64 = 5;

/// A file whose bytes a commit takes in.
pub(crate) struct File<'a> {
    pub(crate) path: &'a str,
    pub(crate) bytes: u64,
}

/// What a commit brings, by its files and by the paths it changes besides.
pub(crate) struct Brings<'a> {
    pub(crate) files: Vec<File<'a>>,
    pub(crate) besides: Vec<&'a str>,
}

impl Brings<'_> {
    fn bytes(&self) -> u64 {
        let bytes = self.files.iter().map(|file| file.bytes);
        bytes.fold(0, u64::saturating_add)
    }

    // Each folder above a changed path is written anew, the root with them.
    fn folders(&self) -> u64 {
        let files = self.files.iter().map(|file| file.path);
        let paths = files.chain(self.besides.iter().copied());
        let above = paths.flat_map(|path| {
            let path = path.trim_matches('/');
            path.match_indices('/').map(|(at, _)| &path[..at])
        });
        1 + above.collect::<BTreeSet<&str>>().len() as u64
    }
}

struct Room {
    fuel: u64,
    bytes: u64,
}

impl Room {
    // Three quarters of the fuel, as `BUDGET` is of the default limits': the rest is for what the folders
    // hold already, the ref and what other programs do as it moves.
    fn within(limits: &Limits) -> Room {
        let fuel = limits.fuel / 4 * 3;
        let of_one_file = fuel.saturating_sub(FILE_COMMITTED + FOLDER_COMMITTED) / BYTE_COMMITTED;
        Room {
            fuel,
            bytes: of_one_file.min(limits.memory_bytes / TIMES_HELD),
        }
    }

    fn files(&self) -> u64 {
        self.fuel.saturating_sub(FOLDER_COMMITTED) / FILE_COMMITTED
    }

    fn holds(&self, brings: &Brings) -> bool {
        let bytes = brings.bytes();
        let fuel = BYTE_COMMITTED
            .saturating_mul(bytes)
            .saturating_add(FILE_COMMITTED.saturating_mul(brings.files.len() as u64))
            .saturating_add(FOLDER_COMMITTED.saturating_mul(brings.folders()));
        bytes <= self.bytes && fuel <= self.fuel
    }
}

pub(crate) fn admit(ctx: &ExecCtx, brings: &Brings) -> Result<(), Error> {
    let Some(limits) = validators_role::limits(ctx)? else {
        return Ok(());
    };
    let room = Room::within(&limits);
    if room.holds(brings) {
        return Ok(());
    }
    let most = room.bytes;
    let why = format!(
        "One run stores a whole commit, and this network lets a run spend {} fuel and hold {} bytes, which its validators set",
        limits.fuel, limits.memory_bytes
    );
    let too_large = brings.files.iter().find(|file| file.bytes > most);
    Err(capacity(match too_large {
        Some(File { path, bytes }) => format!(
            "{path} is {bytes} bytes, and a commit takes in at most {most} bytes on this network, so nothing was written. {why}. Keep a file this large in files and write its path there into the repository, or split it"
        ),
        None => format!(
            "this commit brings {} files of {} bytes together and writes {} folders anew, and one commit takes in at most {most} bytes, or {} small files in one folder, on this network, so nothing was written. {why}. Commit them in several commits, a part of the files in each",
            brings.files.len(),
            brings.bytes(),
            brings.folders(),
            room.files()
        ),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: u64 = 100;

    fn room() -> Room {
        Room::within(&Limits::default())
    }

    fn of(sizes: impl IntoIterator<Item = u64>) -> Brings<'static> {
        let file = |bytes| File { path: "a", bytes };
        Brings {
            files: sizes.into_iter().map(file).collect(),
            besides: Vec::new(),
        }
    }

    #[test]
    fn a_network_founded_with_the_default_limits_takes_a_file_of_ten_megabytes() {
        assert!(room().holds(&of([10_000_000])));
        assert!(room().holds(&of([room().bytes])));
        assert!(!room().holds(&of([room().bytes + 1])));
    }

    #[test]
    fn many_files_come_to_more_than_their_bytes() {
        let files = room().files() as usize;
        assert!(room().holds(&of(vec![0; files])));
        assert!(!room().holds(&of(vec![SMALL; 2 * files])));
    }

    #[test]
    fn a_folder_counts_once_however_many_of_its_files_come() {
        let paths = ["src/a.rs", "src/b.rs", "/src/deep/c.rs", "README.md"];
        let brings = |besides| Brings {
            files: Vec::new(),
            besides,
        };
        assert_eq!(brings(paths.to_vec()).folders(), 3);
        assert_eq!(brings(Vec::new()).folders(), 1);
    }

    #[test]
    fn a_run_of_little_memory_takes_less_whatever_its_fuel() {
        let roomy = Limits {
            fuel: u64::MAX,
            ..Limits::default()
        };
        assert_eq!(Room::within(&roomy).bytes, roomy.memory_bytes / TIMES_HELD);
    }
}
