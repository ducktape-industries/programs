//! Change photo and Remove photo: the reader picks a picture, cuts its square
//! in the crop sheet and saves it as the avatar of their account or of an
//! agent they manage, or takes the avatar off. Both keep the card's bio.
use view::faces::{Card, Wearer};
use view::methods::{
    BlobBody, FilePick, FileRead, FileRelease, Method as _, NewBlob, OpPut, Pick, PutBlobs,
    ReadFile,
};
use view::prelude::*;

use crate::Settings;
use crate::photo::Photo;
use crate::queries::{Account, Agent, Seat, Stopped};
use crate::state::{Form, Problem};
use identity_contract::{AccountNumber, Contract as Identity};

const KIND: &str = "avatar";

impl Settings {
    pub(crate) fn ask_hosted(&mut self, cx: &mut Context<Self>) {
        let hosted = cx.host().hosted();
        let asked = async move { Ok::<_, view::host::Error>(hosted.await) };
        cx.land(asked, |view, hosted, cx| {
            let kinds = [FilePick::KIND, FileRead::KIND, OpPut::KIND];
            let hosted = hosted.ok().flatten();
            view.reads_files = hosted
                .as_ref()
                .is_some_and(|hosted| kinds.iter().all(|kind| hosted.has(kind)));
            view.shows_add_device = hosted
                .is_some_and(|hosted| hosted.level >= view::methods::Place::ADD_DEVICE_SINCE_LEVEL);
            cx.notify();
        })
        .detach();
    }

    fn seated(&self) -> Option<&Account> {
        match self.account.ready() {
            Some(Some(Seat::Account(account))) => Some(account),
            _ => None,
        }
    }

    fn bio_of(&self, number: u64) -> Option<Option<String>> {
        let account = self.seated()?;
        if account.number == number {
            return Some(account.bio.clone());
        }
        let agent = account.agents.iter().find(|agent| agent.number == number)?;
        Some(agent.bio.clone())
    }

    pub(crate) fn own_face(&self, account: &Account, cx: &mut Context<Self>) -> Wearer {
        let card = Card {
            number: account.number,
            being: account.kind.being(),
            name: account.name.clone().into(),
            avatar: account.avatar,
        };
        card.worn(self.portraits.as_ref(), cx)
    }

    pub(crate) fn agent_face(&self, agent: &Agent, cx: &mut Context<Self>) -> Wearer {
        let card = Card {
            number: agent.number,
            being: agent.kind.being(),
            name: agent.name.clone().into(),
            avatar: agent.avatar,
        };
        card.worn(self.portraits.as_ref(), cx)
    }

    pub(crate) fn stopped_face(&self, stopped: &Stopped, cx: &mut Context<Self>) -> Wearer {
        let card = Card {
            number: stopped.number,
            being: stopped.being,
            name: stopped.name.clone().into(),
            avatar: stopped.avatar,
        };
        card.worn(self.portraits.as_ref(), cx)
    }

    pub(crate) fn blocked_face(
        &self,
        number: AccountNumber,
        card: &identity_contract::Card,
        cx: &mut Context<Self>,
    ) -> Wearer {
        let card = Card {
            number,
            being: None,
            name: card.name.clone().into(),
            avatar: card.avatar,
        };
        card.worn(self.portraits.as_ref(), cx)
    }

    pub(crate) fn photo_opening(&self, number: u64) -> bool {
        self.photo_of == Some(number) && self.change_photo.busy && self.photo.is_none()
    }

    pub(crate) fn photo_removing(&self, number: u64) -> bool {
        self.photo_of == Some(number) && self.remove_photo.busy
    }

    pub(crate) fn photo_stopped(&self, number: u64) -> Option<&Form> {
        if self.photo_of != Some(number) || self.photo.is_some() {
            return None;
        }
        [&self.change_photo, &self.remove_photo]
            .into_iter()
            .find(|form| form.problem.is_some())
    }

    pub(crate) fn change_photo(&mut self, number: u64, cx: &mut Context<Self>) {
        if self.change_photo.busy || self.remove_photo.busy {
            return;
        }
        self.photo_of = Some(number);
        self.change_photo.busy = true;
        self.change_photo.problem = None;
        self.remove_photo.problem = None;
        cx.notify();
        let host = cx.host();
        let picked = host.ask::<FilePick>(Pick { multiple: false });
        let read = async move {
            let Some(file) = picked.await?.into_iter().next() else {
                return Ok(None);
            };
            let ask = ReadFile {
                file: file.file,
                offset: 0,
                len: file.size,
            };
            let bytes = host.ask::<FileRead>(ask).await;
            host.notify::<FileRelease>(vec![file.file]);
            bytes.map(Some)
        };
        cx.land(read, |view, read, cx| {
            view.change_photo.busy = false;
            match read {
                Ok(None) => {}
                Ok(Some(bytes)) => match Photo::decode(&bytes) {
                    Some(photo) => view.photo = Some(photo),
                    None => view.change_photo.problem = Some(Problem::NotAPicture),
                },
                Err(refusal) => {
                    let said = design::sentence(&refusal);
                    view.change_photo.problem = Some(Problem::Refused(said));
                }
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn save_photo(&mut self, cx: &mut Context<Self>) {
        let (Some(photo), Some(number)) = (&self.photo, self.photo_of) else {
            return;
        };
        let Some(bio) = self.bio_of(number) else {
            return;
        };
        if self.change_photo.busy {
            return;
        }
        let saved = photo.saved();
        let host = cx.host();
        let put = host.put(PutBlobs {
            blobs: vec![NewBlob {
                kind: KIND.into(),
                body: BlobBody::Bytes(saved),
            }],
        });
        let set = async move {
            let held = put.await?;
            let Some(digest) = held.first().copied() else {
                return Err(view::host::malformed(
                    "the host held no blob for the picture".into(),
                ));
            };
            let op = identity_contract::Op::SetProfile {
                account: number,
                avatar: Some(abi::BlobId::Sha256(digest)),
                bio,
            };
            host.ask::<Submit<Identity>>(op).await
        };
        self.set_profile(set, |view| &mut view.change_photo, cx);
    }

    pub(crate) fn remove_photo(&mut self, number: u64, cx: &mut Context<Self>) {
        let Some(bio) = self.bio_of(number) else {
            return;
        };
        if self.change_photo.busy || self.remove_photo.busy {
            return;
        }
        let op = identity_contract::Op::SetProfile {
            account: number,
            avatar: None,
            bio,
        };
        self.photo_of = Some(number);
        self.change_photo.problem = None;
        let set = cx.host().ask::<Submit<Identity>>(op);
        self.set_profile(set, |view| &mut view.remove_photo, cx);
    }

    fn set_profile(
        &mut self,
        set: impl Future<Output = Result<Submitted, view::host::Error>> + 'static,
        form: fn(&mut Settings) -> &mut Form,
        cx: &mut Context<Self>,
    ) {
        let pending = form(self);
        pending.busy = true;
        pending.problem = None;
        cx.notify();
        cx.land(set, move |view, result, cx| {
            let pending = form(view);
            pending.busy = false;
            match design::failure(&result) {
                None => view.photo = None,
                Some(said) => form(view).problem = Some(Problem::Refused(said)),
            }
            view.refresh_account(cx);
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn cancel_photo(&mut self, cx: &mut Context<Self>) {
        if !self.change_photo.busy {
            self.photo = None;
            self.change_photo.problem = None;
        }
        cx.notify();
    }

    pub(crate) fn drag_photo(&mut self, (x, y): (Pixels, Pixels), cx: &mut Context<Self>) {
        if let Some(photo) = &mut self.photo {
            photo.dragged((f32::from(x), f32::from(y)));
            cx.notify();
        }
    }

    pub(crate) fn slide_zoom(&mut self, by: f32, travel: f32, cx: &mut Context<Self>) {
        if let Some(photo) = &mut self.photo {
            photo.slid(by / travel);
            cx.notify();
        }
    }

    pub(crate) fn pinch_photo(&mut self, delta: f32, cx: &mut Context<Self>) {
        if let Some(photo) = &mut self.photo {
            photo.pinched(delta);
            cx.notify();
        }
    }
}
