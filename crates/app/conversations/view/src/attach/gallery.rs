//! One open selection for one attachment or several, sent or still staged in a composer, as the
//! gallery they are seen in holds it, and handoff to the device viewer.
use crate::pressed_on::Holder;
use crate::{
    Conversation,
    attach::{
        Enlarged, FileKey, Opening, Picture, Place,
        files::{Files, Landed},
        key_of,
        line::Strip,
    },
    composer::{
        Target,
        attachments::{is_on_its_way, stands_as},
    },
};
use conversations_contract::message::Attachment;
use gallery_view::{Action, Pages};
use std::sync::Arc;
use view::prelude::*;

pub(crate) type Gallery = gallery_view::Gallery<Attached>;

pub(crate) fn pictured(
    on_the_device: Option<&Arc<Image>>,
    in_files: Option<&Picture>,
) -> Option<(view::Img, (u32, u32))> {
    let held = on_the_device.and_then(|photo| {
        let size = view::picture::picture_size(photo.bytes())?;
        Some((view::img(photo.clone()), size))
    });
    held.or_else(|| in_files.map(|kept| (blob_img(kept.blobs.clone()), kept.size)))
}

/// The files a gallery's pages show, and the photo of each that is still on this device.
pub struct Attached {
    pub(crate) files: Vec<Attachment>,
    photos: Vec<Option<Arc<Image>>>,
    held: view::Entity<Files>,
    line: Option<Strip>,
    /// The file that was last refused a place on this device, and why.
    pub(crate) unsaved: Option<(FileKey, String)>,
    _landed: Subscription,
}

impl Pages for Attached {
    fn name(&self, at: usize) -> &str {
        &self.files[at].name
    }

    fn picture(&self, at: usize) -> Option<(view::Img, (u32, u32))> {
        let kept = self.held.get().picture(&self.files[at]);
        pictured(self.photos[at].as_ref(), kept.as_ref())
    }

    fn chunks(&self, at: usize) -> Option<Option<Vec<[u8; 32]>>> {
        self.held.get().picture_blobs(&self.files[at])
    }
}

/// What a gallery opens: the files among those `from` names, each by which of them it is, and the one
/// seen first.
struct Opens {
    from: String,
    which: Vec<u64>,
    files: Vec<Attachment>,
    photos: Vec<Option<Arc<Image>>>,
    selected: usize,
    line: Option<Strip>,
}

impl Opens {
    fn gallery(self, held: &view::Entity<Files>, cx: &mut Context<Gallery>) -> Gallery {
        let landed = cx.subscribe(held, |gallery: &mut Gallery, _, _: &Landed, cx| {
            gallery.read_grounds(cx);
        });
        let reads_colours = held.get().host_shrinks_pictures;
        let pages = Attached {
            files: self.files,
            photos: self.photos,
            held: held.clone(),
            line: self.line,
            unsaved: None,
            _landed: landed,
        };
        Gallery::open(
            (self.from, self.which),
            pages,
            self.selected,
            reads_colours,
            cx,
        )
    }
}

pub(crate) fn seen(gallery: &Gallery) -> &Attachment {
    &gallery.pages.files[gallery.selected()]
}

pub(crate) fn landed(
    gallery: &mut Gallery,
    staged: &Attachment,
    landed: &Attachment,
    cx: &mut Context<Gallery>,
) {
    let mut files = gallery.pages.files.iter_mut();
    if let Some(file) = files.find(|file| *file == staged) {
        *file = landed.clone();
        gallery.read_grounds(cx);
        cx.notify();
    }
}

/// The picture seen whole: its file, and the place it opened from, which stands empty meanwhile.
#[derive(PartialEq)]
pub(crate) struct Up {
    at: gallery_view::Up,
    file: Attachment,
}

impl Up {
    pub(crate) fn place(&self) -> gallery_view::PicturePlace<'_> {
        self.at.place()
    }

    pub(crate) fn shows(&self, file: &Attachment) -> bool {
        self.file == *file
    }
}

impl Conversation {
    fn shows_whole(&self, files: &[Attachment], selected: usize, touch: bool) -> bool {
        let held = self.files();
        let drawn = |file: &Attachment| {
            let shown = held.shown(file);
            shown.is_some_and(|shown| shown.picture.is_some())
        };
        !touch || (held.host_shrinks_pictures && files.get(selected).is_some_and(drawn))
    }

    pub(crate) fn opens(&self, files: &[Attachment], selected: usize, touch: bool) -> bool {
        let is_up = !files.iter().any(is_on_its_way);
        let readable = || {
            files
                .get(selected)
                .is_some_and(|file| self.files().has_chunks(file))
        };
        is_up && (self.shows_whole(files, selected, touch) || readable())
    }

    /// Whether the device's viewer waits for the whole of `file`.
    pub(crate) fn is_opening(&self, file: &Attachment) -> bool {
        (self.opening.as_ref()).is_some_and(|opening| opening.key == key_of(file))
    }

    pub(crate) fn see(
        &mut self,
        (from, holder): (String, Option<Holder>),
        files: Vec<Attachment>,
        selected: usize,
        line: Option<Strip>,
        touch: bool,
        cx: &mut Context<Self>,
    ) {
        let video = files
            .get(selected)
            .filter(|file| touch && self.files().can_watch(file));
        if let Some((file, strip)) = video.zip(line.as_ref()) {
            let origin = strip.origin(selected);
            let starts = self.files().started_here(&key_of(file), &origin).is_none();
            self.files_held().update(cx, |held, cx| {
                held.press_video_in(&files, selected, Some((strip.pane, &origin)), cx)
            });
            if starts {
                self.slide_line(strip, &files, selected);
            }
            return;
        }
        match self.shows_whole(&files, selected, touch) {
            true if self.opens_over() => self.open_gallery(from, files, selected, line, cx),
            true => self.open_in_its_room(holder.map(|(_, seq)| seq), cx),
            false => self.preview_gallery(files, selected, cx),
        }
    }

    pub(crate) fn see_staged(&mut self, target: &Target, id: u64, cx: &mut Context<Self>) {
        let Some(staged) = self.staged_pictures(&target.key(), id) else {
            return;
        };
        let held = self.files_held().clone();
        let gallery = cx.new(|cx| staged.gallery(&held, cx));
        self.enlarge(Some(Enlarged::Gallery(gallery)));
        cx.notify();
    }

    fn staged_pictures(&self, key: &str, id: u64) -> Option<Opens> {
        let held = self.files();
        let shows = held.shows.unwrap_or_default();
        let draft = self.drafts.get(key)?;
        let staged: Vec<_> = (draft.attachments.iter())
            .filter(|file| !file.sent && file.is_picture(shows))
            .filter(|file| {
                let kept = file.read_as().and_then(|read| held.picture(read));
                pictured(file.photo.as_ref(), kept.as_ref()).is_some()
            })
            .collect();
        let selected = staged.iter().position(|file| file.id == id)?;
        Some(Opens {
            from: key.to_owned(),
            which: staged.iter().map(|file| file.id).collect(),
            files: staged.iter().map(|file| stands_as(key, file)).collect(),
            photos: staged.iter().map(|file| file.photo.clone()).collect(),
            selected,
            line: None,
        })
    }

    /// The file pressed and the pictures beside it, with its place among them, once it is known where its bytes are. The
    /// device's viewer takes whole files and opens only once it has them all, so a film beside the one pressed stays
    /// behind: a person would wait for it, and pay their connection for it.
    fn handed_on(&self, files: &[Attachment], selected: usize) -> Option<PreviewFiles> {
        let held = self.files();
        let (mut items, mut place) = (Vec::new(), None);
        for (at, file) in files.iter().enumerate() {
            let is_pressed = at == selected;
            let goes = is_pressed || held.picture(file).is_some();
            let Some(blobs) = goes.then(|| held.chunks(file)).flatten() else {
                continue;
            };
            if is_pressed {
                place = Some(items.len() as u32);
            }
            items.push(SaveFile {
                name: file.name.clone(),
                blobs,
            });
        }
        Some(PreviewFiles::new(items, place?))
    }

    pub(crate) fn preview_gallery(
        &mut self,
        files: Vec<Attachment>,
        selected: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(file) = files.get(selected) else {
            return;
        };
        if self.is_opening(file) {
            return;
        }
        let Some(handed) = self.handed_on(&files, selected) else {
            return;
        };
        let key = key_of(file);
        let ask = cx.host().ask::<FilePreview>(handed);
        let selected_key = key.clone();
        let task = cx.spawn(async move |this, cx| {
            let answer = ask.await;
            let _ = this.update(cx, |chat, cx| {
                let ours = chat
                    .opening
                    .as_ref()
                    .is_some_and(|opening| opening.key == selected_key);
                if !ours {
                    return;
                }
                chat.opening = None;
                if let Err(refusal) = answer {
                    chat.notice = match view::host::needs_press(&refusal) {
                        true => crate::words::OPEN_TO_TRY_AGAIN.to_owned(),
                        false => view::design::sentence(&refusal),
                    };
                }
                cx.notify();
            });
        });
        self.opening = Some(Opening {
            key,
            at: self.spot(),
            _asked: task,
        });
        cx.notify();
    }

    pub(crate) fn picture_up(&self) -> Option<&Up> {
        self.up.as_ref()
    }

    pub(crate) fn settle_picture_up(&mut self) -> bool {
        let up = self.seen_whole();
        let moved = self.up != up;
        self.up = up;
        moved
    }

    fn seen_whole(&self) -> Option<Up> {
        let Some(Enlarged::Gallery(gallery)) = &self.enlarged else {
            return None;
        };
        let gallery = gallery.get();
        Some(Up {
            at: gallery.up()?,
            file: seen(&gallery).clone(),
        })
    }

    pub(crate) fn open_gallery(
        &mut self,
        from: String,
        files: Vec<Attachment>,
        selected: usize,
        line: Option<Strip>,
        cx: &mut Context<Self>,
    ) {
        let Some(file) = files.get(selected).cloned() else {
            return;
        };
        self.show_pages(from, files, selected, line, cx);
        self.files_held().update(cx, |files, cx| {
            if files.plays_video(&file) {
                files.press_video(&file, None, cx);
            }
        });
    }

    pub(crate) fn enlarge_video(
        &mut self,
        from: String,
        files: Vec<Attachment>,
        selected: usize,
        line: Option<Strip>,
        cx: &mut Context<Self>,
    ) {
        let Some(file) = files.get(selected) else {
            return;
        };
        let origin = line
            .as_ref()
            .map(|line| line.origin(selected))
            .unwrap_or_else(|| from.clone());
        let held = self.files_held().clone();
        let here = held.get().started_here(&key_of(file), &origin).is_some();
        if !here {
            return;
        }
        self.show_pages(from, files, selected, line, cx);
        held.update(cx, |files, cx| {
            if let Some(watching) = &mut files.watching {
                watching.tap = None;
                watching.at = Place::Gallery;
                cx.notify();
            }
        });
    }

    fn show_pages(
        &mut self,
        from: String,
        files: Vec<Attachment>,
        selected: usize,
        line: Option<Strip>,
        cx: &mut Context<Self>,
    ) {
        let held = self.files_held().clone();
        let opens = Opens {
            from,
            which: (0..).take(files.len()).collect(),
            photos: vec![None; files.len()],
            files,
            selected,
            line,
        };
        let gallery = cx.new(|cx| opens.gallery(&held, cx));
        self.enlarge(Some(Enlarged::Gallery(gallery)));
        cx.notify();
    }

    pub(crate) fn picture_action(&mut self, action: Action, cx: &mut Context<Self>) {
        let Some(Enlarged::Gallery(gallery)) = &self.enlarged else {
            return;
        };
        let stepped = gallery.update(cx, |gallery, cx| gallery.act(action, cx));
        if stepped {
            self.leave_gallery_video();
            let gallery = gallery.get();
            if let Some(line) = &gallery.pages.line {
                self.slide_line(line, &gallery.pages.files, gallery.selected());
            }
            cx.notify();
        }
        if self.settle_picture_up() {
            cx.notify();
        }
    }
}
