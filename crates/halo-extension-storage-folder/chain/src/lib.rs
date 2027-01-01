//! The storage-folder extension's chain side: a storage of the network in a folder on a node's own
//! disk or on another set outside its halo's folder, as `storage-kind` runs it.
use abi::open::Open;
use abi::role::halo::Capability;
pub use contract::*;
pub use storage_kind::chain::describe;
use storage_kind::chain::{Keeps, Kind, OnAComputer, WorksFor};

pub struct Folder;

pub type StorageFolder = Keeps<Folder>;

impl Kind for Folder {
    const PROGRAM: &'static str = PROGRAM;
    const ABOUT: &'static str = "Room for the network's files on a computer somebody has: a NAS, a desktop's big disk, an external one. A NAS becomes a computer of the network by a text pasted into its container app (halo's guide, ## Bring a computer in). Reach for it when the validators' disks fill up or a big archive is coming, since every validator keeps every file whole until a storage does. Nothing of it is secret or typed on a screen: an agent sends Place, Set and List itself, and where one is the owner's or the vote's to sign, the refusal says whom to ask. halo's Computers answers a person's computers with their keys, so nobody is asked for one. Set names the folder by a plain name such as archive, never a path; Place says whether it works; then the blobs program lists it, and says when validators let go of their own copies. With one storage, losing that disk loses the files. For a bucket somebody rents, take storage-bucket. Guide: ## Keep the network's files in a folder, ## When it stops.";
    const ON_A_COMPUTER: OnAComputer = OnAComputer {
        title: "Storage in a folder",
        says: "Keeps the contents of files in a folder on that computer.",
        works_for: WorksFor::Unasked,
    };
    const GRANTS: &'static [Capability] = &[
        Capability::Workdir,
        Capability::Secrets,
        Capability::Submit,
        Capability::Lane,
    ];

    fn form() -> Form {
        let folder = Field {
            name: FOLDER.into(),
            title: "Folder".into(),
            hint: format!(
                "A name, such as files: a folder of that name is kept in the computer's halo folder. For another disk, first put a link of that name to it in outside/{PROGRAM} there."
            ),
            secret: false,
        };
        Form {
            title: "Folder on a computer".into(),
            note: "A NAS, a desktop's disk or an external one. Add a NAS in Computers first, as a computer.".into(),
            lane: LANE.into(),
            on_the_node: true,
            fields: vec![Open::of(&folder)],
        }
    }
}

#[cfg(test)]
mod tests;
