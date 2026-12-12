//! What a link's program says of it, asked by the names of that program's interface (`schema`):
//! its preview, read as the SDK's own types from the reply's borsh.
use borsh::BorshDeserialize;
use serde_json::{Value, json};

use crate::host::Host;
use crate::methods::{Call, NamedQuery};

pub use program::preview::{Preview, PreviewBody};

pub async fn read(host: &Host, link: &ducklink::Link, lines: u64) -> Option<Preview> {
    let query = json!({"link_preview": {"path": link.tail, "lines": lines}});
    asked::<Option<Preview>>(host, link, "link_preview", query)
        .await
        .flatten()
}

async fn asked<T: BorshDeserialize>(
    host: &Host,
    link: &ducklink::Link,
    variant: &str,
    query: Value,
) -> Option<T> {
    let interface = crate::schema::read(host, &link.program).await.ok()?;
    let body = interface.encode_query(&query).ok()?;
    let asked = Call {
        target: link.program.clone(),
        body,
    };
    let bytes = host.ask::<NamedQuery>(asked).await.ok()?;
    interface.decode_reply(&bytes).ok()?.get(variant)?;
    T::try_from_slice(bytes.get(1..)?).ok()
}
