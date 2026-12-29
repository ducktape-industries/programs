//! What a sealed post's MLS message holds once it is opened: what its author said, and the post's own
//! id, so what one message holds is never read as another's.
use std::collections::BTreeMap;

use borsh::io::{Read, Result, Write};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use sha2::{Digest as _, Sha256};

use crate::Block;
use crate::message::Attachment;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct SealedPost {
    pub message_id: String,
    pub said: Unsealed,
}

impl SealedPost {
    /// The name its form goes by where a notice carries the message that holds it.
    pub const FORM: &str = "conversations/sealed-post/1";

    pub fn opened(
        plain: &[u8],
        sender: &[u8],
        author: &[u8],
        message_id: &str,
    ) -> Option<Unsealed> {
        let post: SealedPost = borsh::from_slice(plain).ok()?;
        let theirs = post.message_id == message_id && sender == author;
        theirs.then_some(post.said)
    }
}

/// The words of a sealed post, and what opens each file they attach. The files are written only where
/// there are some, so a post without one is the same bytes to a reader from before there were any.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unsealed {
    pub blocks: Vec<Block>,
    pub files: Vec<SealedFile>,
}

impl From<Vec<Block>> for Unsealed {
    fn from(blocks: Vec<Block>) -> Unsealed {
        Unsealed {
            blocks,
            files: Vec::new(),
        }
    }
}

impl BorshSerialize for Unsealed {
    fn serialize<W: Write>(&self, writer: &mut W) -> Result<()> {
        self.blocks.serialize(writer)?;
        match self.files.is_empty() {
            true => Ok(()),
            false => self.files.serialize(writer),
        }
    }
}

impl BorshDeserialize for Unsealed {
    fn deserialize_reader<R: Read>(reader: &mut R) -> Result<Unsealed> {
        let blocks = Vec::deserialize_reader(reader)?;
        let mut rest = Vec::new();
        reader.read_to_end(&mut rest)?;
        let files = match rest.is_empty() {
            true => Vec::new(),
            false => borsh::from_slice(&rest)?,
        };
        Ok(Unsealed { blocks, files })
    }
}

/// What opens a file a sealed post attaches: its own key, and the chunks it stands in on the network,
/// each a segment of `seal::segments` under that key. Its name, type and size are the block's that
/// attaches it ([`SealedFile::attached`]).
#[derive(
    Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize, serde::Serialize, serde::Deserialize,
)]
pub struct SealedFile {
    pub key: [u8; 32],
    pub chunks: Vec<[u8; 32]>,
    /// What files' meta would say of it beside its name and type, such as a voice message's length.
    pub meta: BTreeMap<String, String>,
}

impl std::fmt::Debug for SealedFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SealedFile({} chunks)", self.chunks.len())
    }
}

/// A file a sealed post is to attach: what opens it, which its message alone says, and the name its
/// writer's account keeps its chunks under till then, where it does (`Op::KeepFile`). The name is the
/// file's own: the draft it is on may be joined with another device's and go under another id.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct KeptFile {
    pub file: SealedFile,
    pub kept_as: Option<String>,
}

impl From<SealedFile> for KeptFile {
    fn from(file: SealedFile) -> KeptFile {
        KeptFile {
            file,
            kept_as: None,
        }
    }
}

/// What the network is told of a file a sealed post attaches.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Clone, Debug, PartialEq, Eq)]
pub struct PostedFile {
    pub chunks: Vec<[u8; 32]>,
    pub kept_as: Option<String>,
}

impl From<&KeptFile> for PostedFile {
    fn from(kept: &KeptFile) -> PostedFile {
        PostedFile {
            chunks: kept.file.chunks.clone(),
            kept_as: kept.kept_as.clone(),
        }
    }
}

/// The path of an attachment no path of files holds.
const SEALED: &str = "sealed";

impl SealedFile {
    /// What the post's attachment names it by: all it is, so two files are never taken for each other.
    pub fn id(&self) -> [u8; 32] {
        let whole = borsh::to_vec(self).expect("a file's description writes to memory");
        Sha256::digest(whole).into()
    }

    pub fn attached(&self, name: String, size: u64, content_type: String) -> Attachment {
        Attachment {
            path: SEALED.to_owned(),
            snapshot: self.id(),
            name,
            size,
            content_type,
        }
    }

    /// The [`SealedFile::id`] an attachment of a sealed post names its file by; none for one in files.
    pub fn named_by(attached: &Attachment) -> Option<[u8; 32]> {
        (attached.path == SEALED).then_some(attached.snapshot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(BorshSerialize, BorshDeserialize)]
    struct BeforeFiles {
        message_id: String,
        blocks: Vec<Block>,
    }

    fn post(files: Vec<SealedFile>) -> SealedPost {
        SealedPost {
            message_id: "m1".into(),
            said: Unsealed {
                blocks: vec![Block::paragraph("look")],
                files,
            },
        }
    }

    fn file(key: u8) -> SealedFile {
        SealedFile {
            key: [key; 32],
            chunks: vec![[1; 32], [2; 32]],
            meta: BTreeMap::from([("duration-ms".into(), "900".into())]),
        }
    }

    #[test]
    fn a_post_without_files_reads_to_a_client_from_before_them_and_theirs_reads_here() {
        let now = borsh::to_vec(&post(Vec::new())).unwrap();
        let before = BeforeFiles::try_from_slice(&now).unwrap();
        assert_eq!(before.message_id, "m1");
        assert_eq!(before.blocks, post(Vec::new()).said.blocks);
        assert_eq!(borsh::to_vec(&before).unwrap(), now);
    }

    #[test]
    fn a_post_says_what_opens_its_files_and_anything_after_them_opens_nothing() {
        let sent = post(vec![file(7), file(8)]);
        let mut plain = borsh::to_vec(&sent).unwrap();
        let opened = |plain: &[u8]| SealedPost::opened(plain, b"ada", b"ada", "m1");
        assert_eq!(opened(&plain), Some(sent.said));
        plain.push(0);
        assert_eq!(opened(&plain), None);
    }

    #[test]
    fn an_attachment_names_one_sealed_file_and_never_holds_its_key() {
        let attached = file(7).attached("map.png".into(), 3, "image/png".into());
        assert_eq!(SealedFile::named_by(&attached), Some(file(7).id()));
        assert_ne!(file(7).id(), file(8).id());
        let shown = borsh::to_vec(&attached).unwrap();
        assert!(!shown.windows(32).any(|bytes| bytes == [7; 32]));
        let filed = Attachment {
            path: "/shared/map.png".into(),
            ..attached
        };
        assert_eq!(SealedFile::named_by(&filed), None);
    }
}
