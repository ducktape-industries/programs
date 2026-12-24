//! Network profile: the network's own picture, and its owners' actions to replace or remove it.
mod mark;
mod render;
#[cfg(test)]
mod tests;

use mark::{Digest, LOGO};
use profile_contract::{BlobId, Contract as Profile};
use serde::{Deserialize, Serialize};
use view::host::Ended;
use view::prelude::*;

pub use mark::Mark;
export_notifier!(Mark);

#[derive(Default, Serialize, Deserialize)]
pub struct Editor {
    #[serde(skip)]
    session: Session,
    #[serde(skip)]
    whose: view::Whose,
    #[serde(skip)]
    logo: Reread<Option<Digest>>,
    #[serde(skip)]
    access: Reread<Access>,
    #[serde(skip)]
    edit: Edit,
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
        _work: Task<()>,
    },
    Failed(String),
}

impl View for Editor {
    const NAME: &'static str = "Network profile";
    const DESCRIPTION: &'static str = "See this network’s logo. Owners can change or remove it.";
    const DOORLESS: bool = true;
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Host,
        Capability::Program,
        Capability::Op,
        Capability::File,
    ];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |editor, session, cx| match session {
            Ok(session) => editor.seated(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
    }
}

export_view!(Editor);

impl Editor {
    fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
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
        self.read(cx);
        self.permissions(cx);
        cx.notify();
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |editor| &mut editor.logo,
            |_, reading| mark::logo(reading.host()),
            Self::read,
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
            self.edit = Edit::Failed("Choose an image file.".into());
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
                        editor.edit = Edit::Failed("The upload did not return one image.".into());
                        cx.notify();
                    }
                },
                Err(error) => editor.failed(error, cx),
            }),
        };
        cx.notify();
    }

    fn save(&mut self, picture: Option<(Digest, &'static str)>, cx: &mut Context<Self>) {
        let write = write(cx.host(), picture);
        self.edit = Edit::Saving {
            _work: cx.hear(write, |editor, ended, cx| {
                editor.edit = design::ended(&ended).map_or(Edit::Idle, Edit::Failed);
                cx.notify();
            }),
        };
        cx.notify();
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
            value: profile_contract::Value::Blob {
                id: BlobId::Sha256(digest),
                media: media.into(),
            },
        },
        None => profile_contract::Op::Clear { name },
    };
    let answer = host.ask::<Submit<Profile>>(op).await;
    host.ended(profile_contract::PROGRAM, answer).await
}
