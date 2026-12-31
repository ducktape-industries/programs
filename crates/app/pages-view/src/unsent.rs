//! Each page's edits until the program has answered for them, whether the page is open or was left: one
//! edit out at a time, what was typed after it next, what nobody's account typed once one is here, a
//! refusal said wherever the reader is by then, and what is unsent carried into the next instance.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use borsh::{BorshDeserialize, BorshSerialize};
use pages_contract::{BlockEdit, Event, PageId, Since};
use program::code::UNAUTHORIZED;
use view::AskAgain;
use view::methods::{Call, ChainHeads, Held, HeldEnd, OpHeld, Submitted};
use view::prelude::*;

use crate::blocks::{self, InHand};
use crate::doc::Doc;
use crate::open_page::OpenPage;
use crate::store;
use crate::sync::{Fate, Sync, Teller, Tree};
use crate::{Pages, words};

/// How a page stands against the program: all landed, edited, an edit in flight, refused, lost.
#[derive(Clone, Debug, Default, PartialEq, BorshSerialize, BorshDeserialize)]
pub(crate) enum Saving {
    #[default]
    Saved,
    Edited,
    Sending,
    Refused(String),
    Lost(Loss),
}

/// What the view found, with no word of the program's, about an edit that was not saved.
#[derive(Clone, Copy, Debug, PartialEq, BorshSerialize, BorshDeserialize)]
pub(crate) enum Loss {
    NeverLanded,
    MayHaveLanded,
    PageGone,
}

impl Loss {
    fn words(self) -> Words {
        match self {
            Loss::NeverLanded => words::NEVER_LANDED,
            Loss::MayHaveLanded => words::MAY_HAVE_LANDED,
            Loss::PageGone => words::GONE,
        }
    }
}

impl Saving {
    pub(crate) fn said(&self) -> &str {
        match self {
            Saving::Saved => words::SAVED.said(),
            Saving::Edited => words::EDITED.said(),
            Saving::Sending => words::SAVING.said(),
            Saving::Refused(why) => why,
            Saving::Lost(loss) => loss.words().said(),
        }
    }

    pub(crate) fn why_not(&self) -> Option<&str> {
        match self {
            Saving::Saved | Saving::Edited | Saving::Sending => None,
            Saving::Refused(_) | Saving::Lost(_) => Some(self.said()),
        }
    }
}

/// What a read of the page's feed was begun to tell: whether the edit in flight, by its tag, ever
/// landed, and whether the page moved past the one refused.
#[derive(Clone, Copy)]
struct Asked {
    decides: Option<u64>,
    judges: bool,
}

/// The row of a page held, on the node, and whether it last said that the page is gone.
pub(crate) struct PageRow {
    is_gone: bool,
    _row: view::Standing,
}

/// Whose page it is: the account that writes in it, and the page.
pub(crate) type Key = (Option<u64>, PageId);

/// The pages that left the screen before the program answered for all that was typed in them.
pub(crate) type Left = BTreeMap<Key, Doc>;

/// An unsent page as the view's next instance takes it over.
#[derive(BorshSerialize, BorshDeserialize)]
pub(crate) struct Kept {
    by: Option<u64>,
    page: pages_contract::Page,
    next: u64,
    saving: Saving,
    stale: bool,
    sync: Sync,
    shown: Tree,
}

impl Kept {
    pub(crate) fn of(doc: &Doc) -> Option<Kept> {
        doc.is_unsent().then(|| {
            let mut sync = doc.sync.clone();
            sync.shadow = Tree::default();
            let shown = Tree::shown(&blocks::wanted(&doc.rows));
            Kept::as_said(doc, sync, shown)
        })
    }

    /// The page with none of what its record's parts hold: no block, and no edit in flight.
    pub(crate) fn bare(doc: &Doc) -> Kept {
        Kept::as_said(doc, doc.sync.bare(), Tree::default())
    }

    fn as_said(doc: &Doc, sync: Sync, shown: Tree) -> Kept {
        Kept {
            by: doc.by,
            page: doc.page.clone(),
            next: doc.next,
            saving: doc.saving.clone(),
            stale: doc.stale,
            sync,
            shown,
        }
    }

    /// A page said bare, on what its parts hold and with `since`, what was typed after those.
    pub(crate) fn doc_on(
        mut self,
        (heard, undone): (Tree, [Vec<BlockEdit>; 3]),
        since: &[BlockEdit],
    ) -> Doc {
        let [flown, acts, typed] = undone;
        self.sync.heard = Rc::new(heard);
        if let Some(flight) = &mut self.sync.flight {
            flight.edits = Rc::new(flown);
        }
        self.shown = self.sync.replayed();
        for edit in acts.iter().chain(&typed).chain(since) {
            self.shown.edit(edit);
        }
        self.doc(acts)
    }

    /// The page with what was cut and joined in it and not sent.
    pub(crate) fn doc(self, acts: Vec<BlockEdit>) -> Doc {
        let mut sync = self.sync;
        if let Some(flight) = &mut sync.flight {
            flight.teller = match flight.teller {
                Teller::Submit | Teller::Outbox | Teller::Feed => Teller::Outbox,
                told => told,
            };
        }
        sync.take_up(acts);
        let flying = sync.flight.is_some();
        let mut doc = Doc::showing(self.page, &self.shown, sync, self.next);
        doc.by = self.by;
        doc.saving = self.saving;
        doc.stale = self.stale & flying;
        doc
    }
}

pub(crate) mod kept_open {
    use serde::{Deserializer, Serializer};

    use super::{Doc, Kept};

    pub(crate) fn serialize<S: Serializer>(doc: &Option<Doc>, s: S) -> Result<S::Ok, S::Error> {
        let doc = doc.as_ref().filter(|doc| !doc.is_recorded);
        view::borsh_bytes::serialize(&doc.and_then(Kept::of), s)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Doc>, D::Error> {
        let kept: Option<Kept> = view::borsh_bytes::deserialize(d)?;
        Ok(kept.map(|kept| kept.doc(Vec::new())))
    }
}

pub(crate) mod kept_left {
    use serde::{Deserializer, Serializer};

    use super::{Kept, Left};

    pub(crate) fn serialize<S: Serializer>(left: &Left, s: S) -> Result<S::Ok, S::Error> {
        let left = left.values().filter(|doc| !doc.is_recorded);
        let kept: Vec<Kept> = left.filter_map(Kept::of).collect();
        view::borsh_bytes::serialize(&kept, s)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Left, D::Error> {
        let kept: Vec<Kept> = view::borsh_bytes::deserialize(d)?;
        let docs = kept.into_iter().map(|kept| kept.doc(Vec::new()));
        Ok(docs.map(|doc| (doc.key(), doc)).collect())
    }
}

impl Pages {
    pub(crate) fn held(&mut self, key: Key) -> Option<&mut Doc> {
        match self.doc.as_mut().filter(|doc| doc.key() == key) {
            Some(open) => Some(open),
            None => self.left.get_mut(&key),
        }
    }

    fn is_ours(&self, key: Key) -> bool {
        key.0.is_none() | (key.0 == self.me)
    }

    pub(crate) fn is_open(&self, key: Key) -> bool {
        self.doc.as_ref().is_some_and(|doc| doc.key() == key)
    }

    pub(crate) fn in_hand(&self, key: Key) -> InHand {
        match self.is_open(key) {
            true => self.open_page.focus.in_hand(self.host_takes_in),
            false => InHand::default(),
        }
    }

    /// Looks at every page with something unsent that was laid otherwise since it was looked at.
    pub(crate) fn look_over(&mut self) {
        let docs = self.doc.iter_mut().chain(self.left.values_mut());
        for doc in docs.filter(|doc| doc.is_unsent()) {
            doc.look();
        }
    }

    fn held_keys(&self) -> Vec<Key> {
        let open = self.doc.as_ref().map(Doc::key);
        open.into_iter().chain(self.left.keys().copied()).collect()
    }

    pub(crate) fn open_key(&self) -> Option<Key> {
        self.doc.as_ref().map(Doc::key)
    }

    pub(crate) fn edited(&mut self, cx: &mut Context<Self>) {
        self.open_page.folding = None;
        if let Some(key) = self.open_key() {
            self.edited_on(key, cx);
        }
    }

    pub(crate) fn edited_on(&mut self, key: Key, cx: &mut Context<Self>) {
        if let Some(doc) = self.held(key) {
            doc.count_on();
            doc.saving = Saving::Edited;
        }
        self.notes_the_step_on(key);
        self.save_page(key, cx);
    }

    pub(crate) fn save(&mut self, cx: &mut Context<Self>) {
        if let Some(key) = self.open_key() {
            self.save_page(key, cx);
        }
    }

    pub(crate) fn save_page(&mut self, key: Key, cx: &mut Context<Self>) {
        let seated = self.is_ours(key) & self.nobody().is_none();
        let Some(doc) = self.held(key) else { return };
        let unheard = doc.sync.is_unheard();
        let next = doc.next_edit(seated);
        cx.notify();
        let Some((tag, edits)) = next else {
            self.let_go(key, cx);
            if unheard {
                self.ask_again(key, cx);
            }
            return;
        };
        let makes = self.makes(key);
        let send = store::edit(cx.host(), key.1, tag, edits, makes);
        cx.land(send, move |view, answer, cx| {
            view.answered(key, tag, answer, cx)
        })
        .detach();
    }

    fn let_go(&mut self, key: Key, cx: &mut Context<Self>) {
        let answered = (self.left.get(&key)).is_some_and(|doc| doc.saving == Saving::Saved);
        if answered & !self.uploads.go_to(key) {
            self.left.remove(&key);
        }
        self.stand_pages(cx);
    }

    pub(crate) fn put_by(&mut self, cx: &mut Context<Self>) {
        self.save(cx);
        self.open_page = OpenPage::default();
        let Some(doc) = self.doc.take() else { return };
        self.toggles.insert(doc.page.id, doc.unfolded());
        self.uploads.left(doc.key());
        self.left.insert(doc.key(), doc);
        self.drop_saved(cx);
    }

    /// Lets go of the pages left that wait for nothing: no answer, and no picture on its way there.
    pub(crate) fn drop_saved(&mut self, cx: &mut Context<Self>) {
        let uploads = &self.uploads;
        self.left
            .retain(|key, doc| (doc.saving != Saving::Saved) | uploads.go_to(*key));
        self.stand_pages(cx);
    }

    pub(crate) fn take_left(&mut self, page: PageId) -> Option<Doc> {
        let mut doc = self.left.remove(&(self.me, page))?;
        doc.reseed();
        Some(doc)
    }

    pub(crate) fn forget(&mut self, page: PageId) {
        self.left.retain(|key, _| key.1 != page);
        self.doc.take_if(|doc| doc.page.id == page);
    }

    fn answered(
        &mut self,
        key: Key,
        tag: u64,
        answer: Result<Submitted, Error>,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = self.held(key) else { return };
        let Some(flight) = doc.sync.flight.as_mut().filter(|flight| flight.tag == tag) else {
            return;
        };
        cx.notify();
        let refused = match answer {
            Ok(Submitted::Applied { .. }) => {
                flight.teller = Teller::Landed;
                None
            }
            Ok(Submitted::InDoubt { until, .. }) => {
                flight.teller = Teller::Doubt { until };
                None
            }
            Ok(Submitted::Refused { refusal, .. }) | Err(refusal) => Some(refusal),
        };
        if let Some(refusal) = &refused {
            doc.hold_back(design::sentence(refusal));
        }
        match doc.stale {
            true => self.read_again(key, cx),
            false => self.read_on(key, cx),
        }
        self.follow_heads(cx);
    }

    fn waiting_for_a_block(&self) -> bool {
        self.doc
            .iter()
            .chain(self.left.values())
            .any(|doc| doc.sync.is_ended_by_a_block())
    }

    pub(crate) fn follow_heads(&mut self, cx: &mut Context<Self>) {
        let needs_heads = self.open_page.days.has_days() || self.waiting_for_a_block();
        match (needs_heads, &self.heads) {
            (true, Some(_)) => {}
            (true, None) => {
                let heads = cx.follow_then::<ChainHeads>(
                    (),
                    |view, head, cx| match head {
                        Ok(head) => {
                            cx.time_is(head.time);
                            if view.waiting_for_a_block() {
                                view.block_landed(head.height, cx);
                            }
                        }
                        Err(refusal) => cx.log_refused("the chain's heads", &refusal),
                    },
                    |view, _, _| view.heads = None,
                );
                self.heads = Some(heads);
            }
            (false, _) => self.heads = None,
        }
    }

    fn block_landed(&mut self, height: u64, cx: &mut Context<Self>) {
        for key in self.held_keys() {
            let told = self.held(key).and_then(|doc| doc.sync.block_landed(height));
            if let Some(teller) = told {
                self.ask_the_feed(key, teller, cx);
            }
        }
        self.follow_heads(cx);
    }

    fn ask_the_feed(&mut self, key: Key, teller: Teller, cx: &mut Context<Self>) {
        let Some(doc) = self.held(key) else { return };
        doc.sync.told(teller);
        cx.notify();
        self.read_the_end(key, cx);
    }

    fn ask_again(&mut self, key: Key, cx: &mut Context<Self>) {
        let lapsed = (self.held(key)).is_some_and(|doc| doc.sync.told_by(Teller::Lapsed));
        match lapsed {
            true => self.ask_the_feed(key, Teller::Feed, cx),
            false => self.read_the_end(key, cx),
        }
    }

    fn read_the_end(&mut self, key: Key, cx: &mut Context<Self>) {
        let Some(doc) = self.held(key) else { return };
        doc.sync.set_unheard(false);
        let stale = std::mem::take(&mut doc.stale);
        match stale {
            true => self.read_again(key, cx),
            false => self.read_on(key, cx),
        }
    }

    fn say_refused(&mut self, key: Key) {
        let elsewhere = self.is_ours(key) & !self.is_open(key);
        let left = self.left.get(&key).filter(|_| elsewhere);
        if left.is_some_and(|doc| doc.saving.why_not().is_some()) {
            self.says_unsaved = Some(key);
        }
    }

    /// The page left with words that were not saved, said for as long as they are not and it is not
    /// open: nothing else on screen tells of them.
    pub(crate) fn left_unsaved(&self) -> Option<String> {
        let key = self.says_unsaved.filter(|key| self.is_ours(*key))?;
        let doc = self.left.get(&key)?;
        let why = doc.saving.why_not()?;
        Some(words::left_unsaved(&doc.called(), why))
    }

    /// Reads what the page's feed tells since. A page to be read whole takes nothing of it, neither
    /// from one asked before that was known: it may hold the rest of a change that could not be laid.
    fn read_on(&mut self, key: Key, cx: &mut Context<Self>) {
        let Some(doc) = self.held(key).filter(|doc| !doc.stale) else {
            return;
        };
        let asked = Asked {
            decides: doc.sync.flown().filter(|_| doc.sync.feed_tells()),
            judges: doc.held_back.is_some(),
        };
        let read = store::since(cx.host(), key.1, doc.sync.seq);
        cx.land(read, move |view, since, cx| {
            if view.held(key).is_some_and(|doc| doc.stale) {
                return;
            }
            match since {
                Ok(Since::Events { events, more }) => view.heard(key, events, more, asked, cx),
                Ok(Since::Behind { .. }) => view.read_again(key, cx),
                Err(refusal) => view.unheard(key, &refusal, cx),
            }
        })
        .detach();
    }

    fn unheard(&mut self, key: Key, refusal: &Error, cx: &mut Context<Self>) {
        cx.log_refused("the page's edits", refusal);
        if view::host::unanswered(refusal) {
            return self.ask_once_answered(key, cx);
        }
        let Some(doc) = self.held(key) else { return };
        let waits = doc.sync.is_over();
        let was_refused = doc.held_back.take();
        let is_to_be_said = waits | was_refused.is_some();
        if waits {
            doc.unheard(Saving::Refused(design::sentence(refusal)));
        }
        if let Some(why) = was_refused {
            doc.refused(Saving::Refused(why));
        }
        if is_to_be_said {
            cx.notify();
            self.say_refused(key);
        }
    }

    /// No node said how the page now is, so nothing of it is decided: what is typed in it waits as it
    /// did, and the page is read once a node answers. Its row, which has not moved since, tells nothing
    /// twice.
    fn ask_once_answered(&mut self, key: Key, cx: &mut Context<Self>) {
        self.unanswered.insert(key);
        if self.asks_again.is_some() {
            return;
        }
        let mut again = AskAgain::new(cx.host());
        self.asks_again = Some(cx.spawn(async move |this, cx| {
            while again.due().await {
                let asked = this.update(cx, Self::ask_what_was_unanswered);
                if !asked.unwrap_or_default() {
                    break;
                }
            }
            let _ = this.update(cx, |view, _| view.asks_again = None);
        }));
    }

    fn ask_what_was_unanswered(&mut self, cx: &mut Context<Self>) -> bool {
        let unanswered = std::mem::take(&mut self.unanswered);
        for key in &unanswered {
            self.read_the_end(*key, cx);
        }
        !unanswered.is_empty()
    }

    fn heard(
        &mut self,
        key: Key,
        events: Vec<Event>,
        more: bool,
        Asked { decides, judges }: Asked,
        cx: &mut Context<Self>,
    ) {
        let open = self.is_open(key);
        let mut in_hand = self.in_hand(key);
        let writer = key.0.or(self.me);
        let Some(doc) = self.held(key) else { return };
        cx.notify();
        let flew = doc.sync.flown();
        let had = doc.sync.seq;
        let mut drawn = Vec::new();
        let mut gap = false;
        let mut ticks = Vec::new();
        for event in &events {
            if event.seq <= doc.sync.seq {
                continue;
            }
            let told = doc.ticks_in(event);
            let heard = match event.seq == doc.sync.seq + 1 {
                true => doc.hear(event, writer, in_hand),
                false => Err(crate::sync::Gap),
            };
            let stands = |(id, is_done): &(u64, bool)| {
                doc.row(*id)
                    .is_some_and(|row| row.block.checked == *is_done)
            };
            ticks.extend(told.into_iter().filter(stands));
            match heard {
                Ok(heard) => {
                    in_hand.follow(&heard);
                    drawn.push(heard);
                }
                Err(crate::sync::Gap) => {
                    gap = true;
                    break;
                }
            }
        }
        let landed = flew.is_some() & (doc.sync.flown() != flew);
        if landed {
            doc.saving = Saving::Edited;
        }
        let read_whole = !gap & !more;
        let asked_of = decides.is_some() & (doc.sync.flown() == decides);
        let never_landed = read_whole & asked_of;
        let lapsed = never_landed & doc.sync.told_by(Teller::Lapsed);
        let never = Saving::Lost(Loss::NeverLanded);
        let news = lapsed & (doc.saving != never);
        if news {
            doc.unheard(never);
        }
        let unknown_to_all = never_landed & !lapsed;
        if unknown_to_all {
            doc.sync.lost();
        }
        let refused_for_good = read_whole & judges && doc.let_go_of_held_back();
        let flying = doc.sync.flight.is_some();
        let refused = doc.saving.why_not().is_some();
        let landed = had + 1..=doc.sync.seq;
        if open {
            drawn.into_iter().for_each(|drawn| self.shows(drawn));
            self.tell_edits(events.iter().filter(|event| landed.contains(&event.seq)));
            for (id, is_done) in ticks {
                self.shows_tick(id, is_done);
            }
        }
        if gap {
            return self.read_again(key, cx);
        }
        self.made(key, cx);
        if more {
            self.read_on(key, cx);
        }
        if news | refused_for_good {
            self.say_refused(key);
        }
        let sends_next = !flying & !refused;
        if sends_next {
            self.save_page(key, cx);
        }
    }

    fn read_again(&mut self, key: Key, cx: &mut Context<Self>) {
        let Some(doc) = self.held(key) else { return };
        cx.notify();
        doc.stale = true;
        let tells = doc.sync.flight.is_none() | doc.sync.is_judged_by_the_page();
        if tells {
            self.reread(key, cx);
        }
    }

    fn reread(&mut self, key: Key, cx: &mut Context<Self>) {
        let landed = self.held(key).and_then(|doc| doc.sync.flown());
        let read = store::open(cx.host(), key.1);
        cx.land(read, move |view, read, cx| {
            if let Err(refusal) = &read
                && view::host::unanswered(refusal)
            {
                cx.log_refused("the page read whole", refusal);
                return view.ask_once_answered(key, cx);
            }
            let Some(doc) = view.held(key) else { return };
            cx.notify();
            doc.stale = false;
            let refusal = match read {
                Ok(Some((row, sync))) => return view.reread_landed(key, landed, row, sync, cx),
                Ok(None) => return view.page_lost(key, Saving::Lost(Loss::PageGone), cx),
                Err(refusal) => design::sentence(&refusal),
            };
            let unsent = doc.saving != Saving::Saved;
            let in_flight = doc.sync.flight.is_some();
            match (unsent, in_flight) {
                (true, true) => {
                    doc.unheard(Saving::Refused(refusal.clone()));
                    doc.stale = true;
                }
                (true, false) => {
                    let why = doc.held_back.take();
                    doc.refused(Saving::Refused(why.unwrap_or_else(|| refusal.clone())));
                }
                (false, _) => {}
            }
            match view.is_open(key) {
                true => view.says_of_the_page(refusal),
                false => view.say_refused(key),
            }
        })
        .detach();
    }

    fn reread_landed(
        &mut self,
        key: Key,
        landed: Option<u64>,
        row: pages_contract::Page,
        sync: Sync,
        cx: &mut Context<Self>,
    ) {
        let open = self.is_open(key);
        let in_hand = self.in_hand(key);
        let Some(doc) = self.held(key) else { return };
        let sent_since = doc.sync.flight.is_some() & (doc.sync.flown() != landed);
        if sent_since {
            return self.read_again(key, cx);
        }
        if row.seq < doc.sync.seq {
            return self.read_on(key, cx);
        }
        let fate = doc.sync.fate(&sync.heard);
        let waits = doc.sync.may_land() & (fate != Some(Fate::Landed));
        if waits {
            doc.stale = true;
            return;
        }
        if matches!(fate, Some(Fate::Never | Fate::Unknown)) {
            doc.sync.lost();
        }
        let drawn = doc.reread(row, sync, in_hand);
        let is_unknown = fate == Some(Fate::Unknown);
        if is_unknown {
            doc.refused(Saving::Lost(Loss::MayHaveLanded));
        }
        let is_said = is_unknown | doc.let_go_of_held_back();
        if open {
            self.shows(drawn);
        }
        self.made(key, cx);
        match is_said {
            true => self.say_refused(key),
            false => self.save_page(key, cx),
        }
    }

    pub(crate) fn reseat(&mut self, cx: &mut Context<Self>) {
        let me = self.me;
        let open = self.doc.as_ref().map(|doc| (doc.by, doc.page.id));
        if let Some((by, page)) = open {
            let anothers = by.is_some() & (by != me);
            let left_here = self.left.contains_key(&(me, page));
            if anothers | left_here {
                self.put_by(cx);
                self.visit(page, None, cx);
            }
        }
        self.takes_up_nobodys();
        let ours = self.held_keys().into_iter();
        let ours: Vec<Key> = ours.filter(|key| self.is_ours(*key)).collect();
        for key in &ours {
            self.go_on(*key, cx);
            self.say_refused(*key);
        }
        self.follow_heads(cx);
        self.ask_the_outbox(cx);
    }

    fn takes_up_nobodys(&mut self) {
        let Some(me) = self.me else { return };
        if let Some(doc) = self.doc.as_mut().filter(|doc| doc.by.is_none()) {
            doc.is_now_by(me);
        }
        let nobodys = self.left.keys().filter(|key| key.0.is_none());
        let pages: Vec<PageId> = nobodys.map(|key| key.1).collect();
        for page in pages {
            let mine = (Some(me), page);
            if self.held(mine).is_some() {
                continue;
            }
            if let Some(mut doc) = self.left.remove(&(None, page)) {
                doc.is_now_by(me);
                self.left.insert(mine, doc);
            }
        }
    }

    pub(crate) fn go_on_with_a_gone_panes(&mut self, doc: Doc, cx: &mut Context<Self>) {
        let key = doc.key();
        let last_shown = self.kept.filter(|_| self.doc.is_none());
        let opening = self.opening.as_ref().map(|opening| opening.page);
        let is_awaited = opening.or(last_shown) == Some(key.1);
        match (self.is_open(key), is_awaited) {
            (true, _) => self.doc = Some(doc),
            (false, true) => {
                let landing = self.opening.take().and_then(|opening| opening.landing);
                self.show(doc, landing, cx);
            }
            (false, false) => {
                self.left.insert(key, doc);
                self.stand_pages(cx);
            }
        }
        let is_to_send = self.held(key).is_some_and(|doc| {
            let is_refused = doc.saving.why_not().is_some();
            doc.sync.flight.is_none() & !is_refused
        });
        match is_to_send {
            true => self.read_again(key, cx),
            false => self.go_on(key, cx),
        }
        self.say_refused(key);
        self.follow_heads(cx);
        self.ask_the_outbox(cx);
    }

    fn ask_the_outbox(&mut self, cx: &mut Context<Self>) {
        let ours: Vec<Key> = (self.held_keys().into_iter())
            .filter(|key| self.is_ours(*key))
            .collect();
        let asks = (ours.into_iter())
            .any(|key| (self.held(key)).is_some_and(|doc| doc.sync.told_by(Teller::Outbox)));
        self.outbox = asks.then(|| {
            cx.follow::<OpHeld>((), |view, item, cx| match item {
                Ok(Held::Now { holding, ended }) => view.outbox_holds(&holding, ended, cx),
                Ok(Held::Ended(end)) => view.outbox_ended(end, cx),
                Err(refusal) => {
                    cx.log_refused("the host's outbox", &refusal);
                    view.outbox_holds(&[], Vec::new(), cx);
                }
            })
        });
    }

    fn go_on(&mut self, key: Key, cx: &mut Context<Self>) {
        let Some(doc) = self.held(key) else { return };
        let refused = doc.saving.why_not().is_some();
        let flying = doc.sync.flight.is_some();
        if doc.stale & doc.sync.is_over() {
            return self.read_again(key, cx);
        }
        self.read_on(key, cx);
        let sends = !flying & !refused;
        if sends {
            self.save_page(key, cx);
        }
    }

    fn outbox_holds(&mut self, holding: &[Call], ended: Vec<HeldEnd>, cx: &mut Context<Self>) {
        for end in ended {
            self.outbox_ended(end, cx);
        }
        let held: BTreeSet<(PageId, u64)> = holding.iter().filter_map(edit_of).collect();
        for key in self.held_keys() {
            let is_ours = self.is_ours(key);
            let Some(doc) = self.held(key).filter(|_| is_ours) else {
                continue;
            };
            let known = (doc.sync.flown()).is_some_and(|tag| held.contains(&(key.1, tag)));
            let unknown = doc.sync.told_by(Teller::Outbox) & !known;
            if unknown {
                self.ask_the_feed(key, Teller::Gone { until: None }, cx);
            }
        }
        self.follow_heads(cx);
    }

    fn outbox_ended(&mut self, end: HeldEnd, cx: &mut Context<Self>) {
        let Some((page, tag)) = edit_of(&end.call) else {
            return;
        };
        let flew = [self.me, None]
            .map(|by| (by, page))
            .into_iter()
            .find(|key| {
                let doc = self.held(*key);
                doc.is_some_and(|doc| doc.sync.flown() == Some(tag))
            });
        if let Some(key) = flew {
            self.answered(key, tag, end.answer, cx);
        }
    }

    pub(crate) fn stand_pages(&mut self, cx: &mut Context<Self>) {
        let held: BTreeSet<PageId> = self.held_keys().into_iter().map(|key| key.1).collect();
        self.page_rows.retain(|page, _| held.contains(page));
        for page in held {
            if self.page_rows.contains_key(&page) {
                continue;
            }
            let row = cx.watch(
                pages_contract::ask::Page { page },
                move |view, row, cx| match row {
                    Ok(row) => view.page_told(page, row.map(|row| row.seq), cx),
                    Err(refusal) if refusal.code == UNAUTHORIZED => {
                        view.page_closed_to_us(page, &refusal, cx)
                    }
                    Err(refusal) => cx.log_refused("the page", &refusal),
                },
            );
            let row = PageRow {
                is_gone: false,
                _row: row,
            };
            self.page_rows.insert(page, row);
        }
    }

    pub(crate) fn hear_the_page_anew(&mut self, page: PageId, cx: &mut Context<Self>) {
        self.page_rows.remove(&page);
        self.stand_pages(cx);
    }

    fn page_told(&mut self, page: PageId, seq: Option<u64>, cx: &mut Context<Self>) {
        let Some(row) = self.page_rows.get_mut(&page) else {
            return;
        };
        let was_gone = std::mem::replace(&mut row.is_gone, seq.is_none());
        for key in self.held_keys().into_iter().filter(|key| key.1 == page) {
            let Some(seq) = seq else {
                self.page_lost(key, Saving::Lost(Loss::PageGone), cx);
                continue;
            };
            if was_gone {
                self.page_is_back(key, cx);
            }
            self.page_moved(key, seq, cx);
        }
    }

    /// Nothing says of a page brought back that it is gone, and what was typed in it goes out.
    fn page_is_back(&mut self, key: Key, cx: &mut Context<Self>) {
        cx.notify();
        if self.is_open(key) {
            self.open_page.said = None;
            self.open_page.went = None;
        }
        let waits = (self.held(key)).is_some_and(|doc| doc.saving.why_not().is_some());
        if waits {
            self.save_page(key, cx);
        }
    }

    fn page_closed_to_us(&mut self, page: PageId, refusal: &Error, cx: &mut Context<Self>) {
        let held = self.held_keys().into_iter().filter(|key| key.1 == page);
        let ours: Vec<Key> = held.filter(|key| self.is_ours(*key)).collect();
        for key in ours {
            self.page_lost(key, Saving::Refused(design::sentence(refusal)), cx);
        }
    }

    fn page_moved(&mut self, key: Key, seq: u64, cx: &mut Context<Self>) {
        let Some(doc) = self.held(key) else { return };
        let (is_behind, is_stale) = (seq > doc.sync.seq, doc.stale);
        match (is_behind, is_stale) {
            (false, _) => {}
            (true, true) => self.read_again(key, cx),
            (true, false) => self.read_on(key, cx),
        }
    }

    fn page_lost(&mut self, key: Key, why: Saving, cx: &mut Context<Self>) {
        let tells_its_own_end = self.removals.contains_key(&key.1);
        if tells_its_own_end {
            return;
        }
        let is_open = self.is_open(key);
        let Some(doc) = self.held(key) else { return };
        cx.notify();
        let is_unsent = doc.saving != Saving::Saved;
        let is_on_its_way = doc.sync.flight.is_some();
        match (is_unsent, is_on_its_way) {
            (true, true) => doc.unheard(why.clone()),
            (true, false) => doc.refused(why.clone()),
            (false, _) => {}
        }
        let is_gone = why == Saving::Lost(Loss::PageGone);
        match (is_open, is_unsent) {
            (true, false) if is_gone => self.open_page_went(key.1, cx),
            (true, _) => self.says_of_the_page(why.said().to_owned()),
            (false, _) => self.say_refused(key),
        }
    }
}

fn edit_of(call: &Call) -> Option<(PageId, u64)> {
    if call.target == abi::bulk::PROGRAM {
        let bulk: abi::bulk::Bulk = borsh::from_slice(&call.body).ok()?;
        return (bulk.steps.iter()).find_map(|step| edit_in(&step.target, &step.payload));
    }
    edit_in(&call.target, &call.body)
}

fn edit_in(target: &str, body: &[u8]) -> Option<(PageId, u64)> {
    let ours = target == pages_contract::PROGRAM;
    let op = ours.then(|| borsh::from_slice::<pages_contract::Op>(body).ok());
    match op.flatten() {
        Some(pages_contract::Op::Edit { page, tag, .. }) => Some((page, tag)),
        _ => None,
    }
}
