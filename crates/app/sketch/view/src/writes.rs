//! A matching board change ends a pending edit, whichever answer reached us first. A submission
//! left in doubt ends at the change that carries it, or once its frame's last height has passed.
use crate::{
    Batch, Creating, Label, Panel, Place, Route, Settling, Sketches, Status, Typing, pending::Step,
    read, scene, title,
};
use design::spacing;
use sketch_contract::{Action, Area, Field, Kind, Op, Point, Receipt, Reversal, Value, ask};
use view::prelude::*;

const ALREADY_DECIDED: u64 = 0;

async fn known(
    host: Host,
    account: u64,
    request: String,
    until: u64,
) -> Result<Option<Receipt>, Error> {
    let shown = async || {
        let request = request.clone();
        host.query(ask::Receipt { account, request }).await
    };
    host.landed_by(sketch_contract::PROGRAM, until, shown).await
}

impl crate::Editor {
    /// The box typed into whose words need more room than it has, and what it gets for them: about its
    /// middle, so that an arrow at its side stays level, or downwards where its words begin at the top.
    pub fn grown(&self) -> Option<(u64, Area)> {
        let typing = self.panel.typing().filter(|typing| typing.is_changed())?;
        let Label::Object(id) = typing.label else {
            return None;
        };
        let scene = &self.paper.scene;
        let kind = scene.objects.get(&id)?.kind;
        let area = scene.area(id).filter(|_| kind.anchor())?;
        let more = typing.high?.saturating_sub(area.height);
        let up = match kind {
            Kind::Text | Kind::Note => 0,
            _ => more / 2,
        };
        let mut grown = area;
        grown.origin.y = area.origin.y.saturating_sub_unsigned(up);
        grown.height = area.height.saturating_add(more);
        (more > 0).then_some((id, grown))
    }
    /// Where the shape `id` stands, with the room its words get while they are typed.
    pub fn place(&self, id: u64) -> Option<Area> {
        let grown = self.grown().filter(|(typed, _)| *typed == id);
        let stands = || self.paper.scene.area(id);
        grown.map(|(_, area)| area).or_else(stands)
    }
    /// The words typed into the shape `id` and the room they get, in the one action an edit takes for
    /// it. Sketch joins words with those somebody wrote since, and refuses a place changed since: so
    /// both go over the newest place shown, and where somebody wrote and moved it the words go alone.
    fn worded(&self, id: u64, since: u64, text: String, grown: Option<Area>) -> Action {
        let object = self.paper.scene.objects.get(&id);
        let changed = |field| {
            let cell = object.and_then(|object| object.cell(field));
            cell.map_or(0, |cell| cell.version)
        };
        let placed = changed(Field::Area);
        let since = match grown {
            Some(_) if changed(Field::Text) <= since => since.max(placed),
            _ => since,
        };
        let grown = grown.filter(|_| placed <= since);
        let values = [Value::Text(text)].into_iter();
        Action::Set {
            object: id,
            since,
            values: values.chain(grown.map(Value::Area)).collect(),
        }
    }
    /// Hears how high the words being typed are drawn, and answers whether that is news.
    pub fn words_are(&mut self, high: f32) -> bool {
        let high = Some(high.ceil() as u32 + 2 * spacing::SM as u32);
        let Some(typing) = self.panel.typing_mut() else {
            return false;
        };
        std::mem::replace(&mut typing.high, high) != high
    }
    /// Where an object is, or was when it was deleted, or the middle of the paper.
    pub fn last_place(&self, id: u64) -> Area {
        let scene = &self.paper.scene;
        let known = self.place(id);
        let known = known.or_else(|| scene.detached.get(&id).copied());
        known.unwrap_or_else(|| {
            let middle = self.lens.sheet.size.map(|side| side / 2.);
            let [width, height] = self.default_size();
            let half = Point {
                x: width as i32 / 2,
                y: height as i32 / 2,
            };
            Area {
                origin: scene::minus(self.lens.camera.paper(middle), half),
                width,
                height,
            }
        })
    }
    pub fn can_reverse(&self, redo: bool) -> bool {
        let saving = !self.paper.pending.is_empty();
        let cursor = self.head.as_ref().map(|h| h.cursor).unwrap_or_default();
        match redo {
            true => {
                let last = cursor.redo;
                !saving && last.is_some_and(|n| !self.paper.overlapped.contains(&n))
            }
            false => saving || cursor.undo.is_some(),
        }
    }
}

impl Sketches {
    pub fn is_creating(&self) -> bool {
        matches!(self.creating, Creating::Sent(_))
    }
    pub fn can_create(&self) -> bool {
        !self.is_creating() && self.session.seed.ready().is_some() && self.session.account.is_some()
    }
    pub fn create(&mut self, cx: &mut Context<Self>) {
        if !self.can_create() {
            return;
        }
        let Some(account) = self.session.account else {
            return;
        };
        let request = self.session.request();
        self.creating = Creating::Sent(request.clone());
        self.submit(
            account,
            None,
            request.clone(),
            Op::Create {
                request,
                title: String::new(),
            },
            cx,
        );
        cx.notify();
    }
    pub fn commit(&mut self, batch: Batch, cx: &mut Context<Self>) {
        let applies = self.editable() && !batch.actions.is_empty();
        if !applies {
            return;
        }
        let e = &mut self.editor;
        let added = e.paper.stage(self.session.request(), batch, e.number());
        if !added.is_empty() {
            e.selected = added;
        }
        self.flush_here(cx);
        cx.notify();
    }
    pub fn reverse(&mut self, redo: bool, cx: &mut Context<Self>) {
        let possible = self.editable() && self.editor.can_reverse(redo);
        if !possible {
            return;
        }
        let request = self.session.request();
        if redo {
            self.editor.paper.redo(request);
        } else {
            self.editor.paper.undo(request);
        }
        self.flush_here(cx);
        cx.notify();
    }
    fn flush_here(&mut self, cx: &mut Context<Self>) {
        if let Some(place) = self.editor.place {
            self.flush(place, cx);
        }
    }
    /// Sends what is clear to go on `place`, only as the account it was drawn by.
    pub fn flush(&mut self, place: Place, cx: &mut Context<Self>) {
        if !self.seated(place) {
            return;
        }
        let Some(e) = self.at(place) else {
            return;
        };
        let Some(cursor) = e.head.as_ref().map(|h| h.cursor) else {
            return;
        };
        let mut ended = false;
        for (key, step) in e.paper.ready(place.1, cursor) {
            match step {
                Step::Send(op) => self.submit(place.0, Some(place), key, op, cx),
                Step::Seek => self.seek(place, key, cx),
                Step::Nothing => {
                    ended = true;
                    if let Some(e) = self.at(place) {
                        e.paper.reject(&key);
                    }
                }
                Step::Overlapped { redo } => {
                    ended = true;
                    let why = if redo {
                        say!(this_change_cant_be_redone)
                    } else {
                        say!(this_change_cant_be_undone)
                    };
                    self.reject(place, &key, why);
                }
            }
        }
        if ended {
            self.flush(place, cx);
        }
    }
    fn seek(&mut self, place: Place, key: String, cx: &mut Context<Self>) {
        let Some(e) = self.at(place) else {
            return;
        };
        let standing = cx.host().query(ask::Standing {
            board: place.1,
            account: place.0,
            but: e.paper.overlapped.iter().copied().collect(),
        });
        cx.land(standing, move |v, found, cx| {
            let draft = v.at(place).and_then(|e| e.paper.draft(&key));
            let Some(draft) = draft else {
                return;
            };
            match found {
                Ok(Some(n)) => {
                    draft.reverse = Some(Reversal::Specific(n));
                    draft.status = Status::Waiting;
                }
                Ok(None) => v.reject(place, &key, say!(there_is_nothing_earlier_of)),
                Err(refused) => v.reject(place, &key, &design::sentence(&refused)),
            }
            v.flush(place, cx);
            cx.notify();
        })
        .detach();
    }
    fn submit(
        &mut self,
        account: u64,
        place: Option<Place>,
        key: String,
        op: Op,
        cx: &mut Context<Self>,
    ) {
        let work = cx.host().ask::<Submit<sketch_contract::Contract>>(op);
        cx.land(work, move |v, result, cx| match result {
            Ok(Submitted::Applied { output, until, .. }) => match abi::decode(&output) {
                Ok(receipt) => v.applied(place, &key, receipt, cx),
                Err(_) => v.doubt(account, place, key, until, cx),
            },
            Ok(Submitted::InDoubt { until, .. }) => v.doubt(account, place, key, until, cx),
            Ok(Submitted::Refused { refusal, .. }) if refusal.code == "already_exists" => {
                v.doubt(account, place, key, ALREADY_DECIDED, cx)
            }
            Ok(Submitted::Refused { refusal, .. }) | Err(refusal) => {
                v.refused(place, &key, refusal, cx)
            }
        })
        .detach();
    }
    fn doubt(
        &mut self,
        account: u64,
        place: Option<Place>,
        key: String,
        until: u64,
        cx: &mut Context<Self>,
    ) {
        let known = known(cx.host(), account, key.clone(), until);
        cx.land(known, move |v, receipt, cx| match receipt {
            Ok(Some(receipt)) => v.applied(place, &key, receipt, cx),
            Ok(None) => {
                let never = Error::new(
                    view::methods::refusal::REQUEST_CLOSED,
                    say!(this_change_didnt_reach_network),
                );
                v.refused(place, &key, never, cx)
            }
            Err(e) => v.refused(place, &key, e, cx),
        })
        .detach();
    }
    fn applied(
        &mut self,
        place: Option<Place>,
        key: &str,
        receipt: Receipt,
        cx: &mut Context<Self>,
    ) {
        let Some(place) = place else {
            return self.created(key, receipt.board, cx);
        };
        let Some(e) = self.at(place) else {
            return;
        };
        let stood = receipt.change == 0;
        let drawn = !stood && receipt.change <= e.number();
        let Some(draft) = e.paper.draft(key) else {
            return;
        };
        draft.status = if stood {
            Status::Stood
        } else {
            Status::Applied
        };
        if drawn {
            self.settle(place, receipt.change, cx);
        } else {
            self.refresh(place, cx);
        }
        cx.notify();
    }
    /// Settles the draft whose change the paper opened with.
    pub(super) fn settle(&mut self, place: Place, change: u64, cx: &mut Context<Self>) {
        let read = read::change(cx.host(), place.1, change);
        let read = cx.land(read, move |v, packets, cx| {
            let Some(e) = v.at(place) else {
                return;
            };
            match packets {
                Ok(packets) => {
                    e.settling.remove(&change);
                    e.install(e.number(), packets);
                }
                Err(refused) => {
                    let failed = Settling::Failed(design::sentence(&refused));
                    e.settling.insert(change, failed);
                }
            }
            v.flush(place, cx);
            v.send_when_ready(place, cx);
            v.let_go(place);
            cx.notify();
        });
        if let Some(e) = self.at(place) {
            e.settling.insert(change, Settling::Reading { _read: read });
        }
    }
    fn is_creating_by(&self, key: &str) -> bool {
        matches!(&self.creating, Creating::Sent(request) if request == key)
    }
    fn created(&mut self, key: &str, board: u64, cx: &mut Context<Self>) {
        if !self.is_creating_by(key) {
            return;
        }
        self.creating = Creating::No;
        if self.session.route.board.is_none() {
            self.open(Route::board(board), cx);
        }
        cx.notify();
    }
    pub(crate) fn refused(
        &mut self,
        place: Option<Place>,
        key: &str,
        refusal: Error,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        let Some(place) = place else {
            return self.not_created(key, design::sentence(&refusal));
        };
        let Some(e) = self.at(place) else {
            return;
        };
        let reverses = e.paper.draft(key).is_some_and(|d| d.reverse.is_some());
        let stale = reverses && refusal.code == "stale";
        if !stale {
            self.reject(place, key, &design::sentence(&refusal));
        } else if !e.paper.stale(key) {
            self.reject(place, key, say!(this_change_cant_be_undone));
        }
        self.refresh(place, cx);
    }
    fn not_created(&mut self, key: &str, why: String) {
        if !self.is_creating_by(key) {
            return;
        }
        let is_on_the_shelf = self.session.route.board.is_none();
        if is_on_the_shelf {
            self.creating = Creating::Refused(why);
        } else {
            self.creating = Creating::No;
            self.elsewhere = Some((None, say!(new_board_wasnt_made_why, why)));
        }
    }
    /// Ends a draft and those that depend on it, and says why: every one with words in it is kept to
    /// be sent again, and one without any only until the next.
    fn reject(&mut self, place: Place, key: &str, why: &str) {
        let Some(e) = self.at(place) else {
            return;
        };
        let rejected = e.paper.reject(key);
        if rejected.is_empty() {
            return;
        }
        let mut kept = Vec::new();
        for (s, d) in rejected {
            e.settled(&s);
            kept.push(d);
        }
        e.chooses_what_stands();
        if kept.iter().any(|d| d.words().is_some()) {
            kept.retain(|d| d.words().is_some());
        } else {
            kept.truncate(1);
            e.rejected.retain(|(d, _)| d.words().is_some());
        }
        let refused = kept.into_iter().map(|d| (d, why.to_owned()));
        e.rejected.extend(refused);
        self.say_elsewhere(place, why);
    }
    pub(super) fn label(&mut self, label: Label, cx: &mut Context<Self>) {
        let e = &mut self.editor;
        let value = match label {
            Label::Title => e.head.as_ref().map(|h| title(&h.board)),
            Label::Object(id) => e.paper.scene.objects.get(&id).map(|o| o.text().to_owned()),
            Label::New(_) => Some(String::new()),
        };
        if let Some(words) = value.map(TextField::new) {
            let since = match label {
                Label::Object(id) => e.paper.seen(id, Field::Text, e.number()),
                Label::Title | Label::New(_) => e.number(),
            };
            e.panel = Panel::Text(Typing {
                label,
                since,
                was: Some(words.text()),
                words,
                high: None,
            });
            cx.notify();
        }
    }
    pub fn finish_text(&mut self, cx: &mut Context<Self>) {
        if !self.editable() {
            return;
        }
        let e = &mut self.editor;
        let Some(typing) = e.panel.typing() else {
            return;
        };
        let (label, since, text) = (typing.label, typing.since, typing.words.text());
        let is_changed = typing.is_changed();
        let (grown, high) = (e.grown(), typing.high.unwrap_or_default());
        e.panel = Panel::None;
        cx.notify();
        if !is_changed {
            return;
        }
        let mut batch = Batch::default();
        match label {
            Label::Title => {
                if e.head.as_ref().is_some_and(|h| h.board.title != text) {
                    batch.actions.push(Action::Title { title: text });
                }
            }
            Label::Object(id) => {
                if e.paper
                    .scene
                    .objects
                    .get(&id)
                    .is_none_or(|o| o.text() != text)
                {
                    let grown = grown.map(|(_, area)| area);
                    batch.actions.push(e.worded(id, since, text, grown));
                }
            }
            Label::New(at) => {
                if !text.is_empty() {
                    let mut values: Vec<Value> = e
                        .style
                        .iter()
                        .filter(|v| Kind::Text.takes(v))
                        .cloned()
                        .collect();
                    values.push(Value::Text(text));
                    values.push(Value::Area(Area {
                        origin: at,
                        width: e.default_size()[0],
                        height: e.default_size()[1].max(high),
                    }));
                    batch.actions.push(Action::Add {
                        name: "text".into(),
                        kind: Kind::Text,
                        values,
                        points: vec![],
                    });
                }
            }
        }
        self.commit(batch, cx);
    }
    pub(super) fn conflict(&self) -> Option<(Label, String)> {
        let (draft, _) = self.editor.rejected.last()?;
        draft.words()
    }
    /// Opens refused words where they were typed, over what was read then, or as a text of their own once their shape is gone.
    pub fn reedit(&mut self, cx: &mut Context<Self>) {
        let Some((label, text)) = self.conflict() else {
            return;
        };
        let scene = &self.editor.paper.scene;
        let label = match label {
            Label::Object(id) if !scene.objects.contains_key(&id) => {
                Label::New(self.editor.last_place(id).origin)
            }
            label => label,
        };
        let read_at = self.editor.rejected.pop().and_then(|(d, _)| d.read_at());
        self.label(label, cx);
        if let Some(typing) = self.editor.panel.typing_mut() {
            typing.since = read_at.unwrap_or(typing.since);
            typing.was = None;
            typing.words.reset(&text);
        }
        cx.notify();
    }
}
