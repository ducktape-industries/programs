//! What a link's program says of it, asked by the names of that program's interface (`schema`):
//! its preview, read as `program::preview` says any reader does.
use futures::future::join_all;
use serde_json::json;

use crate::host::Host;
use crate::labels::{Named, of_link};
use crate::methods::{Call, NamedQuery};

pub use program::preview::{Preview, PreviewBody};

const PREVIEW: &str = "link_preview";

/// What `link` shows, its words with every link in them named (`with_links_named`).
pub async fn read(host: &Host, link: &ducklink::Link, lines: u64) -> Option<Preview> {
    let interface = crate::schema::read_for(host, &link.program, PREVIEW).await;
    let interface = interface.ok()?;
    let query = json!({PREVIEW: {"path": link.tail, "lines": lines}});
    let asked = Call {
        target: link.program.clone(),
        body: interface.encode_query(&query).ok()?,
    };
    let bytes = host.ask::<NamedQuery>(asked).await.ok()?;
    interface.decode_reply(&bytes).ok()?.get(PREVIEW)?;
    let mut preview = Preview::answered(bytes.get(1..)?)?;
    if let PreviewBody::Words(words) = &mut preview.body {
        *words = with_links_named(host, &link.chain, words).await;
    }
    Some(preview)
}

pub async fn words(host: &Host, link: &ducklink::Link, lines: u64) -> Option<String> {
    match read(host, link, lines).await?.body {
        PreviewBody::Words(words) => Some(run_on(&words)),
        _ => None,
    }
}

/// `said` with each link of the network `here` that stands bare in it called what its program calls it.
/// The program that keeps the words answers them as they were written, since a label is for its reader
/// alone. A link that no program names to them stays as it is.
pub async fn with_links_named(host: &Host, here: &ducklink::ChainId, said: &str) -> String {
    let bare: Vec<_> = (said.match_indices(typed_link::DUCK))
        .filter_map(|(at, _)| {
            let (typed, address) = typed_link::bare(&said[at..])?;
            let link = ducklink::Link::parse(&address).ok()?;
            (link.chain == *here).then_some((at, typed, link))
        })
        .collect();
    let names = bare.iter().map(|(_, _, link)| of_link::<Named>(host, link));
    let names = join_all(names).await;
    let (mut named, mut told) = (String::new(), 0);
    for ((at, typed, _), name) in bare.iter().zip(names) {
        if let Some(name) = name {
            named += &said[told..*at];
            named += &name;
            told = at + typed.len();
        }
    }
    named + &said[told..]
}

fn run_on(message: &str) -> String {
    let lines = message.lines().map(str::trim);
    let said = lines.filter(|line| !line.is_empty() && !line.starts_with('|'));
    let mut run = String::new();
    for line in said.map(without_its_mark) {
        let ends = run.ends_with(['.', '?', '!', ':', ';', ',', '…']);
        run += match (run.is_empty(), ends) {
            (true, _) => "",
            (false, true) => " ",
            (false, false) => " · ",
        };
        run += line;
    }
    run
}

fn without_its_mark(line: &str) -> &str {
    let counted = line.trim_start_matches(|letter: char| letter.is_ascii_digit());
    let is_counted = counted.len() < line.len();
    let after_its_count = counted.strip_prefix(". ").filter(|_| is_counted);
    line.strip_prefix("• ").or(after_its_count).unwrap_or(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_messages_lines_run_on_with_no_marks_and_no_table() {
        let list = "Deploy details\n• Changes: 1164\n• Since: noon.\n\n1. Rolled back";
        assert_eq!(
            run_on(list),
            "Deploy details · Changes: 1164 · Since: noon. Rolled back"
        );
        let table = "Usage at noon:\n| Account | Used |\n|---|---|\n| one | 99% |\nIt runs dry.";
        assert_eq!(run_on(table), "Usage at noon: It runs dry.");
        assert_eq!(run_on("2026 ends"), "2026 ends");
        assert!(run_on("\n  \n").is_empty());
    }
}
