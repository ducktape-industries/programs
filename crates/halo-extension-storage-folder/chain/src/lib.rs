//! The storage-folder extension's chain side: a storage of the network in a folder on a node's own
//! disk or on another set outside its halo's folder, as `storage-kind` runs it.
use abi::open::Open;
use abi::role::halo::Capability;
pub use contract::*;
pub use storage_kind::chain::describe;
use storage_kind::chain::{Keeps, Kind, OnAComputer};

pub struct Folder;

pub type StorageFolder = Keeps<Folder>;

impl Kind for Folder {
    const PROGRAM: &'static str = PROGRAM;
    const ABOUT: &'static str = "Keeps the contents of the network's files in a folder on a computer you choose, so a validator needs only a small disk. Use it to store them at home, on an external disk or on a mounted NAS: place this program on that computer's node (halo's NodesOf lists a person's own, so nobody is asked for a key), name the folder with Set, by a plain name such as archive and never a path, and once Place says it works have the validators list it on the blobs program. Nothing of it is secret or typed on a screen: an agent sends PlaceOn, Set and List itself, and where one is the owner's or the vote's to sign, the refusal says whom to ask. blobs says what moves there and when members let go of theirs. It is one kind of storage; storage-bucket is another, and anyone can publish more.";
    const ON_A_COMPUTER: OnAComputer = OnAComputer {
        title: "Storage in a folder",
        says: "Keeps the contents of files in a folder on that computer.",
        has_switch: false,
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
            note: "A disk at home, an external disk, a mounted NAS.".into(),
            lane: LANE.into(),
            on_the_node: true,
            fields: vec![Open::of(&folder)],
        }
    }
}

#[cfg(test)]
mod tests;
