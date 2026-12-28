use view_wire::methods::former::storage::*;

pub(super) fn page(detailed: bool) -> StoragePage {
    let row = |namespace: &str, programs: &[&str], keys: u64| Namespace {
        namespace: namespace.into(),
        programs: programs.iter().map(|program| program.to_string()).collect(),
        keys,
        key_bytes: keys * 8,
        value_bytes: keys * 40,
    };
    StoragePage {
        node_key: vec![2],
        observed_at_ms: 1000,
        tip_height: 9,
        disk: detailed.then_some(Disk {
            total_bytes: 900,
            free_bytes: 400,
            available_bytes: 300,
        }),
        workspace: vec![
            WorkspaceEntry {
                name: "blobs".into(),
                allocated_bytes: Some(120),
            },
            WorkspaceEntry {
                name: "state".into(),
                allocated_bytes: detailed.then_some(80),
            },
        ],
        blobs: BlobLog {
            segments: 1,
            segment_bytes: 2,
            live_bytes: 3,
            dead_bytes: 4,
            records: 5,
            framed_files: 6,
            framed_bytes: 7,
        },
        namespaces: NamespacePage {
            total: 7,
            rows: if detailed {
                vec![row("blobs", &[], 3), row("chat", &["chat", "chat-v2"], 12)]
            } else {
                vec![]
            },
            next: detailed.then(|| "chat".into()),
        },
    }
}
