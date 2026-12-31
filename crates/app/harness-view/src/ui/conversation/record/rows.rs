//! A row of the record, put together from what is told there: what its group tells, with the work
//! that followed folded under it, or what one frame of that work did. Each piece knows whether the
//! line comes down to it and goes on from it, and a row is drawn again only where a piece changed.
use harness_contract::rooms::named_now;
use harness_contract::{HeardWhy, Place, Settlement, Spot, Work};
use resource_trait::Resource;
use view::design::{rem, space};
use view::prelude::*;
use view::{Div, Memo, Stateful};

use super::super::Look;
use super::super::about::asker;
use super::super::before::day;
use super::rail::{self, Joined};
use super::steps::{self, Step, Stood};
use super::told::{self, By, Folded, Message, Saying, Told};
use crate::Agents;
use crate::entries::{CameBack, Entry, Heard, Posted, Share, shared};
use crate::frames::Held;
use crate::groups::{Group, Line, asked_by};
use crate::news::{News, Tone};
use crate::page::Pick;
use crate::places::{Opening, is_a_room};
use crate::talk::Talk;
use crate::ui::opened;
use crate::words::{frame_meta, moment_meta};

/// Where what stands under it was said.
#[derive(Clone, PartialEq)]
pub(super) struct Where {
    icon: &'static str,
    title: String,
    link: Option<String>,
}

#[derive(Clone, PartialEq)]
enum What {
    Day(String),
    /// Between one turn and the next.
    Rule,
    Where(Where),
    Message(Box<Message>),
    Told(Box<Told>),
    Wrote(Box<(Saying, u64)>),
    Nodded(Option<String>),
    Folded(Folded),
    Thought(Box<(Saying, u64)>),
    Step(Box<Step>),
}

impl What {
    fn breaks_the_line(&self) -> bool {
        match self {
            What::Day(_) | What::Rule => true,
            What::Told(told) => told.is_alarm,
            What::Step(step) => step.is_alarm,
            _ => false,
        }
    }
}

#[derive(Clone, PartialEq)]
struct Piece {
    id: String,
    what: What,
    joined: Joined,
}

#[derive(Clone, PartialEq)]
pub(super) struct Row {
    id: SharedString,
    pieces: Vec<Piece>,
}

/// The pieces with the line through them: it comes from what is above them where `joined` says so,
/// and goes on below.
fn hung(whats: Vec<(String, What)>, joined: Joined) -> Vec<Piece> {
    let breaks: Vec<bool> = whats
        .iter()
        .map(|(_, what)| what.breaks_the_line())
        .collect();
    let pieces = whats.into_iter().enumerate().map(|(at, (id, what))| {
        let above = at.checked_sub(1);
        let above = above.map_or(joined.above, |above| !breaks[above]);
        let below = breaks.get(at + 1);
        let below = below.map_or(joined.below, |breaks| !breaks);
        let stands = !breaks[at];
        let joined = Joined {
            above: above && stands,
            below: below && stands,
        };
        Piece { id, what, joined }
    });
    pieces.collect()
}

/// A frame, or a moment of one, as far as what it tells is drawn from it.
struct Teller<'a> {
    view: &'a Agents,
    talk: &'a Talk,
    look: &'a Look,
    cx: &'a App,
    seq: u64,
    from_moment: bool,
    meta: String,
    time: u64,
    /// Whether what was said here was said while the agent worked.
    came_at_work: bool,
}

fn why(why: &HeardWhy) -> String {
    match why {
        HeardWhy::Mention => say!(was_mentioned).to_owned(),
        HeardWhy::Direct => say!(direct_message).to_owned(),
        HeardWhy::Thread => say!(thread_reply).to_owned(),
        HeardWhy::Listen => say!(listening_here).to_owned(),
        HeardWhy::Watch => say!(watching_here).to_owned(),
        HeardWhy::Waited => say!(message_waited_for).to_owned(),
        HeardWhy::Notice => say!(was_notified).to_owned(),
        HeardWhy::Reaction { emoji } => say!(reacted_with, emoji = emoji.clone()),
        HeardWhy::Agents => say!(agents_called).to_owned(),
        HeardWhy::Turn => say!(handed_the_turn).to_owned(),
        HeardWhy::ToSay { conversation, .. } => say!(to_say_from, conversation = *conversation),
    }
}

impl Teller<'_> {
    fn answer(&self, heard: &harness_contract::HeardAs) -> Option<String> {
        let id = heard.owed?;
        Some(match heard.settled.0 {
            Some(Settlement::Replied { time }) => {
                let took = crate::words::lasted(time.checked_sub(self.time)?);
                say!(replied_after, took)
            }
            Some(Settlement::Marked) => say!(marked_without_words).to_owned(),
            Some(Settlement::Withdrawn) => say!(no_longer_due).to_owned(),
            Some(Settlement::Unanswered) => say!(went_unanswered).to_owned(),
            None if self.talk.holds.read.as_ref()?.owes(id) => say!(owes).to_owned(),
            None => return None,
        })
    }

    fn key(&self, nth: usize) -> String {
        let source = self.source();
        format!("said-{}-{source}-{}-{nth}", self.talk.id, self.seq)
    }

    fn source(&self) -> &'static str {
        match (self.from_moment, self.talk.beside.pick) {
            (true, Some(Pick::All | Pick::Messages)) => "moment",
            _ => "step",
        }
    }

    fn saying(&self, nth: usize, words: &crate::spoken::Words) -> Option<Saying> {
        let was_read = self.talk.saw_written(self.seq);
        let key = self.key(nth);
        Saying::of(
            self.view,
            self.talk,
            &key,
            words,
            was_read,
            self.look,
            (&self.meta, self.cx),
        )
    }

    /// What was said before the entry `nth` of this one, the nearest first.
    fn above<'a>(&'a self, nth: usize, entries: &'a [Entry]) -> impl Iterator<Item = &'a Entry> {
        let here = entries[..nth].iter().rev();
        let groups = &self.talk.groups;
        let before = groups.partition_point(|group| group.seq() < self.seq);
        let told = groups[..before]
            .iter()
            .rev()
            .flat_map(|group| group.entries().rev());
        let frames = groups.is_empty().then(|| self.talk.frames.before(self.seq));
        let frames = frames
            .into_iter()
            .flatten()
            .flat_map(|held| held.entries.iter().rev());
        here.chain(told).chain(frames)
    }

    /// A place under the name its program has now.
    fn now(&self, at: Resource) -> Resource {
        named_now(at, self.view.keeps_rooms.program())
    }

    /// Where the last message before this one was said.
    fn last_place<'a>(&self, mut entries: impl Iterator<Item = &'a Entry>) -> Option<Resource> {
        let last = entries.find_map(|entry| match entry {
            Entry::Heard(heard) if heard.program(&self.talk.renames).is_none() => {
                Some(heard.at.as_ref()?.resource.clone())
            }
            Entry::Posted(post) => post.at.as_ref().map(Place::resource),
            _ => None,
        });
        last.map(|last| self.now(last))
    }

    fn named_there<'a>(
        &self,
        at: &Resource,
        entries: impl Iterator<Item = &'a Entry>,
    ) -> Option<String> {
        let mut spots = entries.filter_map(|entry| match entry {
            Entry::Heard(heard) => heard.at.as_ref(),
            _ => None,
        });
        let spot = spots.find(|spot| self.now(spot.resource.clone()) == *at)?;
        Some(spot.label.as_ref()?.title.clone())
    }

    fn place(&self, at: &Resource, title: Option<String>, link: Option<String>) -> What {
        let view = self.view;
        let (icon, title) = match is_a_room(at) {
            true => ("hash", room_name(view, at)),
            false => {
                let kind = || design::capital(&resource_trait::called(at));
                (view.kinds().icon(&at.program), title.unwrap_or_else(kind))
            }
        };
        What::Where(Where { icon, title, link })
    }

    fn told_by(&self, program: &str, heard: &Heard, nth: usize) -> Told {
        let rooms = self.view.keeps_rooms.program();
        let spot = heard.at.as_ref();
        let opening = spot.and_then(|spot| Opening::said_at(rooms, spot));
        let key = self.key(nth);
        Told {
            icon: self.view.kinds().icon(program),
            tone: Tone::Quiet,
            name: Some(design::program_called(program)),
            saying: self.saying(nth, &heard.words),
            others: Vec::new(),
            link: opening.and_then(|opening| opening.link(&self.view.chain)),
            time: self.time,
            is_open: opened(self.view, &key, false),
            is_alarm: false,
            has_body: false,
            reminders: Vec::new(),
            key,
        }
    }

    fn news(&self, news: &News, nth: usize) -> Told {
        let key = self.key(nth);
        let is_open = opened(self.view, &key, false);
        let reading;
        let words = match (is_open, news.has_body) {
            (true, true) => match self.talk.details(self.seq) {
                Some(details) => Some(details),
                None => {
                    reading = crate::spoken::Words::of(say!(reading));
                    Some(&reading)
                }
            },
            _ => news.words.as_ref(),
        };
        let rooms = self.view.keeps_rooms.program();
        let mut reminders: Vec<_> = news
            .reminders
            .iter()
            .filter_map(|call| {
                let opening = Opening::message(rooms, &call.place, call.seq)?;
                let link = opening.link(&self.view.chain)?;
                Some((crate::news::unanswered(call), link))
            })
            .collect();
        let link = match news.reminders.len() {
            1 => reminders.pop().map(|(_, link)| link),
            _ => news.link.clone(),
        };
        Told {
            icon: news.icon,
            tone: news.tone,
            name: news.name.clone(),
            saying: words.and_then(|words| self.saying(nth, words)),
            others: Vec::new(),
            link,
            time: self.time,
            has_body: news.has_body || news.reminders.len() > 1,
            reminders,
            is_open,
            is_alarm: news.is_alarm,
            key,
        }
    }

    fn heard(&self, heard: &Heard, nth: usize, entries: &[Entry]) -> Vec<What> {
        if let Some(program) = heard.program(&self.talk.renames) {
            return vec![What::Told(Box::new(self.told_by(program, heard, nth)))];
        }
        let (wearer, name) = asker(self.view, heard.by, heard.name.as_ref());
        let place = heard.at.as_ref().and_then(|spot: &Spot| {
            let above = self.above(nth, entries);
            let at = self.now(spot.resource.clone());
            if self.last_place(above).as_ref() == Some(&at) {
                return None;
            }
            let seq = heard.delivery.as_ref().and_then(|heard| heard.seq);
            let opening = Opening::message(self.view.keeps_rooms.program(), spot, seq);
            let link = opening.and_then(|opening| opening.link(&self.view.chain));
            let title = spot.label.as_ref().map(|label| label.title.clone());
            Some(self.place(&at, title, link))
        });
        let mut notes = Vec::new();
        if let Some(asked) = &heard.delivery {
            notes.push(why(&asked.why));
            notes.extend(self.answer(asked));
        }
        if self.came_at_work {
            notes.push(say!(while_working).to_owned());
        }
        let message = Message {
            by: By::Asker {
                wearer,
                name,
                notes,
            },
            files: Vec::new(),
            time: self.time,
            saying: self.saying(nth, &heard.words),
        };
        let message = What::Message(Box::new(message));
        place.into_iter().chain([message]).collect()
    }

    fn posted(&self, post: &Posted, nth: usize, entries: &[Entry]) -> Vec<What> {
        let above = || self.above(nth, entries);
        let to = asked_by(above(), post).filter(|(_, is_nearest)| !is_nearest);
        let to = to.map(|(ask, _)| asker(self.view, ask.by, ask.name.as_ref()).1);
        let at = post.at.as_ref().filter(|_| to.is_none());
        let at = at.map(|at| self.now(at.resource()));
        let at = at.filter(|at| self.last_place(above()).as_ref() != Some(at));
        let place = at.map(|at| {
            let rooms = self.view.keeps_rooms.program();
            let root = post.at.as_ref().and_then(Place::root);
            let room = is_a_room(&at).then(|| Opening::room(rooms, &at.id, root));
            let link = room.flatten().and_then(|room| room.link(&self.view.chain));
            self.place(&at, self.named_there(&at, above()), link)
        });
        let agent = self.talk.shown().map(|shown| shown.thread.agent);
        let by = match (to, agent) {
            (Some(to), _) => By::AgentTo(to),
            (None, agent) => {
                let (wearer, name) = asker(self.view, agent, None);
                By::Agent { wearer, name }
            }
        };
        let message = Message {
            by,
            time: self.time,
            saying: self.saying(nth, &post.words),
            files: post.with.files.clone(),
        };
        let message = What::Message(Box::new(message));
        place.into_iter().chain([message]).collect()
    }

    fn ended(&self, came: &CameBack) -> Step {
        let stood = match came.why_any() {
            Some(why) => Stood::Badly {
                why: why.clone(),
                took: None,
            },
            None => Stood::Well(None),
        };
        Step {
            title: design::capital(&came.about),
            kind: None,
            line: String::new(),
            stood,
            is_alarm: false,
            call: None,
            shown: None,
        }
    }

    fn whats(&self, nth: usize, entries: &[Entry]) -> Vec<(String, What)> {
        let is_of_the_failed = self.talk.beside.pick == Some(Pick::Failed);
        let whats = match &entries[nth] {
            Entry::Heard(heard) => self.heard(heard, nth, entries),
            Entry::Posted(post) => self.posted(post, nth, entries),
            Entry::Nodded(emoji) => vec![What::Nodded(emoji.clone())],
            Entry::Wrote(words) => {
                let saying = self.saying(nth, words);
                let wrote = saying.map(|saying| What::Wrote(Box::new((saying, self.time))));
                wrote.into_iter().collect()
            }
            Entry::Thought(words) => {
                let saying = self.saying(nth, words);
                let thought = saying.map(|saying| What::Thought(Box::new((saying, self.time))));
                thought.into_iter().collect()
            }
            Entry::News(news) | Entry::Guided(news) => {
                vec![What::Told(Box::new(self.news(news, nth)))]
            }
            Entry::Called(call) => {
                let mut step = Step::of(self.view, self.talk, self.time, call, &self.meta, self.cx);
                step.is_alarm = call.why.is_some() && !is_of_the_failed;
                vec![What::Step(Box::new(step))]
            }
            Entry::Ended(came) => {
                let stands_with_its_call = !is_of_the_failed && self.talk.made_near(came, self.seq);
                let ended = (!stands_with_its_call).then(|| self.ended(came));
                let ended = ended.map(|ended| What::Step(Box::new(ended)));
                ended.into_iter().collect()
            }
        };
        let count = whats.len();
        let whats = whats.into_iter().enumerate().map(|(at, what)| {
            let source = self.source();
            let id = match at + 1 == count {
                true => format!("{source}-{}-{nth}", self.seq),
                false => format!("{source}-{}-{nth}-{at}", self.seq),
            };
            (id, what)
        });
        whats.collect()
    }
}

/// What a room is called, without the mark its icon stands for.
pub(super) fn room_name(view: &Agents, at: &Resource) -> String {
    if rooms_trait::direct::is_direct(&at.id) {
        return say!(direct_message).to_owned();
    }
    let record = view.record();
    let named = record.room_name(at).map(str::to_owned);
    let named = named.or_else(|| view.called().room(&at.id));
    let named = named.map(|name| name.trim_start_matches('#').to_owned());
    named.unwrap_or_else(|| say!(room).to_owned())
}

/// What was done, by kind and counted, and how much of it failed.
fn counted(work: &Work) -> (Vec<String>, Option<String>) {
    let counts = [
        (work.runs, say!(commands_count, count = work.runs)),
        (work.writes, say!(changes_count, count = work.writes)),
        (work.looks, say!(reads_count, count = work.looks)),
        (work.thoughts, say!(thoughts_count, count = work.thoughts)),
        (work.others, say!(others_count, count = work.others)),
    ];
    let did = counts.into_iter().filter(|(count, _)| *count > 0);
    let mut did: Vec<String> = did.map(|(_, words)| words).collect();
    let failed = work.refused + work.failed;
    let failed = (failed > 0).then(|| say!(failed_count, count = failed));
    if did.is_empty() && failed.is_none() {
        did.push(say!(rules_updated).to_owned());
    }
    (did, failed)
}

fn folded(talk: &Talk, group: &Group) -> Option<What> {
    let is_every = talk.beside.pick == Some(Pick::All);
    let work = group.work.filter(|work| is_every && !work.is_none())?;
    let (did, failed) = counted(&work);
    let goes_on = talk.goes_on_from(group);
    let last = group.last();
    Some(What::Folded(Folded {
        seq: group.seq(),
        did,
        failed,
        took: (!goes_on).then(|| work.until.saturating_sub(last.time)),
        is_open: talk.is_unfolded(group),
    }))
}

impl Row {
    /// What a group tells, and the work that followed it in one line.
    pub(super) fn told(
        view: &Agents,
        talk: &Talk,
        (at, line): (usize, usize),
        look: &Look,
        cx: &App,
    ) -> Row {
        let group = &talk.groups[at];
        let seq = group.seq();
        let above = at.checked_sub(1).map(|above| &talk.groups[above]);
        let leading = line > 0 && above.is_none();
        let has_work_before = leading
            && talk
                .frames
                .get(seq)
                .is_some_and(|held| shared(&held.entries, Share::Before).next().is_some());
        let previous = above.map(Group::time).or_else(|| {
            leading
                .then(|| talk.frames.before(seq).next().map(|held| held.frame.time))
                .flatten()
        });
        let is_the_same_day =
            has_work_before || previous.is_some_and(|time| is_on_a_day(time, group.time()));
        let starts_a_turn = !group.came_at_work && !has_work_before;
        let head = match (is_the_same_day, starts_a_turn) {
            (false, _) => {
                let now = view.record().now;
                Some((format!("told-{seq}-day"), What::Day(day(now, group.time()))))
            }
            (true, true) => Some((format!("told-{seq}-rule"), What::Rule)),
            (true, false) => None,
        };
        let mut whats: Vec<(String, What)> = head.into_iter().collect();
        let mut told = group.told.iter().map(|told| {
            let teller = Teller {
                view,
                talk,
                look,
                cx,
                seq: told.seq,
                from_moment: true,
                meta: moment_meta(told.seq, told.time),
                time: told.time,
                came_at_work: group.came_at_work,
            };
            let entries = 0..told.entries.len();
            let whats = entries.flat_map(|nth| teller.whats(nth, &told.entries));
            whats.collect::<Vec<_>>()
        });
        whats.extend(told.next().into_iter().flatten());
        let others = told.flatten().filter_map(|(_, what)| match what {
            What::Told(told) => Some(*told),
            _ => None,
        });
        let others: Vec<Told> = others.collect();
        if let Some((_, What::Told(first))) = whats.last_mut() {
            first.joined_by(others);
        }
        if let Some(folded) = folded(talk, group) {
            let ended = matches!(whats.last(), Some((_, What::Wrote(_))));
            whats.extend(ended.then(|| (format!("told-{seq}-over"), What::Rule)));
            whats.push((format!("told-{seq}-work"), folded));
        }
        let joined = Joined {
            above: line > 0 && talk.beside.pick != Some(Pick::Failed),
            below: goes_on_below(talk, line),
        };
        Row {
            id: SharedString::from(format!("told-{seq}")),
            pieces: hung(whats, joined),
        }
    }

    /// What one frame did, or as much of it as `share` says.
    pub(super) fn did(
        view: &Agents,
        talk: &Talk,
        (seq, share, line): (u64, Share, usize),
        held: &Held,
        look: &Look,
        cx: &App,
    ) -> Row {
        let teller = Teller {
            view,
            talk,
            look,
            cx,
            seq,
            time: held.frame.time,
            from_moment: false,
            meta: frame_meta(&held.frame),
            came_at_work: false,
        };
        let did = shared(&held.entries, share);
        let did = did.flat_map(|(nth, _)| teller.whats(nth, &held.entries));
        let did: Vec<(String, What)> = did.collect();
        let needs_head = !did.is_empty() && share != Share::After;
        let head = needs_head.then(|| teller.head(line)).flatten();
        let whats: Vec<_> = head.into_iter().chain(did).collect();
        let joined = Joined {
            above: line > 0,
            below: goes_on_below(talk, line),
        };
        Row {
            id: row_id(Line::Did(seq, share)),
            pieces: hung(whats, joined),
        }
    }

    pub(super) fn drawn(self, look: Look, cx: &Context<Agents>) -> Memo {
        let id = self.id.clone();
        cx.memo(id.clone(), self.clone(), move |view, _, cx| {
            let pieces = self.pieces.iter();
            let pieces: Vec<AnyElement> =
                pieces.map(|piece| piece.drawn(view, &look, cx)).collect();
            div().id(id.clone()).w_full().children(pieces)
        })
    }
}

impl Teller<'_> {
    /// What stands over a frame that no group holds: the day it was on, where that is another than
    /// the frame before it, and a rule where that one ended a turn.
    fn head(&self, line: usize) -> Option<(String, What)> {
        let follows_a_group = self
            .talk
            .groups
            .first()
            .is_some_and(|group| self.seq > group.seq());
        if follows_a_group {
            return None;
        }
        let before = self
            .talk
            .frames
            .before(self.seq)
            .next()
            .filter(|_| line > 0);
        let is_the_same_day =
            before.is_some_and(|before| is_on_a_day(before.frame.time, self.time));
        if !is_the_same_day {
            let day = day(self.view.record().now, self.time);
            return Some((format!("step-{}-day", self.seq), What::Day(day)));
        }
        let entries = before.into_iter().flat_map(|before| before.entries.iter());
        let ended = entries
            .last()
            .is_some_and(|last| matches!(last, Entry::Wrote(_)));
        ended.then(|| (format!("step-{}-rule", self.seq), What::Rule))
    }
}

fn is_on_a_day(one: u64, other: u64) -> bool {
    design::day(one) == design::day(other)
}

pub(super) fn row_id(line: Line) -> SharedString {
    SharedString::from(match line {
        Line::Told(seq) => format!("told-{seq}"),
        Line::Did(seq, share) => format!("did-{seq}-{share:?}"),
        Line::Forming => "forming".to_owned(),
    })
}

/// Whether something of the same turn stands below the row `line`.
fn goes_on_below(talk: &Talk, line: usize) -> bool {
    if talk.beside.pick == Some(Pick::Failed) {
        return false;
    }
    let below = talk.lines.iter().skip(line + 1);
    let stands = below.map(|below| match *below {
        Line::Told(seq) => {
            if talk.lines[line] == Line::Did(seq, Share::Before) {
                return Some(true);
            }
            let next = talk.group(seq);
            let goes_on = next.map(|(at, next)| {
                let above = at.checked_sub(1).map(|above| &talk.groups[above]);
                let above = above.is_some_and(|above| is_on_a_day(above.time(), next.time()));
                next.came_at_work && above
            });
            Some(goes_on.unwrap_or(false))
        }
        Line::Did(seq, share) => match talk.frames.get(seq) {
            Some(held) => {
                let drawn = shared(&held.entries, share);
                let mut drawn = drawn.filter(|(_, entry)| match entry {
                    Entry::Ended(came) => !talk.made_near(came, seq),
                    _ => true,
                });
                drawn.next().map(|_| true)
            }
            None => Some(true),
        },
        Line::Forming => Some(talk.is_asking()),
    });
    let mut stands = stands.flatten();
    stands.next().unwrap_or(false)
}

impl Where {
    fn drawn(&self, id: &str, joined: Joined, look: &Look) -> Stateful<Div> {
        let Look { ladder, theme, .. } = look;
        let line = div()
            .id(SharedString::from(id.to_owned()))
            .pt(space::SM)
            .flex()
            .items_center()
            .gap(space::XS)
            .text_type(look.sizes.small)
            .text_color(theme.muted)
            .child(design::icon(self.icon, rem(14.)).text_color(theme.faint))
            .child(design::one_line(div().min_w_0(), ladder).child(self.title.clone()));
        let line = match self.link.clone() {
            Some(link) => {
                let address = link.clone();
                design::dense(design::pressed(line.resource(address), ladder))
                    .role(Role::Link)
                    .focusable()
                    .on_click(move |_, _, cx| cx.host().open_link(&link))
            }
            None => line,
        };
        let joined = Joined {
            below: joined.above && joined.below,
            ..joined
        };
        let row = div().id(SharedString::from(format!("{id}-where")));
        row.child(rail::passed(line, joined, look))
    }
}

fn day_head(id: &str, day: &str, look: &Look) -> Stateful<Div> {
    look.inset(div().id(SharedString::from(id.to_owned())))
        .role(Role::Heading)
        .aria_level(2)
        .pt(space::LG)
        .pb(space::XS)
        .text_type(look.sizes.small)
        .text_color(look.theme.muted)
        .child(day.to_owned())
}

fn rule(look: &Look) -> Div {
    let line = div().h(px(1.)).w_full().bg(look.theme.border);
    div().py(space::SM).child(line)
}

impl Piece {
    fn drawn(&self, view: &Agents, look: &Look, cx: &mut Context<Agents>) -> AnyElement {
        let (id, joined) = (self.id.as_str(), self.joined);
        match &self.what {
            What::Day(day) => day_head(id, day, look).into_any_element(),
            What::Rule => rule(look).into_any_element(),
            What::Where(place) => place.drawn(id, joined, look).into_any_element(),
            What::Message(message) => {
                let message = message.drawn(id, joined, view, look, cx);
                message.into_any_element()
            }
            What::Told(told) => told.drawn(id, joined, view, look, cx).into_any_element(),
            What::Wrote(wrote) => {
                let wrote = told::wrote(id, (&wrote.0, wrote.1), joined, view, look, cx);
                wrote.into_any_element()
            }
            What::Nodded(emoji) => told::nodded(emoji.as_ref(), joined, look).into_any_element(),
            What::Folded(folded) => folded.drawn(joined, look, cx).into_any_element(),
            What::Thought(saying) => {
                steps::thought(id, (&saying.0, saying.1), joined, view, look, cx).into_any_element()
            }
            What::Step(step) => step.drawn(id, joined, look, cx).into_any_element(),
        }
    }
}
