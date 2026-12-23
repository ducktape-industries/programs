//! What a link's program says of it, asked by the names of that program's interface (`schema`):
//! its preview, read as `program::preview` says any reader does.
use serde_json::json;

use crate::host::Host;
use crate::methods::{Call, NamedQuery};

pub use program::preview::{Preview, PreviewBody};

pub async fn read(host: &Host, link: &ducklink::Link, lines: u64) -> Option<Preview> {
    let interface = crate::schema::read(host, &link.program).await.ok()?;
    let query = json!({"link_preview": {"path": link.tail, "lines": lines}});
    let asked = Call {
        target: link.program.clone(),
        body: interface.encode_query(&query).ok()?,
    };
    let bytes = host.ask::<NamedQuery>(asked).await.ok()?;
    interface.decode_reply(&bytes).ok()?.get("link_preview")?;
    Preview::answered(bytes.get(1..)?)
}
