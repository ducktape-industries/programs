//! A network's logo where a page shows it: reading it, and what its owners do to replace or remove it.

#[macro_use(say)]
extern crate view as _;

mod render;

use profile_contract::{BlobId, Contract as Profile, LARGEST_LOGO, Value};
use view::Ended;
use view::prelude::*;

pub const LOGO: &str = "logo";
pub type Digest = [u8; 32];

#[derive(Default)]
pub struct Logo {
    session: Session,
    whose: view::Whose,
    shown: Reread<Option<Digest>>,
    access: Reread<Access>,
    /// What stood before the picture saved last, shown until that one is drawn.
    before: Option<Digest>,
    edit: Edit,
    results: design::Results,
}

#[derive(PartialEq)]
enum Access {
    Unsupported,
    Unowned,
    ReadOnly,
    Membership {
        group: profile_contract::GroupId,
        account: u64,
        member: bool,
    },
}

#[derive(Default)]
enum Edit {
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
    let entries = host
        .query(profile_contract::ask::Entries {
            names: vec![LOGO.into()],
        })
        .await?;
    let value = entries.into_iter().next().and_then(|(_, entry)| entry);
    Ok(match value.map(|entry| entry.value) {
        Some(Value::Blob {
            id: BlobId::Sha256(id),
            media,
        }) if media.starts_with("image/") => Some(id),
        _ => None,
    })
}

impl Logo {
    pub fn network(&self) -> String {
        let chain = self.session.chain_id.parse::<ducklink::ChainId>();
        chain.map_or_else(|_| self.session.chain_id.clone(), |chain| chain.label)
    }

    pub fn is_added(&self) -> Option<bool> {
        self.shown.ready().map(Option::is_some)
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

    fn read_again(&mut self, cx: &mut Context<Self>) {
        self.read_shown(cx);
        self.permissions(cx);
    }

    fn read_shown(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |editor| &mut editor.shown,
            |_, reading| logo(reading.host()),
            Self::read_shown,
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

    fn pick(&mut self, cx: &mut Context<Self>) {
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

    fn save(&mut self, picture: Option<(Digest, &'static str)>, cx: &mut Context<Self>) {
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

    fn shown_logo(&self) -> Option<Digest> {
        self.shown.ready().copied().flatten()
    }

    fn ask_to_remove(&mut self, cx: &mut Context<Self>) {
        if let Some(logo) = self.shown_logo() {
            self.edit = Edit::AskingToRemove(logo);
            cx.notify();
        }
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        self.edit = Edit::Idle;
        cx.notify();
    }

    fn failed(&mut self, error: Error, cx: &mut Context<Self>) {
        self.edit = Edit::Failed(design::sentence(&error));
        cx.notify();
    }
}

async fn access(host: Host, account: Option<u64>) -> Result<Access, Error> {
    let kinds = host.query(profile_contract::ask::Kinds).await?;
    let supported = kinds
        .into_iter()
        .any(|(name, kind)| name == LOGO && matches!(kind, profile_contract::Kind::Blob { .. }));
    if !supported {
        return Ok(Access::Unsupported);
    }
    let Some(group) = host.query(profile_contract::ask::Owners).await? else {
        return Ok(Access::Unowned);
    };
    let Some(account) = account else {
        return Ok(Access::ReadOnly);
    };
    let member = host
        .query(ownership_contract::ask::InGroup { group, account })
        .await?;
    Ok(Access::Membership {
        group,
        account,
        member,
    })
}

async fn write(host: Host, picture: Option<(Digest, &'static str)>) -> Ended {
    let name = LOGO.to_owned();
    let op = match picture {
        Some((digest, media)) => profile_contract::Op::Set {
            name,
            value: Value::Blob {
                id: BlobId::Sha256(digest),
                media: media.into(),
            },
        },
        None => profile_contract::Op::Clear { name },
    };
    let answer = host.ask::<Submit<Profile>>(op).await;
    host.ended(profile_contract::PROGRAM, answer).await
}

view::sentences!();
