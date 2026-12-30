//! A gallery of pictures alone, as a part of the view that opened it: it keeps them as they were then,
//! saves the one seen, and tells the view once it is closed.
use std::collections::BTreeSet;

use abi::BlobId;
use view::pictures::blob_get_id;
use view::prelude::*;
use view::{Img, ModalOverlay};

use crate::gallery::{Action, Gallery, Pages};
use crate::place::Up;
use crate::ui::{Around, Saving, Viewing, over, whole};

/// A picture's file: what it is called, the chunks its bytes are in and the picture's size.
#[derive(Clone, Debug, PartialEq)]
pub struct Still {
    pub name: String,
    pub chunks: Vec<BlobId>,
    pub size: (u32, u32),
}

impl Still {
    pub fn drawn(&self) -> Img {
        blob_img(self.chunks.iter().map(blob_get_id).collect::<Vec<_>>())
    }

    fn digests(&self) -> Option<Vec<[u8; 32]>> {
        let digest = |chunk: &BlobId| match chunk {
            BlobId::Sha256(digest) => Some(*digest),
            BlobId::Sha1(_) => None,
        };
        self.chunks.iter().map(digest).collect()
    }
}

impl Pages for Vec<Still> {
    fn name(&self, at: usize) -> &str {
        &self[at].name
    }

    fn picture(&self, at: usize) -> Option<(Img, (u32, u32))> {
        let still = &self[at];
        Some((still.drawn(), still.size))
    }

    fn chunks(&self, at: usize) -> Option<Option<Vec<[u8; 32]>>> {
        Some(self[at].digests())
    }
}

pub struct Pictures {
    gallery: Entity<Gallery<Vec<Still>>>,
    saving: BTreeSet<usize>,
    saved: design::Answers,
    unsaved: Option<(usize, String)>,
}

/// The reader closed the pictures.
pub struct Closed;

impl EventEmitter<Closed> for Pictures {}

fn control(at: usize) -> String {
    format!("gallery/save/{at}")
}

impl Pictures {
    pub fn open(
        (from, which): (String, Vec<u64>),
        pictures: Vec<Still>,
        selected: usize,
        reads_colours: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let gallery =
            cx.new(|cx| Gallery::open((from, which), pictures, selected, reads_colours, cx));
        Self {
            gallery,
            saving: BTreeSet::new(),
            saved: design::Answers::default(),
            unsaved: None,
        }
    }

    fn stand(&self) -> (String, Around) {
        let (name, reads_colours) =
            (self.gallery).tells(|seen| (seen.name().to_owned(), seen.reads_colours()));
        (name, Around::a_gallery(reads_colours))
    }

    pub fn up(&self) -> Option<Up> {
        self.gallery.tells(|gallery| gallery.up())
    }
}

pub fn pictures_over(
    id: &'static str,
    base: impl IntoElement,
    pictures: Option<Entity<Pictures>>,
) -> ModalOverlay {
    let stand = pictures.as_ref().map(|pictures| pictures.get().stand());
    let stand = stand.unwrap_or_else(|| (String::new(), Around::dim()));
    let held = pictures.clone();
    let closes = move |_: &(), _: &mut Window, app: &mut App| {
        if let Some(pictures) = &held {
            pictures.update(app, |pictures, cx| pictures.close(cx));
        }
    };
    over(id, stand, base, pictures).on_dismiss(closes)
}

impl Viewing for Pictures {
    type Pages = Vec<Still>;

    fn act(&mut self, action: Action, cx: &mut Context<Self>) {
        self.gallery
            .update(cx, |gallery, cx| gallery.act(action, cx));
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        cx.emit(Closed);
    }

    fn gallery(&self) -> Option<Entity<Gallery<Self::Pages>>> {
        Some(self.gallery.clone())
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let (at, file) = {
            let gallery = self.gallery.get();
            let still = &gallery.pages[gallery.selected()];
            let blobs = still.digests();
            let file = blobs.map(|blobs| SaveFile {
                name: still.name.clone(),
                blobs,
            });
            (gallery.selected(), file)
        };
        let Some(file) = file else {
            return;
        };
        if !self.saving.insert(at) {
            return;
        }
        self.unsaved = None;
        let asked = cx.host().ask::<FileSave>(file);
        let answered = cx.land(asked, move |pictures, answer, cx| {
            pictures.saving.remove(&at);
            match answer {
                Ok(true) => pictures.saved.give(control(at), cx),
                Ok(false) => {}
                Err(refusal) => pictures.unsaved = Some((at, design::sentence(&refusal))),
            }
            cx.notify();
        });
        answered.detach();
        cx.notify();
    }

    fn saving(&self, gallery: &Gallery<Self::Pages>, cx: &App) -> Saving {
        let at = gallery.selected();
        let refused = self.unsaved.as_ref().filter(|(picture, _)| *picture == at);
        Saving {
            is_held: gallery.pages[at].digests().is_some(),
            is_under_way: self.saving.contains(&at),
            saved: self.saved.of(&control(at), cx),
            refused: refused.map(|(_, why)| why.clone()),
        }
    }
}

impl Render for Pictures {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let gallery = self.gallery.clone();
        let drawn = whole(&*self, &gallery.get(), cx, &theme, &window.ladder());
        drawn.on_back(cx.listener(|pictures, _: &BackEvent, _, cx| pictures.close(cx)))
    }
}
