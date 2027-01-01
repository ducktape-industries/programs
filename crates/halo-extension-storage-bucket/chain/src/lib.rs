//! The storage-bucket extension's chain side: a storage of the network in a bucket any server that
//! speaks S3 has, as `storage-kind` runs it.
use abi::open::Open;
use abi::role::halo::Capability;
pub use contract::*;
pub use storage_kind::chain::describe;
use storage_kind::chain::{Keeps, Kind, OnAComputer, WorksFor};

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
    const ABOUT: &'static str = "Room for the network's files in a bucket somebody rents (Cloudflare R2, Amazon S3, any server at a public address that speaks S3), for when the validators' disks fill up and nobody has a computer with a big disk that is always on; where somebody has, take storage-folder. Whoever runs the bucket has the contents of the files too, and somebody pays for it, so say both first. The bucket's secret key is never written in a message, which all can read: its owner types it under Add storage on the Storage screen, which seals it to the computer this program is placed on. Place then says whether it works, the blobs program lists it and says when validators let go of their own copies. Networks may share one bucket, each under its own name. Guide: ## Keep the network's files in a bucket, ## When it stops.";
    const ON_A_COMPUTER: OnAComputer = OnAComputer {
        title: "Storage in a bucket",
        says: "Keeps the contents of files in a bucket such as R2 or S3.",
        works_for: WorksFor::Unasked,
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
        let sealed = "Only the computer it runs on can open it.";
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
