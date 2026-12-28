//! The storage-bucket extension's chain side: a storage of the network in a bucket any server that
//! speaks S3 has, as `storage-kind` runs it.
use abi::open::Open;
use abi::role::halo::Capability;
pub use contract::*;
pub use storage_kind::chain::describe;
use storage_kind::chain::{Keeps, Kind, OnAComputer};

pub struct Bucket;

pub type StorageBucket = Keeps<Bucket>;

fn field(name: &str, title: &str, hint: &str, secret: bool) -> Open<Field> {
    Open::of(&Field {
        name: name.into(),
        title: title.into(),
        hint: hint.into(),
        secret,
    })
}

impl Kind for Bucket {
    const PROGRAM: &'static str = PROGRAM;
    const ABOUT: &'static str = "Keeps the contents of the network's files in a bucket (Cloudflare R2, Amazon S3 or any server at a public address that speaks S3), so a validator needs only a small disk. Place this program on a node, name the bucket and its key with Set, the secret key typed on the app's Nodes screen, which seals it to that node (never in a message, which all can read), and once Place says it works have the validators list it on the blobs program, which says what moves there and when members let go of theirs. What it keeps lies with whoever runs the bucket, under the network's own name, so networks may share one. It is one kind of storage; storage-folder is another, and anyone can publish more.";
    const ON_A_COMPUTER: OnAComputer = OnAComputer {
        title: "Storage in a bucket",
        says: "Keeps the contents of files in a bucket such as R2 or S3.",
        has_switch: false,
    };
    const GRANTS: &'static [Capability] = &[
        Capability::Http,
        Capability::Secrets,
        Capability::Submit,
        Capability::Lane,
    ];

    fn form() -> Form {
        let address =
            "The S3 address of the server, like https://<account>.r2.cloudflarestorage.com";
        let sealed = "Only the node it runs on can open it.";
        Form {
            title: "Bucket (R2, S3)".into(),
            note: "Any S3 server at a public address. Whoever runs it has the files' contents too."
                .into(),
            lane: LANE.into(),
            on_the_node: false,
            fields: vec![
                field(ADDRESS, "Address", address, false),
                field(BUCKET, "Bucket", "", false),
                field(KEY_ID, "Key ID", "", false),
                field(SECRET_KEY, "Secret key", sealed, true),
            ],
        }
    }
}
