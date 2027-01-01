//! The covers of the canvases in sight: each is asked of Canvas's own program, which takes that screen
//! alone out of the file, and is drawn by what draws the canvas itself.
use std::collections::BTreeMap;
use std::rc::Rc;

use canvas_contract::ask;
use view::design::wanted::Wanted;

use super::folders::Listed;
use crate::document::Document;
use crate::drawing::{Drawing, Pictures};
use crate::*;

const KEPT: usize = 60;

struct Cover {
    file: BlobId,
    shown: Option<Drawing>,
    asking: Option<Task<()>>,
    is_refused: bool,
    turn: u64,
}

/// What a card shows of its canvas.
pub enum Shows<'c> {
    Coming,
    Nothing,
    Screen(&'c Drawing),
}

#[derive(Default)]
pub struct Covers {
    held: BTreeMap<String, Cover>,
    turn: u64,
    wanted: Wanted<bool>,
}

impl Covers {
    pub fn of(&self, canvas: &Listed) -> Shows<'_> {
        match self
            .held
            .get(&canvas.path)
            .filter(|cover| cover.file == canvas.file)
        {
            None => Shows::Coming,
            Some(cover) => match &cover.shown {
                Some(shown) => Shows::Screen(shown),
                None if cover.asking.is_some() => Shows::Coming,
                None => Shows::Nothing,
            },
        }
    }

    fn lacks(&self, canvas: &Listed) -> bool {
        let held = self.held.get(&canvas.path);
        held.is_none_or(|cover| cover.file != canvas.file)
    }

    pub fn want(&self, in_sight: &[Rc<Listed>]) {
        let is_out = |path: &str| in_sight.iter().all(|canvas| canvas.path != path);
        let mut held = self.held.iter();
        let has_left = held.any(|(path, cover)| cover.asking.is_some() & is_out(path));
        if has_left | in_sight.iter().any(|canvas| self.lacks(canvas)) {
            self.wanted.note(|wanted| !std::mem::replace(wanted, true));
        }
    }

    /// Forgets those drawn so far, for them to be asked for and drawn anew.
    pub fn forget(&mut self) {
        self.held.retain(|_, cover| cover.asking.is_some());
    }

    pub fn leave(&mut self) {
        self.held.retain(|_, cover| cover.asking.is_none());
    }

    fn keep(&mut self, in_sight: &[Rc<Listed>]) {
        self.turn += 1;
        let now = self.turn;
        for canvas in in_sight {
            if let Some(cover) = self.held.get_mut(&canvas.path) {
                cover.turn = now;
            }
        }
        self.held
            .retain(|_, cover| (cover.turn == now) | cover.asking.is_none());
        let mut turns: Vec<u64> = self.held.values().map(|cover| cover.turn).collect();
        turns.sort_unstable_by(|one, other| other.cmp(one));
        if let Some(oldest) = turns.get(KEPT).copied() {
            self.held
                .retain(|_, cover| (cover.turn == now) | (cover.turn > oldest));
        }
    }

    fn came(
        &mut self,
        canvas: &Listed,
        answer: Result<Option<Vec<u8>>, Error>,
        sets_letters: bool,
    ) {
        let is_of_it = |cover: &&mut Cover| cover.file == canvas.file;
        let Some(cover) = self.held.get_mut(&canvas.path).filter(is_of_it) else {
            return;
        };
        cover.asking = None;
        match answer {
            Ok(file) => cover.shown = file.and_then(|file| drawn(&file, sets_letters)),
            Err(_) => cover.is_refused = true,
        }
    }
}

fn drawn(file: &[u8], sets_letters: bool) -> Option<Drawing> {
    let document = Document::read(file, &Document::default()).ok()?;
    let pictures = Rc::new(Pictures::of(&document.pictures, sets_letters));
    Drawing::of(&document, &document.cover()?, pictures)
}

impl Canvas {
    pub fn heeds_the_covers(&mut self, cx: &mut Context<Self>) {
        let wanted = self.shelf.covers.wanted.clone();
        let heeds = cx.heed(&wanted, |view: &mut Canvas, _, cx| view.reads_covers(cx));
        heeds.detach();
    }

    pub fn asks_refused_covers_again(&mut self, cx: &mut Context<Self>) {
        let held = &mut self.shelf.covers.held;
        let before = held.len();
        held.retain(|_, cover| !cover.is_refused);
        if held.len() != before {
            cx.notify();
        }
    }

    fn reads_covers(&mut self, cx: &mut Context<Self>) {
        if !self.path.is_empty() | cx.touch() {
            return self.shelf.covers.leave();
        }
        let in_sight = self.shelf.gallery.in_sight();
        self.shelf.covers.keep(&in_sight);
        for canvas in in_sight {
            if !self.shelf.covers.lacks(&canvas) {
                continue;
            }
            let asked = cx.host().query(ask::Cover {
                canvas: canvas.path.clone(),
                on: Some(canvas.file),
            });
            let asked_of = canvas.clone();
            let asking = cx.land(asked, move |view: &mut Canvas, answer, cx| {
                if let Err(refusal) = &answer {
                    cx.log_refused("a canvas's first screen", refusal);
                }
                let covers = &mut view.shelf.covers;
                covers.came(&asked_of, answer, view.sets_letters);
                cx.notify();
            });
            let covers = &mut self.shelf.covers;
            let cover = Cover {
                file: canvas.file,
                shown: None,
                asking: Some(asking),
                is_refused: false,
                turn: covers.turn,
            };
            covers.held.insert(canvas.path.clone(), cover);
        }
    }
}
