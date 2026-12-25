//! A page in the parts its unsent record stands on (`view::unsent::Parts`): the blocks as heard, a
//! few dozen to a piece, so an edit that lands moves one or two, and the edits not heard land yet.
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use borsh::BorshSerialize;
use pages_contract::{BlockEdit, BlockId, TITLE};
use view::methods::{decode, encode};
use view::unsent::{Part, Parts};

use crate::sync::{Node, Sync, Tree};

/// The blocks a piece is cut to, about what a screen shows; one that grew to twice as many is cut
/// again.
const PIECE: usize = 32;

/// What the names of the parts that hold blocks begin with, the least id each may hold after it.
const HEARD: &str = "heard-";

/// The parts that hold the edits not heard land yet, as `Sync::undone` orders them.
const UNDONE: [&str; 3] = ["flown", "acts", "typed"];

type Blocks = Vec<(BlockId, Rc<Node>)>;

type Edits = Vec<BlockEdit>;

/// What a part was made of, and the part.
type Made<Of> = (Rc<Of>, Part);

#[derive(Default)]
pub(crate) struct Pieces {
    heard: Weak<Tree>,
    blocks: BTreeMap<BlockId, Made<Blocks>>,
    undone: [Option<Made<Edits>>; 3],
}

fn made<Of: BorshSerialize + 'static>(of: &Rc<Of>) -> Made<Of> {
    let words = Rc::clone(of);
    (Rc::clone(of), Part::of(move || encode(&*words)))
}

fn is_same(held: &Blocks, now: &[(BlockId, Rc<Node>)]) -> bool {
    let mut pairs = held.iter().zip(now);
    let are_same = pairs.all(|((was, held), (id, now))| (was == id) & Rc::ptr_eq(held, now));
    (held.len() == now.len()) & are_same
}

impl Pieces {
    /// The parts `sync` stands on, each the one it was for as long as nothing in it moved.
    pub(crate) fn settled(&mut self, sync: &Sync) -> Parts {
        let is_as_heard = |heard: Rc<Tree>| Rc::ptr_eq(&heard, &sync.heard);
        if !self.heard.upgrade().is_some_and(is_as_heard) {
            self.heard = Rc::downgrade(&sync.heard);
            self.cut(&sync.heard);
        }
        for (held, now) in self.undone.iter_mut().zip(sync.undone()) {
            let same = held.take().zip(now);
            let same = same.filter(|((edits, _), now)| Rc::ptr_eq(edits, now));
            *held = same.map(|(held, _)| held).or_else(|| now.map(made));
        }
        self.parts()
    }

    /// The parts as they last settled.
    pub(crate) fn parts(&self) -> Parts {
        let blocks = (self.blocks.iter())
            .map(|(least, (_, part))| (format!("{HEARD}{least:x}"), part.clone()));
        let undone = UNDONE.iter().zip(&self.undone).filter_map(|(name, made)| {
            let (_, part) = made.as_ref()?;
            Some(((*name).to_owned(), part.clone()))
        });
        blocks.chain(undone).collect()
    }

    fn cut(&mut self, heard: &Tree) {
        let mut was = std::mem::take(&mut self.blocks);
        let mut cuts = was.keys().copied().peekable();
        let mut runs: Vec<(BlockId, Blocks)> = vec![(TITLE, Blocks::new())];
        for (id, node) in heard.nodes() {
            while let Some(least) = cuts.next_if(|least| least <= id) {
                runs.push((least, Blocks::new()));
            }
            if let Some((_, blocks)) = runs.last_mut() {
                blocks.push((*id, Rc::clone(node)));
            }
        }
        for (least, blocks) in runs.into_iter().filter(|(_, blocks)| !blocks.is_empty()) {
            let is_grown = blocks.len() > 2 * PIECE;
            let size = if is_grown { PIECE } else { blocks.len() };
            for (at, piece) in blocks.chunks(size).enumerate() {
                let first = piece.first().filter(|_| at > 0);
                let least = first.map_or(least, |(id, _)| *id);
                let held = was.remove(&least).filter(|(held, _)| is_same(held, piece));
                let piece = held.unwrap_or_else(|| made(&Rc::new(piece.to_vec())));
                self.blocks.insert(least, piece);
            }
        }
    }
}

/// The page as heard and the edits not heard land, as a record's parts say them.
pub(crate) fn read(parts: &BTreeMap<String, Vec<u8>>) -> Option<(Tree, [Edits; 3])> {
    let mut heard: Vec<(BlockId, Node)> = Vec::new();
    let mut undone: [Edits; 3] = Default::default();
    for (name, words) in parts {
        if name.starts_with(HEARD) {
            heard.extend(decode::<Vec<(BlockId, Node)>>(words).ok()?);
            continue;
        }
        let at = UNDONE.iter().position(|undone| undone == name)?;
        undone[at] = decode(words).ok()?;
    }
    Some((heard.into_iter().collect(), undone))
}
