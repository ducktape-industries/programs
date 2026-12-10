//! A link's preview as the program it names answers its `link_preview` query, asked by the names of
//! that program's interface (`schema`): none where it answers none or the read fails.
use serde_json::json;

use crate::host::Host;
use crate::methods::{Call, NamedQuery};

pub use program::preview::{Preview, PreviewBody};

pub async fn read(host: &Host, link: &ducklink::Link, lines: u64) -> Option<Preview> {
    let interface = crate::schema::read(host, &link.program).await.ok()?;
    let query = json!({"link_preview": {"path": link.tail, "lines": lines}});
    let body = interface.encode_query(&query).ok()?;
    let asked = Call {
        target: link.program.clone(),
        body,
    };
    let bytes = host.ask::<NamedQuery>(asked).await.ok()?;
    let reply = interface.decode_reply(&bytes).ok()?;
    let preview = reply.get("link_preview")?.clone();
    serde_json::from_value::<Option<Preview>>(preview)
        .ok()
        .flatten()
}
