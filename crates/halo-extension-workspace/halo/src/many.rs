//! The files a search reads, printed many at once by the computer's own `sh`, `cat` and `head`, each
//! after its path: every ask of the host starts a process of its own, so an ask a file takes minutes
//! for a folder of thousands.
use abi::role::halo::Contents;
use program::Ctx;

use crate::answer::Refused;
use crate::files;
use crate::hosted::Shell;

pub(crate) const MOST_BYTES_PRINTED: usize = 16 << 20;
const MOST_BYTES_OF_PATHS: usize = 128 << 10;

/// The files a call has still to read, in turn.
pub(crate) struct Unread {
    call: u64,
    paths: Vec<String>,
    read: usize,
}

impl Unread {
    pub(crate) fn of(call: u64, paths: Vec<String>) -> Unread {
        Unread {
            call,
            paths,
            read: 0,
        }
    }

    pub(crate) async fn next(
        &mut self,
        ctx: &Ctx,
        shell: &Shell,
    ) -> Result<Option<Vec<Contents>>, Refused> {
        let left = &self.paths[self.read..];
        let Some(first) = left.first() else {
            return Ok(None);
        };
        let given = &left[..given_at_once(left)];
        let script = printing(self.call);
        let paths = given.iter().map(String::as_str);
        let args: Vec<&str> = ["-c", script.as_str(), "sh"]
            .into_iter()
            .chain(paths)
            .collect();
        let printed = files::ran(ctx, shell, "sh", &args).await?;
        let mut whole = parted(self.call, given, &printed)?;
        let first_is_too_long = whole.is_empty();
        if first_is_too_long {
            whole.extend(files::read_file(ctx, shell, first.clone()).await);
        }
        self.read += whole.len().max(1);
        Ok(Some(whole))
    }
}

fn given_at_once(left: &[String]) -> usize {
    let mut bytes = 0;
    let fit = left.iter().take_while(|path| {
        bytes += path.len() + 1;
        bytes <= MOST_BYTES_OF_PATHS
    });
    fit.count().max(1)
}

fn printing(call: u64) -> String {
    format!(
        "for file do printf '\\000%s %s\\000' {call} \"$file\" || exit; cat -- \"$file\"; done | head -c {MOST_BYTES_PRINTED}"
    )
}

fn split_at_mark<'a>(printed: &'a [u8], mark: &[u8]) -> Option<(&'a [u8], &'a [u8])> {
    let at = (0..printed.len())
        .filter(|at| printed[*at] == 0)
        .find(|at| printed[*at..].starts_with(mark))?;
    Some((&printed[..at], &printed[at + mark.len()..]))
}

pub(crate) fn parted(
    call: u64,
    paths: &[String],
    printed: &[u8],
) -> Result<Vec<Contents>, Refused> {
    let is_cut = printed.len() >= MOST_BYTES_PRINTED;
    let mut before_each_mark = Vec::with_capacity(paths.len() + 1);
    let mut rest = printed;
    for path in paths {
        let mark = format!("\0{call} {path}\0");
        match split_at_mark(rest, mark.as_bytes()) {
            Some((before, after)) => {
                before_each_mark.push(before);
                rest = after;
            }
            None if is_cut => break,
            None => {
                let why = format!("the command that prints the files ended before {path}");
                return Err(Refused::new(500, why));
            }
        }
    }
    if !is_cut {
        before_each_mark.push(rest);
    }
    let printed_whole = before_each_mark.into_iter().skip(1);
    let whole = paths.iter().zip(printed_whole);
    Ok(whole
        .map(|(path, bytes)| Contents {
            path: path.clone(),
            bytes: bytes.to_vec(),
        })
        .collect())
}
