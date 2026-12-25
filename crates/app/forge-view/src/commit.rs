//! An edit committed from the view: the file's blob, the trees above it and a
//! commit built here, packed, put on the network and pushed as the reader;
//! for a new branch, the view opens a change from it into the browsed branch after.
use gitcore::wire::pktline;
use gitcore::{Commit, Hash, Kind, Mode, Object, Oid, Signature, Tree, TreeEntry};
use view::host::Error;
use view::methods::{BlobBody, ChainStatus, NewBlob, PutBlobs};
use view::prelude::*;
use view::{Ended, Host};

use crate::Forge;
use crate::api::{Ask, submitted};
use crate::editor::{Destination, EditKey, Editor, Saving, Told};
use forge_contract::{EntryKind, Op, PageRequest, Query, Reply, TreeInfo};

/// What a commit of an edit is made of, once its reads have landed.
pub(crate) struct Commission {
    pub(crate) hash: Hash,
    pub(crate) parent: Oid,
    pub(crate) path: Vec<u8>,
    pub(crate) text: Vec<u8>,
    pub(crate) directories: Vec<Vec<TreeInfo>>,
    pub(crate) author: Signature,
    pub(crate) message: String,
}

/// The objects a commission makes, the new commit last, and the new blob's id.
pub(crate) struct Built {
    pub(crate) objects: Vec<Object>,
    pub(crate) blob: Oid,
    pub(crate) commit: Oid,
}

/// How a push ended for the branch it named.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Pushed {
    Landed {
        commit: String,
        blob: String,
    },
    Behind,
    Refused(String),
    /// forge never took the op, in every view's words for it
    NotTaken(String),
}

/// What forge's report says of the one ref a push named.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Reported {
    Updated,
    Moved,
    Refused(String),
}

pub(crate) fn hash_of(kind: abi::HashKind) -> Hash {
    match kind {
        abi::HashKind::Sha1 => Hash::Sha1,
        abi::HashKind::Sha256 => Hash::Sha256,
    }
}

fn mode_of(kind: EntryKind) -> Mode {
    match kind {
        EntryKind::Directory => Mode::Directory,
        EntryKind::Executable => Mode::Executable,
        EntryKind::Symlink => Mode::Symlink,
        EntryKind::Gitlink => Mode::Gitlink,
        EntryKind::File => Mode::Regular,
    }
}

fn invalid(error: gitcore::Error) -> Error {
    Error::new("invalid", format!("{error:?}"))
}

pub(crate) fn build(commission: &Commission) -> Result<Built, Error> {
    let hash = commission.hash;
    let names: Vec<&[u8]> = commission.path.split(|byte| *byte == b'/').collect();
    if names.len() != commission.directories.len() {
        return Err(Error::new(
            "invalid",
            "a directory on the file's path was not read",
        ));
    }
    let blob = Object::new(Kind::Blob, commission.text.clone());
    let blob_id = blob.id(hash).map_err(invalid)?;
    let mut objects = vec![blob];
    let mut below = (blob_id, None);
    for (depth, entries) in commission.directories.iter().enumerate().rev() {
        let name = names[depth];
        let mut tree = Tree::default();
        for entry in entries.iter().filter(|entry| entry.name != name) {
            tree.entries.push(TreeEntry {
                mode: mode_of(entry.kind),
                name: entry.name.clone(),
                id: Oid::from_hex(hash, &entry.oid).map_err(invalid)?,
            });
        }
        let kept = entries
            .iter()
            .find(|entry| entry.name == name)
            .map(|entry| mode_of(entry.kind));
        let (id, mode): (Oid, Option<Mode>) = below;
        tree.entries.push(TreeEntry {
            mode: mode.or(kept).unwrap_or(Mode::Regular),
            name: name.to_vec(),
            id,
        });
        let object = Object::new(Kind::Tree, tree.serialize());
        below = (object.id(hash).map_err(invalid)?, Some(Mode::Directory));
        objects.push(object);
    }
    let mut message = commission.message.trim_end().to_owned();
    message.push('\n');
    let commit = Commit {
        tree: below.0,
        parents: vec![commission.parent],
        author: commission.author.clone(),
        committer: commission.author.clone(),
        extra: Vec::new(),
        message: message.into_bytes(),
    };
    let commit = Object::new(Kind::Commit, commit.serialize());
    let commit_id = commit.id(hash).map_err(invalid)?;
    objects.push(commit);
    Ok(Built {
        objects,
        blob: blob_id,
        commit: commit_id,
    })
}

pub(crate) fn request(old: &str, new: &str, name: &[u8]) -> Vec<u8> {
    let mut line = format!("{old} {new} ").into_bytes();
    line.extend_from_slice(name);
    line.extend_from_slice(b"\0report-status");
    let mut out = Vec::new();
    pktline::push_line(&mut out, &line);
    out.extend_from_slice(pktline::flush());
    out
}

pub(crate) fn reported(report: &[u8], name: &[u8]) -> Reported {
    let text = String::from_utf8_lossy(report);
    let named = format!("{} ", String::from_utf8_lossy(name));
    for line in text.split('\n') {
        let said = line.get(4..).unwrap_or_default();
        let unpack_failed = said
            .strip_prefix("unpack ")
            .filter(|status| *status != "ok");
        if let Some(status) = unpack_failed {
            return Reported::Refused(format!("unpack {status}"));
        }
        if let Some(rest) = said.strip_prefix("ng ") {
            let reason = rest.strip_prefix(named.as_str()).unwrap_or(rest);
            return match reason {
                "non-fast-forward" | "stale info" => Reported::Moved,
                _ => Reported::Refused(reason.to_owned()),
            };
        }
    }
    Reported::Updated
}

pub(crate) fn began_from(directories: &[Vec<TreeInfo>], path: &[u8], base: &str) -> bool {
    let file = path.rsplit(|byte| *byte == b'/').next().unwrap_or_default();
    directories
        .last()
        .and_then(|entries| entries.iter().find(|entry| entry.name == file))
        .is_some_and(|entry| entry.oid == base)
}

pub(crate) async fn directory(
    host: &Host,
    repo: &str,
    at: &str,
    path: Vec<u8>,
) -> Result<Vec<TreeInfo>, Error> {
    let mut entries = Vec::new();
    let mut after = None;
    loop {
        let query = Query::Tree {
            repo: repo.to_owned(),
            at: at.to_owned(),
            path: path.clone(),
            page: PageRequest { after, limit: None },
        };
        let Reply::Tree { page, .. } = host.ask::<Ask>(query).await? else {
            return Err(Error::new(
                "invalid",
                "forge answered a tree read with something else",
            ));
        };
        entries.extend(page.items);
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(entries),
        }
    }
}

/// What the commit button hands the flow: everything read off the screen.
pub(crate) struct Order {
    pub(crate) repo: String,
    pub(crate) hash: Hash,
    pub(crate) head: String,
    pub(crate) base: String,
    pub(crate) target: Vec<u8>,
    pub(crate) new_branch: bool,
    pub(crate) path: Vec<u8>,
    pub(crate) text: Vec<u8>,
    pub(crate) name: String,
    pub(crate) email: String,
    pub(crate) message: String,
}

async fn commit(host: Host, order: Order) -> Result<Pushed, Error> {
    let status = host.ask::<ChainStatus>(()).await?;
    let seconds = match status.time > 100_000_000_000 {
        true => status.time / 1000,
        false => status.time,
    };
    let mut directories = Vec::new();
    let mut dir: Vec<u8> = Vec::new();
    for name in order.path.split(|byte| *byte == b'/') {
        directories.push(directory(&host, &order.repo, &order.head, dir.clone()).await?);
        if !dir.is_empty() {
            dir.push(b'/');
        }
        dir.extend_from_slice(name);
    }
    let unchanged = began_from(&directories, &order.path, &order.base);
    match (unchanged, order.new_branch) {
        (true, _) => {}
        (false, false) => return Ok(Pushed::Behind),
        (false, true) => {
            return Ok(Pushed::Refused(
                "the file is no longer the one this edit began from".to_owned(),
            ));
        }
    }
    let built = build(&Commission {
        hash: order.hash,
        parent: Oid::from_hex(order.hash, &order.head).map_err(invalid)?,
        path: order.path.clone(),
        text: order.text,
        directories,
        author: Signature {
            name: order.name.into_bytes(),
            email: order.email.into_bytes(),
            time: seconds as i64,
            offset_minutes: 0,
        },
        message: order.message,
    })?;
    let pack = gitcore::pack::write(built.objects, order.hash).map_err(invalid)?;
    let held = host
        .put(PutBlobs {
            blobs: vec![NewBlob {
                kind: forge_contract::PACK_KIND.to_owned(),
                body: BlobBody::Bytes(pack),
            }],
        })
        .await?;
    let Some(digest) = held.first().copied() else {
        return Err(Error::new("invalid", "the network held no pack"));
    };
    let old = match order.new_branch {
        true => "0".repeat(order.head.len()),
        false => order.head.clone(),
    };
    let commit = built.commit.to_hex();
    let push = Op::Push {
        repo: order.repo,
        request: request(&old, &commit, &order.target),
        pack: Some(abi::BlobId::Sha256(digest)),
    };
    match submitted(host, push).await {
        Ended::Applied(output) => Ok(match (reported(&output, &order.target), order.new_branch) {
            (Reported::Updated, _) => Pushed::Landed {
                commit,
                blob: built.blob.to_hex(),
            },
            (Reported::Moved, false) => Pushed::Behind,
            (Reported::Moved, true) => {
                Pushed::Refused("a branch of that name already exists".to_owned())
            }
            (Reported::Refused(reason), _) => Pushed::Refused(reason),
        }),
        ended => Ok(Pushed::NotTaken(
            view::design::ended(&ended).unwrap_or_default(),
        )),
    }
}

/// Who commits, and where the branch browsed stands: nowhere once someone deleted it.
pub(crate) struct Committer {
    pub(crate) hash: Hash,
    pub(crate) head: Option<String>,
    pub(crate) name: String,
    pub(crate) email: String,
}

/// A commit asked for: the ref it goes to, the one its file was read on, and its message.
#[derive(Clone, Debug)]
pub(crate) struct Sent {
    pub(crate) target: Vec<u8>,
    pub(crate) browsed: Vec<u8>,
    pub(crate) message: String,
}

impl Editor {
    fn commit(&mut self, key: EditKey, by: Committer, cx: &mut Context<Self>) {
        let repo = self.repo.clone();
        let Some(edit) = self.edit_mut(&key) else {
            return;
        };
        let (path, text) = (edit.path.clone(), edit.text.text().into_bytes());
        let (began, base, browsed) = (edit.head.clone(), edit.base.clone(), edit.rev.clone());
        let Some(form) = &mut edit.commit else {
            return;
        };
        cx.notify();
        let new_branch = form.destination == Destination::NewBranch;
        let branch = form.branch.text().trim().to_owned();
        let message = form.message.text().trim().to_owned();
        if message.is_empty() || (new_branch && branch.is_empty()) {
            form.saving = Some(Saving::Failed(
                "A commit needs a message, and a new branch a name".to_owned(),
            ));
            return;
        }
        let onto = match new_branch {
            true => Some(began),
            false => by.head,
        };
        let Some(head) = onto else {
            form.saving = Some(Saving::Failed(format!(
                "{} was deleted since this edit began: commit it to a new branch instead",
                crate::words::ref_label(&browsed)
            )));
            form.destination = Destination::NewBranch;
            return;
        };
        form.saving = Some(Saving::Working);
        let target = match new_branch {
            true => format!("refs/heads/{branch}").into_bytes(),
            false => browsed.clone(),
        };
        let order = Order {
            repo,
            hash: by.hash,
            head,
            base,
            target: target.clone(),
            new_branch,
            path,
            text,
            name: by.name,
            email: by.email,
            message: message.clone(),
        };
        let sent = Sent {
            target,
            browsed,
            message,
        };
        cx.land(commit(cx.host(), order), move |editor, pushed, cx| {
            editor.committed(&key, pushed, sent, cx);
        })
        .detach();
    }

    pub(crate) fn committed(
        &mut self,
        key: &EditKey,
        pushed: Result<Pushed, Error>,
        sent: Sent,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        let is_behind = matches!(pushed, Ok(Pushed::Behind));
        let why = match pushed {
            Ok(Pushed::Landed { blob, .. }) => {
                let path = self.end_edit(key).map(|edit| edit.path);
                if let Some(path) = path.as_ref().filter(|_| sent.target == sent.browsed) {
                    self.open_in_tab(path, &blob, true);
                }
                let by = key.0;
                return cx.emit(Told::Committed {
                    by,
                    path,
                    blob,
                    sent,
                });
            }
            Err(error) => view::design::failure(&Err(error)).unwrap_or_default(),
            Ok(Pushed::NotTaken(why)) => why,
            Ok(Pushed::Behind) => format!(
                "{} has moved on since this edit began: commit it to a new branch instead",
                crate::words::ref_label(&sent.browsed)
            ),
            Ok(Pushed::Refused(reason)) => format!(
                "Pushing to {} was refused: {reason}",
                crate::words::ref_label(&sent.target)
            ),
        };
        let Some(edit) = self.edit_mut(key) else {
            return;
        };
        if let Some(form) = &mut edit.commit {
            form.saving = Some(Saving::Failed(why.clone()));
            if is_behind {
                form.destination = Destination::NewBranch;
            }
        }
        let path = edit.path.clone();
        cx.emit(Told::NotCommitted {
            edit: key.clone(),
            path,
            why,
        });
    }
}

impl Forge {
    pub(crate) fn commit_edit(&mut self, cx: &mut Context<Self>) {
        let (Some((info, _)), Some(me)) = (self.repo(), self.me_principal()) else {
            return;
        };
        let head = self.head_oid();
        let is_unread = head.is_none() && !self.resolves();
        if is_unread {
            return;
        }
        let by = Committer {
            hash: hash_of(info.repo.hash),
            head,
            name: self.principal_name(&me),
            email: format!("account-{}", self.my_account().unwrap_or_default()),
        };
        let Some(key) = self.open_edit().map(|edit| edit.key()) else {
            return;
        };
        self.in_editor(cx, |editor, cx| editor.commit(key, by, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(name: &str, kind: EntryKind, oid: &str) -> TreeInfo {
        TreeInfo {
            kind,
            name: name.as_bytes().to_vec(),
            oid: oid.to_owned(),
        }
    }

    fn author() -> Signature {
        Signature {
            name: b"Ada".to_vec(),
            email: b"account-7".to_vec(),
            time: 1_793_000_000,
            offset_minutes: 0,
        }
    }

    #[test]
    fn an_edit_replaces_its_blob_and_every_tree_above_it_keeping_the_rest() {
        let a = "a".repeat(40);
        let b = "b".repeat(40);
        let src = "c".repeat(40);
        let built = build(&Commission {
            hash: Hash::Sha1,
            parent: Oid::from_hex(Hash::Sha1, "d".repeat(40)).unwrap(),
            path: b"src/run.sh".to_vec(),
            text: b"echo hi\n".to_vec(),
            directories: vec![
                vec![
                    info("README.md", EntryKind::File, &a),
                    info("src", EntryKind::Directory, &src),
                ],
                vec![
                    info("run.sh", EntryKind::Executable, &b),
                    info("lib.rs", EntryKind::File, &a),
                ],
            ],
            author: author(),
            message: "Update run.sh".to_owned(),
        })
        .unwrap();
        let kinds: Vec<Kind> = built.objects.iter().map(|object| object.kind).collect();
        assert_eq!(kinds, [Kind::Blob, Kind::Tree, Kind::Tree, Kind::Commit]);
        let src_tree = Tree::parse(&built.objects[1].body, Hash::Sha1).unwrap();
        let run = src_tree.find(b"run.sh").unwrap();
        assert_eq!((run.mode, run.id), (Mode::Executable, built.blob));
        assert_eq!(src_tree.find(b"lib.rs").unwrap().id.to_hex(), a);
        let root = Tree::parse(&built.objects[2].body, Hash::Sha1).unwrap();
        let src_id = built.objects[1].id(Hash::Sha1).unwrap();
        assert_eq!(root.find(b"src").unwrap().id, src_id);
        assert_eq!(root.find(b"README.md").unwrap().id.to_hex(), a);
        let commit = Commit::parse(&built.objects[3].body, Hash::Sha1).unwrap();
        assert_eq!(commit.tree, built.objects[2].id(Hash::Sha1).unwrap());
        assert_eq!(commit.parents[0].to_hex(), "d".repeat(40));
        assert_eq!(commit.message, b"Update run.sh\n");
        assert_eq!(built.commit, built.objects[3].id(Hash::Sha1).unwrap());
    }

    #[test]
    fn a_new_file_lands_as_a_regular_file() {
        let built = build(&Commission {
            hash: Hash::Sha256,
            parent: Oid::from_hex(Hash::Sha256, "e".repeat(64)).unwrap(),
            path: b"notes.txt".to_vec(),
            text: b"hello".to_vec(),
            directories: vec![Vec::new()],
            author: author(),
            message: "Add notes".to_owned(),
        })
        .unwrap();
        let root = Tree::parse(&built.objects[1].body, Hash::Sha256).unwrap();
        assert_eq!(root.find(b"notes.txt").unwrap().mode, Mode::Regular);
    }

    #[test]
    fn the_request_is_one_command_line_then_a_flush() {
        let line = request(&"0".repeat(40), &"1".repeat(40), b"refs/heads/edit/x");
        let expected = format!(
            "{} {} refs/heads/edit/x\0report-status\n",
            "0".repeat(40),
            "1".repeat(40)
        );
        assert_eq!(&line[4..line.len() - 4], expected.as_bytes());
        assert_eq!(&line[line.len() - 4..], b"0000");
    }

    #[test]
    fn a_report_names_why_its_ref_was_refused() {
        let main = b"refs/heads/main";
        assert_eq!(
            reported(b"000eunpack ok\n0019ok refs/heads/main\n0000", main),
            Reported::Updated
        );
        assert_eq!(
            reported(
                b"000eunpack ok\n0030ng refs/heads/main non-fast-forward\n0000",
                main
            ),
            Reported::Moved
        );
        assert_eq!(
            reported(
                b"000eunpack ok\n0025ng refs/heads/main stale info\n0000",
                main
            ),
            Reported::Moved
        );
        assert_eq!(
            reported(
                b"000eunpack ok\n0029ng refs/heads/a b funny refname\n0000",
                b"refs/heads/a b"
            ),
            Reported::Refused("funny refname".to_owned())
        );
        assert_eq!(
            reported(b"001dunpack index-pack failed\n0000", main),
            Reported::Refused("unpack index-pack failed".to_owned())
        );
    }

    #[test]
    fn an_edit_lands_only_on_the_blob_it_began_from() {
        let listed = vec![
            vec![info("src", EntryKind::Directory, &"c".repeat(40))],
            vec![info("run.sh", EntryKind::File, &"b".repeat(40))],
        ];
        assert!(began_from(&listed, b"src/run.sh", &"b".repeat(40)));
        assert!(!began_from(&listed, b"src/run.sh", &"a".repeat(40)));
        assert!(!began_from(&listed, b"src/gone.sh", &"b".repeat(40)));
    }
}
