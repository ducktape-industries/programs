//! What a press on the page does: starts a vote, or sends what the reader may do by themselves, and
//! how that went (README).
use hosting_view::Press;
use node_wire::CORE_KIND;
use programs_contract::PROGRAM as PROGRAMS;
use updating::{Update, motion_of};
use valset_contract::Part;
use view::bulk;
use view::host::{is_declined, needs_press};
use view::methods::{BlobBody, BulkStep, Bulked, NamedSubmit, NewBlob, PutBlobs, Submitted};
use view::prelude::*;
use vote_view::Undone;

use crate::asking::{self, Ask, Prepared};
use crate::core::{self, Core, standing};
use crate::pack::{self, Asked, Checked, Pack, TakeBack};
use crate::place::Place;
use crate::puts::{self, Puts};
use crate::shelf::{Roster, Shelf, read_again};
use crate::{CHANGED, Software, adding, linked, ui, undo, voting};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Busy {
    Checking,
    Updating,
    AskingForTheCore,
    Fetching,
    Stopping,
    TakingBack,
    Undoing,
    Allowing,
    Adding,
    Hosting,
}

/// How many of the files a vote needs are on the network.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bringing {
    pub done: usize,
    pub of: usize,
}

/// What became of a press: one spent before its op asked the person needs another.
pub enum Went {
    Through,
    Refused(Vec<String>),
    NeedsPress(Option<Box<Checked>>),
    /// The reader said no on the app's card.
    Declined,
}

impl From<Error> for Went {
    fn from(refusal: Error) -> Went {
        match is_declined(&refusal) {
            true => Went::Declined,
            false => Went::Refused(vec![design::sentence(&refusal)]),
        }
    }
}

impl From<Vec<String>> for Went {
    fn from(problems: Vec<String>) -> Went {
        match problems.is_empty() {
            true => Went::Through,
            false => Went::Refused(problems),
        }
    }
}

impl From<Vec<Undone>> for Went {
    fn from(undone: Vec<Undone>) -> Went {
        let is_declined = undone.iter().any(|undone| undone.is_declined);
        let left = undone.into_iter().filter(|undone| !undone.is_declined);
        let (waits, refused): (Vec<Undone>, Vec<Undone>) =
            left.partition(|undone| undone.needs_press);
        match (refused.is_empty(), waits.is_empty()) {
            (false, _) => Went::Refused(refused.into_iter().map(|undone| undone.why).collect()),
            (true, false) => Went::NeedsPress(None),
            (true, true) if is_declined => Went::Declined,
            (true, true) => Went::Through,
        }
    }
}

pub struct Said {
    act: Busy,
    place: Place,
    went: Went,
}

impl Software {
    pub(crate) fn said(&self, acts: &[Busy]) -> &[String] {
        match self.went(acts) {
            Some(Went::Refused(problems)) => problems,
            _ => &[],
        }
    }

    pub(crate) fn needs_press(&self, acts: &[Busy]) -> bool {
        matches!(self.went(acts), Some(Went::NeedsPress(_)))
    }

    fn went(&self, acts: &[Busy]) -> Option<&Went> {
        let place = self.place();
        let is_shown = |said: &&Said| acts.contains(&said.act) && said.place == place;
        Some(&self.said.as_ref().filter(is_shown)?.went)
    }

    pub(crate) fn open_all(&mut self, cx: &mut Context<Self>) {
        self.select(Place::All, cx);
        self.check_all(cx);
    }

    pub(crate) fn tick(&mut self, place: Place, cx: &mut Context<Self>) {
        let was_left_out = self.left_out.remove(&place);
        if !was_left_out {
            self.left_out.insert(place);
        }
        self.check_all(cx);
        cx.notify();
    }

    pub(crate) fn check_all(&mut self, cx: &mut Context<Self>) {
        let outdated = self.shelf.as_ref().map(Shelf::outdated).unwrap_or_default();
        let goes = outdated.into_iter();
        let goes = goes.filter(|app| !self.left_out.contains(&Place::App(app.clone())));
        self.check(Asked::All(goes.collect()), cx);
    }

    pub(crate) fn fetch(&mut self, arrival: u64, cx: &mut Context<Self>) {
        let go = release_contract::Op::Go { arrival };
        self.tell_release(Busy::Fetching, go, cx);
    }

    pub(crate) fn stop_fetching(&mut self, arrival: u64, cx: &mut Context<Self>) {
        let withdraw = release_contract::Op::Withdraw { arrival };
        self.tell_release(Busy::Stopping, withdraw, cx);
    }

    fn tell_release(&mut self, busy: Busy, op: release_contract::Op, cx: &mut Context<Self>) {
        let Some(releaser) = self.roster.ready().and_then(Roster::releaser) else {
            return;
        };
        let sent = cx
            .host()
            .past(needs_press)
            .ask::<NamedSubmit>(releaser.call(&op));
        self.act(busy, async move { Ok(undone(&sent.await)) }, cx);
    }

    /// Anything a press put before it is judged again: the newest check alone counts.
    pub(crate) fn check(&mut self, asked: Asked, cx: &mut Context<Self>) {
        let Some(pack) = self.pack().cloned() else {
            return;
        };
        let is_sending = self.busy.is_some_and(|busy| busy != Busy::Checking);
        if is_sending {
            return;
        }
        let place = self.keep_place();
        self.busy = Some(Busy::Checking);
        self.checked = None;
        self.said = None;
        let host = cx.host();
        let checking = self.land_with_puts(
            async move |puts| pack::check(&host, &pack, asked, puts).await,
            |view, answer, cx| {
                match answer {
                    Ok(checked) => view.finish_the_check(place, checked, cx),
                    Err(refusal) => {
                        view.stops_checking(place, design::sentence(&refusal));
                        view.reread_catalog(cx);
                    }
                }
                cx.notify();
            },
            cx,
        );
        self.acting = Some(checking);
        cx.notify();
    }

    fn keep_place(&mut self) -> Place {
        let place = self.place();
        self.selected = Some(place.clone());
        place
    }

    fn stops_checking(&mut self, place: Place, problem: String) {
        self.busy = None;
        self.said = Some(Said {
            act: Busy::Checking,
            place,
            went: Went::Refused(vec![problem]),
        });
    }

    fn finish_the_check(&mut self, place: Place, checked: Checked, cx: &mut Context<Self>) {
        self.busy = None;
        self.checked = Some(checked);
        if self.drop_a_stale_check() {
            return self.stops_checking(place, CHANGED.to_owned());
        }
        let shown = place.app().and_then(|app| self.shown(app));
        let shown = shown.and_then(|shown| shown.as_ref().ok());
        let checked = self.checked.as_ref().zip(self.shelf.as_ref());
        let goes =
            checked.is_some_and(|(checked, shelf)| shelf.is_all_that_was_asked(checked, shown));
        let was_pressed = place.app().is_some();
        if goes && was_pressed {
            self.update(cx);
        }
    }

    /// What the vote brings, as its approver reads it: the reader's own words, else what each release
    /// says of itself.
    fn says(&self, checked: &Checked) -> String {
        let typed = self.says.text();
        let typed = typed.trim();
        let is_about_all = checked.asked.place() == Place::All;
        if is_about_all && !typed.is_empty() {
            return typed.to_owned();
        }
        let Some(shelf) = &self.shelf else {
            return String::new();
        };
        let core = self.core_goes().filter(|_| is_about_all);
        let core = core.map(Core::what_it_brings);
        let core = core.filter(|note| !note.is_empty());
        let core = core.map(|note| say!(core_note, note));
        let notes = checked.apps.iter().filter_map(|app| {
            let note = shelf.released(app).map(|update| update.note.trim())?;
            (!note.is_empty()).then(|| format!("{}: {note}", shelf.title(app)))
        });
        let lines: Vec<String> = core.into_iter().chain(notes).collect();
        lines.join("\n")
    }

    pub(crate) fn update(&mut self, cx: &mut Context<Self>) {
        let (Some(pack), Some(checked)) = (self.pack().cloned(), self.checked.clone()) else {
            return;
        };
        let place = checked.asked.place();
        let is_about_all = place == Place::All;
        let core = self.core_goes().filter(|_| is_about_all).cloned();
        let gives = checked.apps.iter();
        let gives = gives.flat_map(|app| linked::words(&pack, &checked.every_link, app));
        let says = [self.says(&checked)].into_iter().chain(gives);
        let says = says.collect::<Vec<_>>().join("\n");
        let (host, reader) = (cx.host(), self.reader.clone());
        let prepares = async move {
            let pack = read_again(&host, &reader, pack).await?;
            if !pack.still_judged(&checked) {
                return Ok(Prepared::refused(CHANGED.said()));
            }
            let mut update = asking::update(&host, &pack, &checked).await?;
            let mut brings = Vec::new();
            if let Some(shown) = core {
                let now = core::read(host, reader).await?;
                if now.update() != shown.update() {
                    return Ok(Prepared::refused(CHANGED.said()));
                }
                (update.core, brings) = (now.update(), now.brings());
            }
            Ok(match Prepared::of(&update, &says) {
                Prepared::Asks(ask) => Prepared::Asks(Ask { brings, ..ask }),
                ends => ends,
            })
        };
        self.ask_with_puts((Busy::Updating, place), |_| prepares, cx);
    }

    pub(crate) fn ask_for_the_core(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.core.ready().cloned() else {
            return;
        };
        let (host, reader) = (cx.host(), self.reader.clone());
        let prepares = async move {
            let now = core::read(host, reader).await?;
            let goes = |core: &Core| core.asks().map(|vote| vote.goes.clone());
            let is_as_shown = goes(&now) == goes(&shown);
            let ask = now.ask().filter(|_| is_as_shown);
            Ok(ask.map_or_else(|| Prepared::refused(CHANGED.said()), Prepared::Asks))
        };
        self.ask(Busy::AskingForTheCore, prepares, cx);
    }

    pub(crate) fn take_back(&mut self, cx: &mut Context<Self>) {
        let Some((app, pack)) = self.app().zip(self.pack().cloned()) else {
            return;
        };
        let (host, reader) = (cx.host(), self.reader.clone());
        let prepares = async move {
            let pack = read_again(&host, &reader, pack).await?;
            let cancels = match pack.take_back(&reader, &app) {
                None => return Ok(Prepared::Ends(Went::Through)),
                Some(TakeBack::Own(cancels)) => {
                    let ends = cancel(&host, &pack, cancels).await;
                    return Ok(Prepared::Ends(ends));
                }
                Some(TakeBack::Asks(cancels)) => cancels,
            };
            let parts = cancels.iter().map(|op| Part::Role {
                role: abi::role::PROGRAMS.to_owned(),
                op: abi::encode(op),
                with: Vec::new(),
            });
            let says = say!(this_takes_back_change_to, app = pack.title(&app));
            let motion = motion_of(parts.collect());
            let ask = motion.map(|motion| Prepared::Asks(Ask::of(motion, says)));
            Ok(ask.unwrap_or(Prepared::Ends(Went::Through)))
        };
        self.ask(Busy::TakingBack, prepares, cx);
    }

    pub(crate) fn undo(&mut self, cx: &mut Context<Self>) {
        let Some((app, pack)) = self.app().zip(self.pack().cloned()) else {
            return;
        };
        let judged = match self.said.take() {
            Some(Said {
                went: Went::NeedsPress(judged),
                ..
            }) => judged,
            _ => None,
        };
        let (host, reader) = (cx.host(), self.reader.clone());
        let prepares = move |puts| undo::undo(host, reader, pack, app, judged, puts);
        let act = (Busy::Undoing, self.keep_place());
        self.ask_with_puts(act, prepares, cx);
    }

    pub(crate) fn allow(&mut self, cx: &mut Context<Self>) {
        let Some((app, row)) = self.app().and_then(|app| {
            let row = self.unvoted(&app)?.clone();
            Some((app, row))
        }) else {
            return;
        };
        let title = self.shelf.as_ref().map(|shelf| shelf.title(&app));
        let title = title.unwrap_or(&app);
        let says = match row.lacks_a_need() {
            true => say!(title_runs_already_and_needs, title),
            false => say!(title_runs_already_and_works, title),
        };
        let update = Update {
            powers: [(app.clone(), row.votes())].into(),
            ..Update::default()
        };
        let mine = self.hosted(&app).map(|hosted| hosted.mine.clone());
        let mine = mine.unwrap_or_default();
        let host = cx.host();
        let prepares = async move {
            let yes = hosting_view::yes_where_it_runs(&host, &app, &mine).await;
            Ok(match Prepared::of(&update, &says) {
                Prepared::Asks(ask) => Prepared::Asks(Ask { yes, ..ask }),
                ends => ends,
            })
        };
        self.ask(Busy::Allowing, prepares, cx);
    }

    pub(crate) fn add(&mut self, cx: &mut Context<Self>) {
        let app = self.app();
        let shown = app.and_then(|app| self.shown(&app)?.clone().ok());
        let Some((shown, pack)) = shown.zip(self.pack().cloned()) else {
            return;
        };
        let host = cx.host();
        let prepares = move |puts| adding::add(host, pack, shown, puts);
        let act = (Busy::Adding, self.keep_place());
        self.ask_with_puts(act, prepares, cx);
    }

    pub(crate) fn press(&mut self, press: Press, cx: &mut Context<Self>) {
        let Some(app) = self.app() else {
            return;
        };
        if self.busy.is_none() {
            self.pressed = Some((app.clone(), press.clone()));
        }
        let sent = hosting_view::send(cx.host(), app, press);
        let work = async move { Ok(sent.await?.into_iter().collect::<Vec<String>>()) };
        self.act(Busy::Hosting, work, cx);
    }

    pub(crate) fn hosting(&self, app: &str) -> Option<&Press> {
        let is_hosting = self.busy == Some(Busy::Hosting);
        let (pressed, press) = self.pressed.as_ref().filter(|_| is_hosting)?;
        (pressed == app).then_some(press)
    }

    fn sent(&self, act: Busy, place: &Place, is_a_vote: bool) -> String {
        let title = ui::title(self.shelf.as_ref(), place);
        let does = match act {
            Busy::Checking => say!(check_title, title),
            Busy::Fetching => say!(bring_title_here, title),
            Busy::Updating | Busy::AskingForTheCore => say!(update_title, title),
            Busy::Stopping => say!(stop_fetching_title, title),
            Busy::TakingBack => say!(take_back_title, title),
            Busy::Undoing => say!(undo_last_update_of_title, title),
            Busy::Allowing => say!(allow_title_on_node, title),
            Busy::Adding => say!(add_title, title),
            Busy::Hosting => say!(where_title_runs, title),
        };
        match is_a_vote {
            true => say!(vote_started_does, does),
            false => say!(sent_does, does),
        }
    }

    fn begins(&mut self, busy: Busy) -> bool {
        if self.busy.is_some() {
            return false;
        }
        self.busy = Some(busy);
        self.said = None;
        true
    }

    fn ends(
        &mut self,
        (act, place): (Busy, Place),
        went: Went,
        is_a_vote: bool,
        cx: &mut Context<Self>,
    ) {
        self.busy = None;
        self.bringing = None;
        if matches!(went, Went::Through) {
            let sent = self.sent(act, &place, is_a_vote);
            self.results.say(sent);
            cx.haptic(Haptic::Done);
        }
        self.said = match went {
            Went::Declined => None,
            went => Some(Said { act, place, went }),
        };
        cx.notify();
        self.read_again(cx);
    }

    fn act<W: Into<Went> + 'static>(
        &mut self,
        busy: Busy,
        work: impl Future<Output = Result<W, Error>> + 'static,
        cx: &mut Context<Self>,
    ) {
        if !self.begins(busy) {
            return;
        }
        let place = self.keep_place();
        let acting = cx.land(work, move |view, answer: Result<W, Error>, cx| {
            view.ends((busy, place), went(answer), false, cx);
        });
        self.acting = Some(acting);
        cx.notify();
    }

    fn ask(
        &mut self,
        busy: Busy,
        prepares: impl Future<Output = Result<Prepared, Error>> + 'static,
        cx: &mut Context<Self>,
    ) {
        let act = (busy, self.keep_place());
        self.ask_with_puts(act, |_| prepares, cx);
    }

    fn ask_with_puts(
        &mut self,
        act: (Busy, Place),
        prepares: impl AsyncFnOnce(Puts) -> Result<Prepared, Error> + 'static,
        cx: &mut Context<Self>,
    ) {
        if !self.begins(act.0) {
            return;
        }
        let preparing = self.land_with_puts(
            prepares,
            move |view, prepared, cx| match prepared {
                Ok(Prepared::Asks(ask)) => {
                    let of = ask.brings.len();
                    view.bring(act, ask, of, cx);
                }
                Ok(Prepared::Ends(went)) => view.ends(act, went, false, cx),
                Err(refusal) => view.ends(act, refusal.into(), false, cx),
            },
            cx,
        );
        self.acting = Some(preparing);
        cx.notify();
    }

    /// Puts what only the connected node has on the network, a file at a time, then asks: nobody can
    /// vote for files the network does not hold.
    fn bring(&mut self, act: (Busy, Place), mut ask: Ask, of: usize, cx: &mut Context<Self>) {
        let host = cx.host().past(needs_press);
        let left = ask.brings.len();
        self.bringing = (left > 0).then_some(Bringing {
            done: of - left,
            of,
        });
        cx.notify();
        let Some(blob) = ask.brings.pop() else {
            let pack = self.pack();
            let here =
                pack.and_then(|pack| Some((pack.voting.casts(act.0)?.clone(), pack.bulks())));
            let asks = async move {
                match here {
                    Some((here, bulks)) => voting::cast(&host, &here, bulks, ask).await,
                    None => Ok(asks(&host, ask).await),
                }
            };
            let asking = cx.land(asks, move |view, answer: Result<Went, Error>, cx| {
                view.ends(act, went(answer), true, cx);
            });
            self.acting = Some(asking);
            return;
        };
        let file = NewBlob {
            kind: CORE_KIND.to_owned(),
            body: BlobBody::Offered {
                blob: blob.clone(),
                len: 0,
            },
        };
        let put = host.put(PutBlobs { blobs: vec![file] });
        let put = async move {
            let Err(refusal) = put.await else {
                return Ok(());
            };
            let newest = standing::newest(&host).await;
            Err(puts::refused(refusal, newest.is_without(&blob)))
        };
        let bringing = cx.land(put, move |view, held: Result<(), Error>, cx| match held {
            Ok(()) => view.bring(act, ask, of, cx),
            Err(refusal) => view.ends(act, refusal.into(), true, cx),
        });
        self.acting = Some(bringing);
    }
}

fn went<W: Into<Went>>(answer: Result<W, Error>) -> Went {
    match answer {
        Ok(went) => went.into(),
        Err(refusal) => refusal.into(),
    }
}

async fn asks(host: &Host, ask: Ask) -> Went {
    let op = valset_contract::Op::Ask {
        motion: ask.motion,
        note: ask.note,
    };
    let asks = voting::step(valset_contract::PROGRAM, abi::encode(&op));
    let steps = ask.yes.into_iter().chain([asks]).collect();
    let sent = bulk::send(host, steps).await.map(Bulked::submitted);
    match Undone::of(&sent) {
        None => Went::Through,
        Some(undone) if undone.needs_press => Went::NeedsPress(ask.judged),
        Some(undone) => vec![undone].into(),
    }
}

/// The reader's own changes to come, taken back by them: all in one go where the network can.
async fn cancel(host: &Host, pack: &Pack, cancels: Vec<programs_contract::Op>) -> Went {
    let at_once = match pack.bulks() {
        true => cancels.len(),
        false => 1,
    };
    let steps = cancels.iter().take(at_once).map(|op| BulkStep {
        target: PROGRAMS.to_owned(),
        body: abi::encode(op),
        fills: Vec::new(),
    });
    let sent = bulk::send(&host.past(needs_press), steps.collect()).await;
    undone(&sent.map(Bulked::submitted)).into()
}

fn undone(sent: &Result<Submitted, Error>) -> Vec<Undone> {
    Undone::of(sent).into_iter().collect()
}
