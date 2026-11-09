//! Device-picked files uploaded directly through the Telegram connection.
use crate::{Telegram, chats::Peer, rpc::Rpc};
use grammers_tl_types::{self as tl, Serializable};
use md5::{Digest, Md5};
use std::collections::BTreeMap;
use view::{host::Host, methods, prelude::*};

const PART: u64 = 512 * 1024;
const BIG_FILE: u64 = 10 * 1024 * 1024;

struct OwnedFile {
    picked: methods::Picked,
    host: Host,
}

impl Drop for OwnedFile {
    fn drop(&mut self) {
        self.host
            .notify::<methods::FileRelease>(vec![self.picked.file]);
    }
}

#[derive(Default)]
pub(crate) struct Uploads {
    files: BTreeMap<i64, Upload>,
    pick: Option<Task<()>>,
}

struct Upload {
    source: OwnedFile,
    peer: Peer,
    topic: Option<i32>,
    reply: Option<i32>,
    part: i32,
    parts: i32,
    hash: Md5,
    phase: Phase,
    photo: bool,
}

enum Phase {
    Queued,
    Reading { _task: Task<()> },
    Saving,
    Sending,
}

impl Telegram {
    pub(crate) fn pick_upload(&mut self, cx: &mut Context<Self>) {
        let can_send = self.live.ready && self.live.session.user.is_some();
        if !can_send {
            return;
        }
        let Some((peer, topic)) = self
            .history
            .as_ref()
            .map(|history| (history.peer, history.topic))
        else {
            return;
        };
        let host = cx.host();
        let picked = host.ask::<methods::FilePick>(methods::Pick { multiple: false });
        self.uploads.pick = Some(cx.land(
            async move {
                let files = picked.await?;
                Ok::<_, view::host::Error>(
                    files
                        .into_iter()
                        .map(|picked| OwnedFile {
                            picked,
                            host: host.clone(),
                        })
                        .collect::<Vec<_>>(),
                )
            },
            move |view, result, cx| {
                view.uploads.pick = None;
                match result {
                    Ok(files) => {
                        for file in files {
                            view.start_upload(peer, topic, file, false, cx);
                        }
                    }
                    Err(error) => view.failed = Some(design::sentence(&error)),
                }
                cx.notify();
            },
        ));
    }

    pub(crate) fn paste(&mut self, cx: &mut Context<Self>) {
        let can_send = self.live.ready && self.live.session.user.is_some();
        let Some((peer, topic)) = self
            .history
            .as_ref()
            .filter(|_| can_send)
            .map(|history| (history.peer, history.topic))
        else {
            return;
        };
        let host = cx.host();
        let asked = host.ask::<methods::ClipboardFiles>(());
        cx.spawn(async move |this, cx| {
            let pasted = asked.await;
            let _ = this.update_in(cx, move |view, window, cx| {
                view.pasted(peer, topic, pasted, host, window, cx)
            });
        })
        .detach();
    }

    fn pasted(
        &mut self,
        peer: Peer,
        topic: Option<i32>,
        pasted: Result<methods::Pasted, view::host::Error>,
        host: Host,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pasted = match pasted {
            Ok(pasted) => pasted,
            Err(error) => {
                self.failed = Some(design::sentence(&error));
                cx.notify();
                return;
            }
        };
        let text = pasted.text.replace("\r\n", "\n").replace('\r', "\n");
        if pasted.files.is_empty() && !text.is_empty() {
            let range = self.compose.selection();
            let caret = range.start + text.len();
            window.dispatch(self.compose.replace("compose", range, text, None, caret));
        }
        for picked in pasted.files {
            let photo = is_picture(&picked);
            let file = OwnedFile {
                picked,
                host: host.clone(),
            };
            self.start_upload(peer, topic, file, photo, cx);
        }
        cx.notify();
    }

    fn start_upload(
        &mut self,
        peer: Peer,
        topic: Option<i32>,
        source: OwnedFile,
        photo: bool,
        cx: &mut Context<Self>,
    ) {
        if source.picked.size == 0 {
            self.failed = Some("Telegram cannot send an empty file.".into());
            return;
        }
        let Ok(parts) = i32::try_from(source.picked.size.div_ceil(PART)) else {
            self.failed =
                Some("This file needs more parts than Telegram's protocol can name.".into());
            return;
        };
        let id = i64::from_le_bytes(crate::random::bytes());
        let reply = self.take_reply(peer, topic);
        self.uploads.files.insert(
            id,
            Upload {
                source,
                peer,
                topic,
                reply,
                part: 0,
                parts,
                hash: Md5::new(),
                phase: Phase::Queued,
                photo,
            },
        );
        self.read_upload_part(id, cx);
    }
}

impl Telegram {
    fn read_upload_part(&mut self, id: i64, cx: &mut Context<Self>) {
        let Some(upload) = self.uploads.files.get_mut(&id) else {
            return;
        };
        if !matches!(upload.phase, Phase::Queued) {
            return;
        }
        let offset = upload.part as u64 * PART;
        let len = (upload.source.picked.size - offset).min(PART);
        let read = upload
            .source
            .host
            .ask::<methods::FileRead>(methods::ReadFile {
                file: upload.source.picked.file,
                offset,
                len,
            });
        upload.phase = Phase::Reading {
            _task: cx.land(read, move |view, result, cx| {
                view.upload_part_read(id, result, cx);
            }),
        };
    }

    fn upload_part_read(
        &mut self,
        id: i64,
        result: Result<Vec<u8>, view::host::Error>,
        cx: &mut Context<Self>,
    ) {
        let bytes = match result {
            Ok(bytes) => bytes,
            Err(error) => return self.upload_failed(id, design::sentence(&error), cx),
        };
        let Some(upload) = self.uploads.files.get_mut(&id) else {
            return;
        };
        if !matches!(upload.phase, Phase::Reading { .. }) {
            return;
        }
        let offset = upload.part as u64 * PART;
        let expected = (upload.source.picked.size - offset).min(PART);
        if bytes.len() as u64 != expected {
            return self.upload_failed(
                id,
                "The device returned an incomplete file range.".into(),
                cx,
            );
        }
        let body = if upload.source.picked.size > BIG_FILE {
            tl::functions::upload::SaveBigFilePart {
                file_id: id,
                file_part: upload.part,
                file_total_parts: upload.parts,
                bytes,
            }
            .to_bytes()
        } else {
            upload.hash.update(&bytes);
            tl::functions::upload::SaveFilePart {
                file_id: id,
                file_part: upload.part,
                bytes,
            }
            .to_bytes()
        };
        let part = upload.part;
        upload.phase = Phase::Saving;
        self.call(Rpc::UploadPart(id, part), body, cx);
    }

    pub(crate) fn abandon_upload_call(&mut self, kind: &Rpc) {
        match kind {
            Rpc::UploadPart(id, _) | Rpc::SendMedia(_, Some(id)) => self.abandon_upload(*id),
            _ => {}
        }
    }

    pub(crate) fn abandon_upload(&mut self, id: i64) {
        self.uploads.files.remove(&id);
        self.live.calls.retain(|_, call| match &call.kind {
            Rpc::UploadPart(file, _) | Rpc::SendMedia(_, Some(file)) => *file != id,
            _ => true,
        });
    }

    pub(crate) fn upload_failed(&mut self, id: i64, why: String, cx: &mut Context<Self>) {
        self.abandon_upload(id);
        self.failed = Some(why);
        cx.notify();
    }
}

impl Telegram {
    pub(crate) fn upload_part_saved(
        &mut self,
        id: i64,
        part: i32,
        body: &[u8],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let saved = crate::auth::decode::<bool>(body).inspect_err(|_| self.abandon_upload(id))?;
        if !saved {
            self.abandon_upload(id);
            return Err("Telegram did not accept the file part.".into());
        }
        let Some(upload) = self.uploads.files.get_mut(&id) else {
            return Ok(());
        };
        let expected_part = upload.part == part && matches!(upload.phase, Phase::Saving);
        if !expected_part {
            return Ok(());
        }
        upload.part += 1;
        if upload.part < upload.parts {
            upload.phase = Phase::Queued;
            self.read_upload_part(id, cx);
            return Ok(());
        }
        let file = if upload.source.picked.size > BIG_FILE {
            tl::types::InputFileBig {
                id,
                parts: upload.parts,
                name: upload.source.picked.name.clone(),
            }
            .into()
        } else {
            tl::types::InputFile {
                id,
                parts: upload.parts,
                name: upload.source.picked.name.clone(),
                md5_checksum: format!("{:x}", upload.hash.clone().finalize()),
            }
            .into()
        };
        let media = match upload.photo {
            true => tl::types::InputMediaUploadedPhoto {
                spoiler: false,
                live_photo: false,
                file,
                stickers: None,
                ttl_seconds: None,
                video: None,
            }
            .into(),
            false => tl::types::InputMediaUploadedDocument {
                nosound_video: false,
                force_file: true,
                spoiler: false,
                file,
                thumb: None,
                mime_type: "application/octet-stream".into(),
                attributes: vec![
                    tl::types::DocumentAttributeFilename {
                        file_name: upload.source.picked.name.clone(),
                    }
                    .into(),
                ],
                stickers: None,
                video_cover: None,
                video_timestamp: None,
                ttl_seconds: None,
            }
            .into(),
        };
        let (peer, topic, reply) = (upload.peer, upload.topic, upload.reply);
        upload.phase = Phase::Sending;
        self.send_media(peer, topic, reply, media, Some(id), cx)
            .inspect_err(|_| self.abandon_upload(id))
    }
}

fn is_picture(picked: &methods::Picked) -> bool {
    let name = picked.name.to_ascii_lowercase();
    let picture = [".png", ".jpg", ".jpeg", ".webp"]
        .iter()
        .any(|kind| name.ends_with(kind));
    picture && picked.size <= BIG_FILE
}

pub(crate) struct Progress<'a> {
    pub(crate) id: i64,
    pub(crate) name: &'a str,
    pub(crate) sent: u64,
    pub(crate) total: u64,
    pub(crate) sending: bool,
}

impl Uploads {
    pub(crate) fn progress(&self, peer: Peer) -> impl Iterator<Item = Progress<'_>> {
        self.files.iter().filter_map(move |(&id, upload)| {
            if upload.peer != peer {
                return None;
            }
            let total = upload.source.picked.size;
            Some(Progress {
                id,
                name: &upload.source.picked.name,
                sent: (upload.part as u64 * PART).min(total),
                total,
                sending: matches!(upload.phase, Phase::Sending),
            })
        })
    }
}

impl Telegram {
    pub(crate) fn cancel_upload(&mut self, id: i64, cx: &mut Context<Self>) {
        let sending = self
            .uploads
            .files
            .get(&id)
            .is_some_and(|upload| matches!(upload.phase, Phase::Sending));
        if sending {
            return;
        }
        self.abandon_upload(id);
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
