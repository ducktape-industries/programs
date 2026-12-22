//! Network profile: the network's own picture, and its owners' actions to replace or remove it.
mod mark;
mod render;
#[cfg(test)]
mod tests;

use mark::{Digest, LOGO};
use profile_contract::{BlobId, Contract as Profile};
use serde::{Deserialize, Serialize};
use view::prelude::*;

pub use mark::Mark;
export_notifier!(Mark);

#[derive(Default, Serialize, Deserialize)]
pub struct Editor {
    #[serde(skip)]
    session: Session,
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
        Capability::Host,
        Capability::Program,
        Capability::Op,
        Capability::File,
    ];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |editor, session, cx| match session {
            Ok(session) => editor.seated(session, cx),
            Err(error) => editor.failed(error, cx),
        })
        .detach();
        let logo = profile_contract::ask::Entries { names: Vec::new() };
        cx.follow_reads::<Profile>(
            &[&logo, &profile_contract::ask::Owners],
            |editor, change, cx| match change {
                Ok(change) => {
                    if change.as_ref().is_none_or(|change| {
                        change.touches::<Profile, _>(&profile_contract::Query::Owners)
                    }) {
                        editor.permissions(cx);
                    }
                    editor.read(cx);
                }
                Err(error) => editor.failed(error, cx),
            },
        )
        .detach();
        let membership = ownership_contract::ask::InGroup {
            group: Default::default(),
            account: 0,
        };
        cx.follow_reads::<ownership_contract::Contract>(&[&membership], |editor, change, cx| {
            match change {
                Ok(change) => {
                    let changed = match editor.access.ready() {
                        Some(Access::Membership { group, account, .. }) => {
                            let membership = ownership_contract::Query::InGroup {
                                group: *group,
                                account: *account,
                            };
                            change.as_ref().is_none_or(|change| {
                                change.touches::<ownership_contract::Contract, _>(&membership)
                            })
                        }
                        None => true,
                        _ => false,
                    };
                    if changed {
                        editor.permissions(cx);
                    }
                }
                Err(error) => editor.failed(error, cx),
            }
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
        *self = Self {
            session,
            ..Self::default()
        };
        self.read(cx);
        self.permissions(cx);
        cx.notify();
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |editor| &mut editor.logo,
            |_, cx| mark::logo(cx.host()),
            Self::read,
        );
    }

    fn permissions(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |editor| &mut editor.access,
            |editor, cx| access(cx.host(), editor.session.account),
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
            _work: cx.spawn(async move |this, cx| {
                let result = write.await;
                let _ = this.update(cx, |editor, cx| {
                    editor.edit = result;
                    editor.read(cx);
                    cx.notify();
                });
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
    let Some(account) = account else {
        return Ok(Access::ReadOnly);
    };
    let Some(group) = host.query(profile_contract::ask::Owners).await? else {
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

async fn write(host: Host, picture: Option<(Digest, &'static str)>) -> Edit {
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
    match host.ask::<Submit<Profile>>(op).await {
        Ok(Submitted::Applied { .. }) => {}
        Ok(Submitted::Refused { refusal, .. }) | Err(refusal) => {
            return Edit::Failed(design::sentence(&refusal));
        }
        Ok(Submitted::InDoubt { .. }) => {
            return Edit::Failed("The network has not confirmed the change.".into());
        }
    }
    if let Some((digest, _)) = picture {
        let taken = blobs_contract::Op::Taken {
            blobs: vec![BlobId::Sha256(digest)],
        };
        match host.ask::<Submit<blobs_contract::Contract>>(taken).await {
            Ok(Submitted::Applied { .. }) => {}
            Ok(Submitted::Refused { refusal, .. }) | Err(refusal) => {
                return Edit::Failed(format!(
                    "Logo saved. Could not release the upload: {}",
                    design::sentence(&refusal)
                ));
            }
            Ok(Submitted::InDoubt { .. }) => {
                return Edit::Failed("Logo saved. Release of the upload is not confirmed.".into());
            }
        }
    }
    Edit::Idle
}
