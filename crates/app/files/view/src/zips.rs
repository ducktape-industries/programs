//! A file inside a zip. Files knows the zip and nothing in it, so the host opens it, by the link of the
//! path that goes on past the zip's own (`link.read`), and nobody writes there.
use files_contract::{BlobId, NodeRow};
use view::methods::{LinkAsk, LinkRead};
use view::prelude::*;

/// The zip that `path` leads into and what it holds now, which another commit of the zip changes. A
/// folder of such a name is only a folder.
pub(crate) async fn over(host: &Host, path: &str) -> Result<Option<(String, BlobId)>, Error> {
    let above = path.match_indices('/').map(|(at, _)| &path[..at]);
    let named: Vec<String> = above
        .filter(|above| above.to_ascii_lowercase().ends_with(".zip"))
        .map(str::to_owned)
        .collect();
    if named.is_empty() {
        return Ok(None);
    }
    let paths = named.clone();
    let stand = host.query(files_contract::ask::Entries { paths }).await?;
    let zip = named.into_iter().zip(stand).find_map(|(path, entry)| {
        let NodeRow::File { file, .. } = entry?.node else {
            return None;
        };
        Some((path, file))
    });
    Ok(zip)
}

/// `len` bytes from `offset` of what `link` names inside a zip and how many it has in all, or none
/// where the zip has nothing of that name.
pub(crate) async fn read(
    host: &Host,
    link: &str,
    offset: u64,
    len: u64,
) -> Result<Option<(Vec<u8>, u64)>, Error> {
    let mut read = Vec::new();
    let mut offset = offset;
    loop {
        let link = link.to_owned();
        let limit = len - read.len() as u64;
        let asked = LinkAsk {
            link,
            offset,
            limit,
        };
        let part = host.ask::<LinkRead>(asked).await?;
        match part.status {
            200 => read.extend(part.body),
            404 => return Ok(None),
            _ => {
                let why = String::from_utf8_lossy(&part.body);
                return Err(Error::new("unavailable", why));
            }
        }
        let goes_on = part.next.filter(|_| (read.len() as u64) < len);
        let Some(next) = goes_on else {
            let size = part.total.unwrap_or(read.len() as u64);
            return Ok(Some((read, size)));
        };
        offset = next;
    }
}
