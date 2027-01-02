//! Change photo and Remove photo: the reader picks a picture, cuts its square
//! in the crop sheet and saves it on their account or their agent’s, or takes the avatar off.
//! Neither changes the bio.
use view::host::Ended;
use view::methods::{
    BlobBody, FilePick, FileRead, FileRelease, Method as _, NewBlob, OpPut, Pick, PutBlobs,
    ReadFile,
};
use view::prelude::*;

use crate::Settings;
use crate::photo::Photo;
use crate::state::{Form, Problem};
use identity_role::{Change, act};

const KIND: &str = "avatar";

fn shows(account: u64, picture: Option<abi::BlobId>) -> act::SetAccount {
    act::SetAccount {
        account,
        changes: vec![Change::Avatar(picture)],
    }
}

struct PickedFile(Host, u64);

impl Drop for PickedFile {
    fn drop(&mut self) {
        self.0.notify::<FileRelease>(vec![self.1]);
    }
}

impl Settings {
    pub(crate) fn watch_editor(&mut self, cx: &mut Context<Self>) {
        let Some(number) = self.editor else { return };
        cx.stand(
            self,
            |view| &mut view.target,
            identity_role::ask::Get { number },
            std::convert::identity,
            |view, _| {
                if view.editable_agent().is_none() {
                    view.clear_photo();
                }
            },
        );
    }

    pub(crate) fn clear_photo(&mut self) {
        self.photo_of = None;
        self.change_photo = Form::default();
        self.remove_photo = Form::default();
        self.photo = None;
    }

    pub(crate) fn leave_editor(&mut self, cx: &mut Context<Self>) {
        if cx.in_card() {
            cx.host()
                .notify::<view::methods::HostNavigate>(view::methods::Navigation::Done);
        } else {
            self.route_to("account", cx);
        }
    }

    pub(crate) fn ask_hosted(&mut self, cx: &mut Context<Self>) {
        let hosted = cx.host().hosted();
        let asked = async move { Ok::<_, view::host::Error>(hosted.await) };
        cx.land(asked, |view, hosted, cx| {
            let kinds = [FilePick::KIND, FileRead::KIND, OpPut::KIND];
            let hosted = hosted.ok().flatten();
            view.reads_files = hosted
                .as_ref()
                .is_some_and(|hosted| kinds.iter().all(|kind| hosted.has(kind)));
            let since = view::methods::Place::ADD_DEVICE_SINCE_LEVEL;
            view.shows_add_device = Some(hosted.is_some_and(|hosted| hosted.level >= since));
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn photo_opening(&self, number: u64) -> bool {
        self.photo_of == Some(number) && self.change_photo.busy() && self.photo.is_none()
    }

    pub(crate) fn photo_removing(&self, number: u64) -> bool {
        self.photo_of == Some(number) && self.remove_photo.busy()
    }

    pub(crate) fn photo_stopped(&self, number: u64) -> Option<&Form> {
        if self.photo_of != Some(number) || self.photo.is_some() {
            return None;
        }
        [&self.change_photo, &self.remove_photo]
            .into_iter()
            .find(|form| form.problem().is_some())
    }

    pub(crate) fn change_photo(&mut self, number: u64, cx: &mut Context<Self>) {
        if !self.shows_card_of(number) {
            return;
        }
        if self.change_photo.busy() || self.remove_photo.busy() {
            return;
        }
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
            let _held = PickedFile(host.clone(), file.file);
            host.ask::<FileRead>(ask).await.map(Some)
        };
        let reading = cx.land(read, |view, read, cx| {
            view.change_photo.sending = None;
            match read {
                Ok(None) => {}
                Ok(Some(bytes)) => match Photo::decode(&bytes) {
                    Some(photo) => view.photo = Some(photo),
                    None => view.change_photo.stops(Problem::NotAPicture),
                },
                Err(refusal) => {
                    let said = design::sentence(&refusal);
                    view.change_photo.stops(Problem::Refused(said));
                }
            }
            cx.notify();
        });
        self.photo_of = Some(number);
        self.change_photo.sends(reading);
        self.remove_photo.drops_its_problem();
        cx.notify();
    }

    pub(crate) fn save_photo(&mut self, cx: &mut Context<Self>) {
        let (Some(photo), Some(number)) = (self.photo_shown(), self.photo_of) else {
            return;
        };
        if self.change_photo.busy() {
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
            let held = match put.await {
                Ok(held) => held,
                Err(refusal) => return Ended::Unsent(refusal),
            };
            let Some(digest) = held.first().copied() else {
                let nothing = say!(host_held_no_blob_for).into();
                return Ended::Unsent(view::host::malformed(nothing));
            };
            let picture = Some(abi::BlobId::Sha256(digest));
            host.act(shows(number, picture)).await
        };
        self.set_avatar(set, |view| &mut view.change_photo, say!(photo_changed), cx);
    }

    pub(crate) fn remove_photo(&mut self, number: u64, cx: &mut Context<Self>) {
        if !self.shows_card_of(number) {
            return;
        }
        if self.change_photo.busy() || self.remove_photo.busy() {
            return;
        }
        self.photo_of = Some(number);
        self.change_photo.drops_its_problem();
        let set = cx.host().act(shows(number, None));
        self.set_avatar(set, |view| &mut view.remove_photo, say!(photo_removed), cx);
    }

    fn set_avatar(
        &mut self,
        set: impl Future<Output = Ended> + 'static,
        form: fn(&mut Settings) -> &mut Form,
        landed: &'static str,
        cx: &mut Context<Self>,
    ) {
        let setting = cx.hear(set, move |view, ended, cx| {
            let sent = form(view);
            sent.sending = None;
            match design::ended(&ended) {
                None => {
                    view.photo = None;
                    view.results.say(landed);
                }
                Some(said) => sent.stops(Problem::Refused(said)),
            }
            cx.notify();
        });
        form(self).sends(setting);
        cx.notify();
    }

    pub(crate) fn cancel_photo(&mut self, cx: &mut Context<Self>) {
        if !self.change_photo.busy() {
            self.photo = None;
            self.change_photo.drops_its_problem();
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
