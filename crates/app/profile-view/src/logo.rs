//! The logo and introduction, who edits them, and putting up or removing the picture.
use abi::BlobId;
use ownership_role::ask::GroupWith;
use ownership_role::{WhichGroup, lists_any};
use profile_contract::{BIO, Contract, GroupId, Kind, LARGEST_LOGO, LOGO, Op, PROGRAM, Value, ask};
use view::Ended;
use view::prelude::*;

pub type Digest = [u8; 32];

/// The two entries a reader sees together under the network's name.
#[derive(Default, PartialEq)]
pub(super) struct Introduction {
    pub logo: Option<Digest>,
    pub bio: String,
}

impl Introduction {
    fn ask() -> profile_trait::ask::Entries {
        profile_trait::ask::Entries {
            names: vec![LOGO.into(), BIO.into()],
        }
    }

    fn from_entries(entries: Vec<Option<Value>>) -> Self {
        let mut entries = entries.into_iter();
        let logo = Self::picture(entries.next().flatten());
        let bio = match entries.next().flatten() {
            Some(Value::Text(words)) => words,
            _ => String::new(),
        };
        Self { logo, bio }
    }

    fn picture(entry: Option<Value>) -> Option<Digest> {
        match entry {
            Some(Value::Blob {
                id: BlobId::Sha256(id),
                media,
            }) if media.starts_with("image/") => Some(id),
            _ => None,
        }
    }
}

#[derive(Default)]
pub struct Logo {
    session: Session,
    whose: view::Whose,
    pub(super) shown: Reread<Introduction>,
    pub(super) access: Reread<Permissions>,
    pub(super) bio: crate::bio::Draft,
    /// What stood before the picture saved last, shown until that one is drawn.
    pub(super) before: Option<Digest>,
    pub(super) edit: Edit,
    pub(super) results: design::Results,
}

#[derive(PartialEq)]
pub(super) struct Permissions {
    pub logo: bool,
    pub bio: bool,
    pub access: Access,
}

#[derive(PartialEq)]
pub(super) enum Access {
    Unowned,
    ReadOnly,
    Membership {
        group: GroupId,
        account: u64,
        member: bool,
    },
}

#[derive(Default)]
pub(super) enum Edit {
    #[default]
    Idle,
    Picking {
        _work: Task<()>,
    },
    Uploading {
        _work: Task<()>,
    },
    Saving {
        removes: bool,
        _work: Task<()>,
    },
    AskingToRemove(Digest),
    Failed(String),
}

pub async fn logo(host: Host) -> Result<Option<Digest>, Error> {
    let names = vec![LOGO.into()];
    let entries = host.query(profile_trait::ask::Entries { names }).await?;
    Ok(Introduction::picture(entries.into_iter().next().flatten()))
}

impl Logo {
    pub fn network(&self) -> String {
        design::network_called(&self.session.chain_id).to_owned()
    }

    pub fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
        let same_reader = (
            &self.session.chain_id,
            &self.session.signer,
            self.session.account,
        ) == (&session.chain_id, &session.signer, session.account);
        if same_reader {
            return;
        }
        if self.whose.changes(&session) {
            *self = Self {
                whose: std::mem::take(&mut self.whose),
                ..Self::default()
            };
        }
        self.session = session;
        self.access = Reread::default();
        self.read_shown(cx);
        self.permissions(cx);
        cx.notify();
    }

    pub(super) fn read_again(&mut self, cx: &mut Context<Self>) {
        self.read_shown(cx);
        self.permissions(cx);
    }

    pub(super) fn read_shown(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |editor| &mut editor.shown,
            |_, reading| {
                let host = reading.host();
                async move {
                    host.query(Introduction::ask())
                        .await
                        .map(Introduction::from_entries)
                }
            },
            Self::read_shown,
            |editor, _| {
                if let Some(standing) = editor.shown.ready() {
                    editor.bio.show(&standing.bio);
                }
            },
        );
    }

    fn permissions(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |editor| &mut editor.access,
            |editor, reading| access(reading.host(), editor.session.account),
            Self::permissions,
        );
    }

    pub(super) fn pick(&mut self, cx: &mut Context<Self>) {
        let picked = cx.host().ask::<FilePick>(Pick { multiple: false });
        self.edit = Edit::Picking {
            _work: cx.land(picked, |editor, picked, cx| match picked {
                Ok(files) => match files.into_iter().next() {
                    Some(file) => editor.upload(file, cx),
                    None => editor.cancel(cx),
                },
                Err(error) => editor.failed(error, cx),
            }),
        };
        cx.notify();
    }

    fn upload(&mut self, file: Picked, cx: &mut Context<Self>) {
        let media = view::file_preview::content_type(&file.name);
        if !media.starts_with("image/") {
            self.edit = Edit::Failed(say!(choose_image_file).into());
            cx.notify();
            return;
        }
        if file.size > LARGEST_LOGO {
            self.edit = Edit::Failed(say!(choose_image_of_at_most).into());
            cx.notify();
            return;
        }
        let blob = NewBlob {
            kind: "image".into(),
            body: BlobBody::Picked {
                file: file.file,
                offset: 0,
                len: file.size,
            },
        };
        let put = cx.host().put(PutBlobs { blobs: vec![blob] });
        self.edit = Edit::Uploading {
            _work: cx.land(put, move |editor, held, cx| match held {
                Ok(digests) => match digests.as_slice() {
                    [digest] => editor.save(Some((*digest, media)), cx),
                    _ => {
                        editor.edit = Edit::Failed(say!(upload_did_not_return_one).into());
                        cx.notify();
                    }
                },
                Err(error) => editor.failed(error, cx),
            }),
        };
        cx.notify();
    }

    pub(super) fn save(&mut self, picture: Option<(Digest, &'static str)>, cx: &mut Context<Self>) {
        let done = match picture {
            Some(_) => say!(logo_is_changed),
            None => say!(logo_is_removed),
        };
        let write = write(cx.host(), picture);
        self.before = self.shown_logo();
        self.edit = Edit::Saving {
            removes: picture.is_none(),
            _work: cx.hear(write, move |editor, ended, cx| {
                editor.edit = match design::ended(&ended) {
                    Some(problem) => Edit::Failed(problem),
                    None => {
                        editor.results.say(done);
                        Edit::Idle
                    }
                };
                cx.notify();
            }),
        };
        cx.notify();
    }

    pub(super) fn shown_logo(&self) -> Option<Digest> {
        self.shown.ready().and_then(|shown| shown.logo)
    }

    pub(super) fn ask_to_remove(&mut self, cx: &mut Context<Self>) {
        if let Some(logo) = self.shown_logo() {
            self.edit = Edit::AskingToRemove(logo);
            cx.notify();
        }
    }

    pub(super) fn cancel(&mut self, cx: &mut Context<Self>) {
        self.edit = Edit::Idle;
        cx.notify();
    }

    fn failed(&mut self, error: Error, cx: &mut Context<Self>) {
        self.edit = Edit::Failed(design::sentence(&error));
        cx.notify();
    }
}

async fn access(host: Host, account: Option<u64>) -> Result<Permissions, Error> {
    let kinds = host.query(ask::Kinds).await?;
    let logo = kinds
        .iter()
        .any(|(name, kind)| name == LOGO && matches!(kind, Kind::Blob { .. }));
    let bio = kinds
        .iter()
        .any(|(name, kind)| name == BIO && matches!(kind, Kind::Text));
    let access = match (logo || bio, account) {
        (true, Some(account)) => membership(host, account).await?,
        _ => Access::ReadOnly,
    };
    Ok(Permissions { logo, bio, access })
}

async fn membership(host: Host, account: u64) -> Result<Access, Error> {
    let Some(group) = host.query(ask::Owners).await? else {
        return Ok(Access::Unowned);
    };
    let asked = GroupWith::listing(WhichGroup::Number(group), account);
    let member = lists_any(host.query(asked).await?);
    Ok(Access::Membership {
        group,
        account,
        member,
    })
}

async fn write(host: Host, picture: Option<(Digest, &'static str)>) -> Ended {
    let name = LOGO.to_owned();
    let op = match picture {
        None => Op::Clear { name },
        Some((digest, media)) => {
            let id = BlobId::Sha256(digest);
            let media = media.to_owned();
            let value = Value::Blob { id, media };
            Op::Set { name, value }
        }
    };
    submit(host, op).await
}

pub(super) async fn submit(host: Host, op: Op) -> Ended {
    let sent = host.ask::<Submit<Contract>>(op).await;
    host.ended(PROGRAM, sent).await
}
