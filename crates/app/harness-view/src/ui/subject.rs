//! One piece of work as a person reads it: what it is and how it stands, the newest ask with what
//! was done for it, made and answered, the asks before it a row each, and where to write to its
//! agent. An agent's own page tells its asks with the same pieces. Each is drawn as its words move.
use std::collections::BTreeMap;
use std::rc::Rc;

use conversations_contract::Resource;
use conversations_contract::document::{self, Mentions};
use conversations_contract::message::{Block, Mark, every_block};
use conversations_contract::view::called as resource_called;
use fence_view::Fences;
use harness_contract::{Asking, Place, Spot};
use view::accounts::Names;
use view::design::{Face, Ladder, LinkCard, LinkStanding, Rim, Said, Type, space};
use view::faces::Wearer;
use view::labels::Labels;
use view::prelude::*;
use view::{Div, FontWeight, Memo, Rems, Stateful, Window};
use working_view::story::{self, Asked, Step};
use working_view::{Doing, Line, steps};

use super::{opened, part_head, placeholders, toggler, waiting_as};
use crate::places::Opening;
use crate::record::{self, Drawn, Went, Words};
use crate::waits::{held_by, made_stands};
use crate::words::{Called, place_label, when};
use crate::work::{Lead, Named, Stands};
use crate::{Agents, Screen};

const FACE: Face = Face::of(32.);
const FACE_UNDER_A_FINGER: Face = Face::of(36.);
const ROW_FACE: Face = Face::of(24.);
const ROW_FACE_UNDER_A_FINGER: Face = Face::of(28.);
pub(super) const FACE_COLUMN: Rems = design::rem(36.);
pub(super) const EDGE_OF_A_CARD: Rems = design::rem(52.);
const COLUMN: Rems = design::rem(720.);
const TITLE: Type = Type::lined(17., 25.);
const MADE: usize = 3;

pub(super) fn face(ladder: &Ladder) -> Face {
    match ladder.touch {
        true => FACE_UNDER_A_FINGER,
        false => FACE,
    }
}

pub(super) fn row_face(ladder: &Ladder) -> Face {
    match ladder.touch {
        true => ROW_FACE_UNDER_A_FINGER,
        false => ROW_FACE,
    }
}

pub(super) fn inset<E: Styled>(element: E, ladder: &Ladder) -> E {
    match ladder.touch {
        true => element.px(space::BLOCK),
        false => element,
    }
}

pub(super) fn beside(face: impl IntoElement, body: Div, ladder: &Ladder) -> Div {
    design::wraps(div().flex().gap(space::MD), ladder)
        .items_start()
        .child(div().flex_none().child(face))
        .child(design::beside(body))
}

/// Words as they are drawn: what was said, and what the accounts and links in it are called.
#[derive(Clone, PartialEq)]
pub(crate) struct Text {
    words: Words,
    people: Vec<String>,
    links: BTreeMap<String, String>,
}

impl Text {
    pub(crate) fn of(words: &Words, labels: &Labels, names: &Names) -> Text {
        let spans = every_block(&words.blocks).flat_map(Block::spans);
        let people = spans
            .flat_map(|span| &span.marks)
            .filter_map(|mark| match mark {
                Mark::Mention(who) => Some(names.member(who)),
                _ => None,
            });
        let links = words.bare.iter();
        let links = links.map(|link| (link.clone(), labels.shown(link)));
        Text {
            people: people.collect(),
            links: links.collect(),
            words: words.clone(),
        }
    }

    fn document(&self, names: &Names) -> Vec<markdown::Block> {
        let said = document::read(&self.words.blocks, names, Mentions::NameOnly);
        markdown::labels::labelled(&said, &|link| self.links.get(link).cloned())
    }

    pub(crate) fn line(&self, names: &Names) -> String {
        document::on_one_line(&self.document(names))
    }

    fn whole(
        &self,
        id: String,
        names: &Names,
        fences: &Fences,
        cx: &mut App,
        theme: &Theme,
        ladder: &Ladder,
    ) -> Stateful<Div> {
        let document = self.document(names);
        let on_link: markdown::OnLink =
            Rc::new(|link: &String, _: &mut Window, cx: &mut App| cx.host().open_link(link));
        let mut fence = fences.in_document(id.clone(), &id, ladder, theme, cx);
        let drawn = match ladder.touch {
            true => markdown::phone::markdown(&id, &document, &on_link, &mut fence, ladder, theme),
            false => markdown::desktop::render_blocks(&id, &document, theme, &on_link, &mut fence),
        };
        div()
            .id(id.clone())
            .min_w_0()
            .text_type(ladder.body)
            .child(drawn)
    }
}

#[derive(Clone, PartialEq)]
struct Ask {
    wearer: Wearer,
    name: String,
    aside: String,
    said: Text,
}

#[derive(Clone, PartialEq)]
enum Asks {
    Read(Vec<Ask>),
    ToCome,
    Lost(String),
}

/// A thing the agent made for the ask.
#[derive(Clone, PartialEq)]
struct Made {
    link: String,
    label: Option<String>,
    program: String,
    stands: Option<Line>,
    unfolded: bool,
}

/// All that an ask and what came of it is drawn from.
#[derive(Clone, PartialEq)]
struct Whole {
    key: String,
    conversation: u64,
    seq: u64,
    folds: bool,
    asks: Asks,
    wearer: Wearer,
    agent: String,
    state: String,
    works: Option<(Doing, Rim)>,
    steps: Vec<Step>,
    count: Option<String>,
    is_open: bool,
    watched: bool,
    made: Vec<Made>,
    made_too: usize,
    answered: Option<String>,
    answer: Option<Text>,
}

fn key(drawn: &Drawn) -> String {
    format!("entry-{}-{}", drawn.row.id, drawn.story.seq)
}

fn asker(asked: &Asked, called: Called) -> String {
    match (&asked.name, asked.by) {
        (_, Some(account)) => called.name(account),
        (Some(name), None) => name.clone(),
        (None, None) => "harness".to_owned(),
    }
}

/// The place something was said at, where the work itself is elsewhere.
fn elsewhere(drawn: &Drawn, resource: &Resource) -> bool {
    let own = Place::of_key(&drawn.row.place);
    own.is_none_or(|own| own.resource().key() != resource.key())
}

fn asked_at(drawn: &Drawn, spot: &Spot) -> Option<String> {
    let label = spot.label.as_ref()?;
    elsewhere(drawn, &spot.resource).then(|| label.title.clone())
}

fn answered_at(record: &record::State, drawn: &Drawn, place: &Place) -> Option<String> {
    let resource = place.resource();
    if !elsewhere(drawn, &resource) {
        return None;
    }
    let asked = drawn
        .story
        .asked
        .iter()
        .filter_map(|asked| asked.at.as_ref());
    let mut there = asked.filter(|spot| spot.resource.key() == resource.key());
    let asked_there = there.find_map(|spot| Some(spot.label.as_ref()?.title.clone()));
    let named = || match place {
        Place::Channel { .. } | Place::Thread { .. } => record.room_name(place).map(str::to_owned),
        Place::Resource { .. } | Place::Part { .. } => {
            Some(design::capital(&resource_called(&resource)))
        }
    };
    asked_there.or_else(named)
}

fn timed(time: String, at: Option<String>) -> String {
    let said = [Some(time), at].into_iter().flatten();
    said.collect::<Vec<_>>().join(" · ")
}

/// How an ask stands, in the moment its words name: under way, answered, at rest before that, or over.
fn state(view: &Agents, drawn: &Drawn, now: u64, is_whole: bool) -> String {
    let story = drawn.story;
    let at = |time: u64| when(now, time, "yesterday");
    if drawn.live {
        let since = story.asked.first();
        return match since {
            Some(asked) => format!("Working since {}", at(asked.time)),
            None => "Working".to_owned(),
        };
    }
    let over = at(story.over());
    let word = match (story.answered(), drawn.rests) {
        (None, Some(Stands::Held(hold))) => {
            let held = held_by(hold, drawn.row.agent, view.called(), &view.waits);
            return format!("Waiting {held}, since {over}");
        }
        (None, Some(Stands::Failing(_))) => return format!("Stopped {over}, on an error"),
        (None, Some(Stands::Again(_))) => {
            return format!("Unanswered by its model since {over}, and asking again by itself");
        }
        (Some(_), _) => "Answered",
        (None, _) => "Finished",
    };
    let took = story.took().filter(|_| is_whole).map(steps::lasted);
    match took {
        Some(took) => format!("{word} {over}, after {took}"),
        None => format!("{word} {over}"),
    }
}

fn made_key(drawn: &Drawn) -> String {
    format!("made-{}-{}", drawn.row.id, drawn.story.seq)
}

fn program_called(link: &str) -> String {
    let link = ducklink::Link::parse(link).ok();
    let program = link.map(|link| link.program).unwrap_or_default();
    design::capital(program.rsplit('/').next().unwrap_or_default())
}

impl Whole {
    fn of(
        view: &Agents,
        record: &record::State,
        drawn: &Drawn,
        watched: bool,
        folds: bool,
    ) -> Whole {
        let Drawn {
            run,
            row,
            story,
            said,
            live,
            ..
        } = *drawn;
        let called = view.called();
        let text = |words: &Words| Text::of(words, &record.labels, called.names);
        let asks_earlier = run.asks_earlier(story);
        let asks = match (&run.lost, asks_earlier) {
            (Some(refusal), true) => Asks::Lost(design::sentence(refusal)),
            (None, true) => Asks::ToCome,
            (_, false) => {
                let asked = story.asked.iter().zip(&said.asked);
                let asks = asked.map(|(asked, words)| Ask {
                    wearer: view.faces().of(asked.by.unwrap_or(row.agent)),
                    name: asker(asked, called),
                    aside: timed(
                        when(record.now, asked.time, "Yesterday"),
                        asked.at.as_ref().and_then(|spot| asked_at(drawn, spot)),
                    ),
                    said: text(words),
                });
                Asks::Read(asks.collect())
            }
        };
        let works = live.then(|| {
            let rim = match row.asking {
                Asking::Running => Rim::Runs,
                _ => Rim::Thinks,
            };
            (record.doing(row.id), rim)
        });
        let taken = story::taken(&story.steps);
        let count =
            (!live && !asks_earlier && taken > 0).then(|| design::plural(taken, "step", "steps"));
        let made_key = made_key(drawn);
        let links: Vec<&String> = record.made(said).collect();
        let shown = match opened(view, &made_key, false) {
            true => links.len(),
            false => links.len().min(MADE),
        };
        let made = links[..shown].iter().map(|link| Made {
            label: record.labels.label(link).map(str::to_owned),
            program: program_called(link),
            stands: (record.standings.answer(link))
                .and_then(|standing| made_stands(standing, row.agent, view)),
            unfolded: opened(view, &format!("{made_key}-{link}"), false),
            link: (*link).clone(),
        });
        let answered = story.answer().filter(|_| live).map(|answer| {
            let at = answer
                .at
                .and_then(|place| answered_at(record, drawn, place));
            timed(when(record.now, answer.time, "Yesterday"), at)
        });
        Whole {
            key: key(drawn),
            conversation: row.id,
            seq: story.seq,
            folds,
            asks,
            wearer: view.faces().of(row.agent),
            agent: called.name(row.agent),
            state: state(view, drawn, record.now, !asks_earlier),
            works,
            steps: story.steps.clone(),
            count,
            is_open: opened(view, &format!("steps-{}-{}", row.id, story.seq), false),
            watched,
            made: made.collect(),
            made_too: links.len() - shown,
            answered,
            answer: said.answer.as_ref().map(text),
        }
    }

    fn row(self, fences: &Fences, cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> Memo {
        let (theme, ladder, fences) = (*theme, *ladder, fences.clone());
        let id = format!("{}-row", self.key);
        cx.memo(id.clone(), self.clone(), move |view, _, cx| {
            let asks = self.asks(view, &fences, cx, &theme, &ladder);
            let answer = self.came_of_it(view, &fences, cx, &theme, &ladder);
            let story = div()
                .max_w(COLUMN)
                .flex()
                .flex_col()
                .gap(space::BLOCK)
                .children(asks)
                .child(answer);
            inset(div().id(id), &ladder)
                .motion(design::slides())
                .py(space::BLOCK)
                .when(self.folds, |row| {
                    row.border_b_1().border_color(theme.border)
                })
                .child(story)
        })
    }

    fn asks(
        &self,
        view: &Agents,
        fences: &Fences,
        cx: &mut Context<Agents>,
        theme: &Theme,
        ladder: &Ladder,
    ) -> Vec<AnyElement> {
        let asks = match &self.asks {
            Asks::Read(asks) => asks,
            Asks::ToCome => {
                let to_come = placeholders::ask(format!("{}-ask", self.key), theme, ladder);
                return vec![to_come.into_any_element()];
            }
            Asks::Lost(refusal) => {
                let again =
                    cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.record_again(cx));
                let name = format!("{}-ask", self.key);
                let refused = design::refused(&name, refusal.clone(), ladder, theme, again);
                return vec![refused.into_any_element()];
            }
        };
        let names = view.called().names;
        let asks = asks.iter().enumerate().map(|(index, ask)| {
            let folds = (self.folds && index == 0).then(|| {
                let line = ladder.body.line_h();
                let press = design::hit(self.key.clone(), ladder.hit, line, px(0.), ladder);
                design::pressed_row(press, ladder)
                    .role(Role::Button)
                    .aria_label(format!("Fold what {} asked", ask.name))
                    .aria_expanded(true)
                    .focusable()
                    .cursor_pointer()
                    .on_click(toggler(self.key.clone(), cx))
            });
            let head = said_by(&ask.name, &ask.aside, theme, ladder)
                .relative()
                .children(folds);
            let head = match index {
                0 => told_head(&self.key, head).into_any_element(),
                _ => head.into_any_element(),
            };
            let id = format!("{}-ask-{index}", self.key);
            let words = ask.said.whole(id, names, fences, cx, theme, ladder);
            let face = design::face(ask.wearer.clone(), face(ladder), theme);
            beside(face, div().child(head).child(words), ladder).into_any_element()
        });
        asks.collect()
    }

    fn came_of_it(
        &self,
        view: &Agents,
        fences: &Fences,
        cx: &mut Context<Agents>,
        theme: &Theme,
        ladder: &Ladder,
    ) -> Div {
        let side = face(ladder);
        let worn = design::face(self.wearer.clone(), side, theme);
        let worn = match &self.works {
            Some((_, rim)) => {
                let id = format!("{}-face", self.key);
                design::rimmed(id, worn, side, Some(*rim), theme).into_any_element()
            }
            None => worn.into_any_element(),
        };
        let answer = self.answer.as_ref().map(|answer| {
            let names = view.called().names;
            let id = format!("{}-answer", self.key);
            let words = answer.whole(id, names, fences, cx, theme, ladder);
            let words = match self.watched {
                true => words.motion(design::arrives()),
                false => words,
            };
            let when = self.answered.clone().map(|when| {
                design::one_line(div(), ladder)
                    .text_type(ladder.caption)
                    .text_color(theme.muted)
                    .child(when)
            });
            div().pt(space::MD).children(when).child(words)
        });
        let body = div()
            .child(said_by(&self.agent, "", theme, ladder))
            .child(self.did(cx, theme, ladder))
            .child(design::unfolded(
                format!("{}-log", self.key),
                self.log(cx, theme, ladder),
            ))
            .children(self.made(cx, theme, ladder))
            .children(answer);
        beside(worn, body, ladder)
    }

    fn did(&self, cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
        let key = format!("steps-{}-{}", self.conversation, self.seq);
        let state = design::one_line(div(), ladder)
            .text_type(ladder.secondary)
            .text_color(match self.works {
                Some(_) => theme.agent,
                None => theme.muted,
            })
            .child(self.state.clone());
        let did = div().id(SharedString::from(key.clone())).child(state);
        let (did, says) = match (&self.works, &self.count) {
            (Some((doing, _)), _) => {
                let (watched, open) = (self.watched, self.is_open);
                let steps = steps::under_way(&self.steps, doing, watched, open, theme, ladder);
                let said = steps::under_way_said(&self.steps, doing, open);
                (did.child(div().pt(space::XS).child(steps)), said)
            }
            (None, Some(count)) => {
                let id = format!("{key}-count");
                let folded = steps::folded(id, count.clone(), self.is_open, theme, ladder);
                (did.child(folded), vec![count.clone()])
            }
            (None, None) => return did,
        };
        design::pressed_row(did, ladder)
            .role(Role::Button)
            .aria_label(design::heard([self.state.clone()].into_iter().chain(says)))
            .aria_expanded(self.is_open)
            .focusable()
            .cursor_pointer()
            .on_click(toggler(key, cx))
    }

    fn log(&self, cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> Option<Div> {
        if !self.is_open {
            return None;
        }
        let conversation = self.conversation;
        let press = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.go(Screen::Thread(conversation), cx)
        });
        let id = SharedString::from(format!("{}-conversation", self.key));
        let open = design::pressed_row(steps::log(id, theme, ladder), ladder)
            .min_h(ladder.hit)
            .role(Role::Button)
            .focusable()
            .cursor_pointer()
            .on_click(press);
        let all = self.works.is_none();
        let all = all.then(|| steps::all(&self.steps, theme, ladder));
        Some(div().children(all).child(open))
    }

    fn made(&self, cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> Option<Div> {
        if self.made.is_empty() {
            return None;
        }
        let every = format!("made-{}-{}", self.conversation, self.seq);
        let cards = self.made.iter().enumerate().map(|(index, made)| {
            let id = format!("{}-made-{index}", self.key);
            let toggle = toggler(format!("{every}-{}", made.link), cx);
            let paned = made.link.clone();
            let open = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                cx.host().open_link_beside(&paned);
            };
            let standing = made.stands.as_ref().map(|line| LinkStanding {
                line: working_view::line(format!("{id}-stands"), line, None, theme, ladder)
                    .into_any_element(),
                words: line.words(),
                moved: None,
            });
            let card = LinkCard {
                link: &made.link,
                label: made.label.as_deref(),
                caption: Some(&made.program),
                standing,
                unfolded: made.unfolded,
                whole: false,
                arriving: false,
                slim: false,
                frame_h: |size| size.height / 3.,
            };
            design::link_card(&id, card, ladder, theme, toggle, open)
        });
        let cards: Vec<_> = cards.collect();
        let too = (self.made_too > 0).then(|| {
            let label = format!("Show {} more", self.made_too);
            let id = SharedString::from(format!("{}-made-more", self.key));
            let more = design::button(id, label, ladder, theme, toggler(every.clone(), cx));
            div().flex().child(more.kind(design::Kind::Quiet))
        });
        let made = div().pt(space::SM).flex().flex_col().gap(space::XS);
        Some(made.children(cards).children(too))
    }
}

fn told_head(key: &str, line: Div) -> Stateful<Div> {
    part_head(SharedString::from(format!("{key}-head")), line).aria_level(3)
}

fn said_by(name: &str, aside: &str, theme: &Theme, ladder: &Ladder) -> Div {
    design::tall(div(), ladder.body.line_h(), ladder)
        .flex()
        .items_baseline()
        .gap(space::SM)
        .map(|line| design::wraps(line, ladder))
        .child(
            design::one_line(div().min_w_0(), ladder)
                .text_type(ladder.body)
                .font_weight(FontWeight::SEMIBOLD)
                .child(name.to_owned()),
        )
        .child(
            design::one_line(div().min_w_0(), ladder)
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(aside.to_owned()),
        )
}

/// An ask before the newest: who asked, its words and its answer, a line each.
#[derive(Clone, PartialEq)]
struct Row {
    key: String,
    wearer: Wearer,
    who: String,
    when: String,
    ask: Option<Text>,
    answer: Option<Text>,
}

impl Row {
    fn of(view: &Agents, record: &record::State, drawn: &Drawn) -> Row {
        let called = view.called();
        let text = |words: &Words| Text::of(words, &record.labels, called.names);
        let agent = called.name(drawn.row.agent);
        let first = drawn.story.asked.first();
        let by = first.and_then(|asked| asked.by).unwrap_or(drawn.row.agent);
        let who = match first {
            Some(asked) => format!("{} asked {agent}", asker(asked, called)),
            None => agent,
        };
        Row {
            key: key(drawn),
            wearer: view.faces().of(by),
            who,
            when: when(record.now, drawn.story.over(), "Yesterday"),
            ask: drawn.said.asked.first().map(text),
            answer: drawn.said.answer.as_ref().map(text),
        }
    }

    fn row(self, cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> Memo {
        let (theme, ladder) = (*theme, *ladder);
        let id = format!("{}-row", self.key);
        cx.memo(id.clone(), self.clone(), move |view, _, cx| {
            let row = self.drawn(view.called().names, &theme, &ladder);
            let row = row.on_click(toggler(self.key.clone(), cx));
            let head = told_head(&self.key, div()).child(row);
            div().id(id).motion(design::slides()).child(head)
        })
    }

    fn drawn(&self, names: &Names, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
        let raised = theme.surface;
        let small = |words: String| div().truncate().text_type(ladder.secondary).child(words);
        let who = design::one_line(design::beside(div()), ladder)
            .text_type(ladder.secondary)
            .child(self.who.clone());
        let head = design::wraps(div().flex().gap(space::MD), ladder)
            .items_baseline()
            .text_color(theme.muted)
            .child(who)
            .child(
                div()
                    .flex_none()
                    .text_type(ladder.caption)
                    .child(self.when.clone()),
            );
        let ask = self.ask.as_ref().map(|ask| ask.line(names));
        let answer = self.answer.as_ref().map(|answer| answer.line(names));
        let heard = [Some(self.who.clone()), Some(self.when.clone())];
        let heard = heard.into_iter().chain([ask.clone(), answer.clone()]);
        let heard = design::heard(heard.flatten());
        let ask = ask.map(|ask| div().truncate().text_type(ladder.body).child(ask));
        let answer = answer.map(|answer| small(answer).text_color(theme.muted));
        let words = div()
            .pb(space::MD)
            .border_b_1()
            .border_color(theme.border)
            .child(head)
            .children(ask)
            .children(answer);
        let face = design::face(self.wearer.clone(), row_face(ladder), theme);
        let face = div().w(FACE_COLUMN).flex().justify_center().child(face);
        let row = inset(div().id(SharedString::from(self.key.clone())), ladder)
            .pt(space::MD)
            .min_h(ladder.hit)
            .hover(move |style| style.bg(raised));
        design::pressed_row(row, ladder)
            .role(Role::Button)
            .aria_label(heard)
            .aria_expanded(false)
            .focusable()
            .cursor_pointer()
            .child(beside(face, words, ladder))
    }
}

/// What was asked and answered, a part of its own: a step an agent takes draws it and nothing else.
/// Under an agent's shelves it is not drawn while it tells of nothing.
pub(super) fn recorded(
    under_shelves: bool,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    const ID: &str = "recorded";
    let (theme, ladder) = (*theme, *ladder);
    let recorded = cx.part(ID, move |view, _, cx| {
        let record = view.record();
        let is_told = !under_shelves || !record.recorded.is_empty();
        let told = is_told.then(|| told(view, &record, cx, &theme, &ladder));
        div().id(ID).flex().flex_col().children(told)
    });
    recorded.into_any_element()
}

fn told(
    view: &Agents,
    record: &record::State,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let not_yet = {
        let work = view.work();
        waiting_as(
            placeholders::work,
            "record",
            &work.opened,
            cx,
            theme,
            ladder,
        )
    };
    if let Some(shown) = not_yet {
        return shown;
    }
    if let Some(refusal) = record.refusal(&record.recorded) {
        let again = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.record_again(cx));
        let refusal = design::sentence(refusal);
        return design::refused("record", refusal, ladder, theme, again).into_any_element();
    }
    let (all, more) = record.drawn();
    if all.is_empty() {
        return match record.unread() {
            true => placeholders::work("record-loading".into(), theme, ladder).into_any_element(),
            false => design::empty_state(
                "record-empty",
                "bot",
                "Nothing asked yet",
                "What it is asked and what comes of it shows here.",
                ladder,
                theme,
            )
            .into_any_element(),
        };
    }
    let of_one_work = view.active_screen() == Screen::Subject;
    let live = all.iter().take_while(|drawn| drawn.live).count();
    let leads = match of_one_work {
        true => live.max(1),
        false => live,
    };
    let (leads, before) = all.split_at(leads);
    let story = |drawn: &Drawn, folds: bool| {
        let went = Went {
            steps: story::taken(&drawn.story.steps),
            live: drawn.live,
        };
        let went = (record.went).row((drawn.row.id, drawn.story.seq), went, cx);
        let watched = went.is_some_and(|went| went.from.live);
        let is_whole = !folds || opened(view, &key(drawn), false);
        match is_whole {
            true => Whole::of(view, record, drawn, watched, folds).row(
                &record.fences,
                cx,
                theme,
                ladder,
            ),
            false => Row::of(view, record, drawn).row(cx, theme, ladder),
        }
    };
    let leads: Vec<Memo> = leads.iter().map(|drawn| story(drawn, false)).collect();
    let before: Vec<Memo> = before.iter().map(|drawn| story(drawn, true)).collect();
    let working = (!of_one_work && live > 0)
        .then(|| super::work::heading("record-live", "Working now", theme, ladder));
    let before_that = (!leads.is_empty() && !before.is_empty()).then(|| {
        design::section_head("record-answered", "Before that", ladder, theme)
            .motion(design::slides())
            .when(!ladder.touch, |head| head.px_0().border_t_1())
            .border_b_1()
            .border_color(theme.border)
    });
    let earlier = match (record.reads_earlier(), more) {
        (true, _) => {
            let asks = placeholders::asks("record-earlier".into(), theme, ladder);
            Some(asks.into_any_element())
        }
        (false, true) => {
            let press =
                cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.record_earlier(cx));
            let more = design::button("record-more", "Show earlier", ladder, theme, press);
            let more = div()
                .py(space::XS)
                .flex()
                .child(more.kind(design::Kind::Quiet));
            Some(inset(more, ladder).into_any_element())
        }
        (false, false) => None,
    };
    let told = of_one_work.then(|| {
        let subject = view.subject.as_deref().unwrap_or_default();
        let landed = landed(view, record, &all);
        (view.told_of_an_answer).tells(format!("work-told-{subject}"), landed, cx)
    });
    div()
        .id("record")
        .relative()
        .flex()
        .flex_col()
        .children(told)
        .children(working)
        .children(leads)
        .children(before_that)
        .children(before)
        .children(earlier)
        .into_any_element()
}

fn landed(view: &Agents, record: &record::State, drawn: &[Drawn]) -> Option<Said> {
    let over = drawn.iter().filter(|drawn| !drawn.live);
    let last = over.max_by_key(|drawn| drawn.story.over())?;
    let called = view.called();
    let line = |words: &Words| Text::of(words, &record.labels, called.names).line(called.names);
    let stands = state(view, last, record.now, false);
    let stands = format!("{}: {stands}", called.name(last.row.agent));
    let answer = last.said.answer.as_ref().map(line);
    let said = design::heard([Some(stands), answer].into_iter().flatten());
    Some(Said::polite(said).numbered(last.story.over()))
}

pub(crate) fn page(cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    const ID: &str = "work-subject";
    let (theme, ladder) = (*theme, *ladder);
    let subject = cx.part(ID, move |_, _, cx| {
        let bar = (!ladder.touch).then(|| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(super::back("work-back", "Work".into(), cx, &theme, &ladder))
                .child(write(cx, &theme, &ladder))
        });
        div()
            .id(ID)
            .flex()
            .flex_col()
            .children(bar)
            .child(head(cx, &theme, &ladder))
            .child(recorded(false, cx, &theme, &ladder))
    });
    subject.into_any_element()
}

/// All that the head of a piece of work is drawn from.
#[derive(Clone, PartialEq)]
struct Head {
    title: String,
    in_a_room: bool,
    stands: String,
    now: Option<Text>,
    link: Option<String>,
}

fn kind(view: &Agents, lead: &Lead) -> (bool, Option<String>) {
    let Some(place) = &lead.place else {
        return (false, None);
    };
    let (channel, threaded) = match place {
        Place::Channel { channel } => (channel, false),
        Place::Thread { channel, .. } => (channel, true),
        Place::Resource { .. } | Place::Part { .. } => {
            let resource = place.resource();
            let is_numbered = resource.id.parse::<u64>().is_ok();
            let kind = match is_numbered {
                true => resource_called(&resource),
                false => resource.kind,
            };
            return (false, Some(design::capital(&kind)));
        }
    };
    let called = view.called();
    let room = match chat_contract::is_direct(channel) {
        true => return (true, Some(place_label(lead.agent, place, called))),
        false => called.room(channel),
    };
    let room = room.unwrap_or_else(|| "a chat room".to_owned());
    let kind = match threaded {
        true => format!("A thread in {room}"),
        false => design::capital(&room),
    };
    (true, Some(kind))
}

/// How far the thing the work is about is, in its program's words: its end or the stage it is at,
/// but for what it waits on, which is said of the work whole.
fn how_far(record: &record::State) -> Option<String> {
    use store::standings::{Stage, Standing};
    let about = record.about.as_deref()?;
    if let Some(progress) = record.progress.answer(about) {
        let over = progress.over.as_ref().map(|over| over.word.clone());
        let stage = progress.stages.get(progress.at as usize);
        let said = over.or_else(|| stage.map(|stage| stage.name.clone()));
        if said.is_some() {
            return said;
        }
    }
    let Standing { stage, .. } = record.standings.answer(about)?;
    match stage {
        Stage::Unstarted { word } | Stage::Over { word, .. } => Some(word.clone()),
        Stage::UnderWay => Some("Under way".to_owned()),
        Stage::Waiting { .. } => None,
    }
}

/// What the piece of work waits for, or that it stopped.
fn rests(view: &Agents, record: &record::State, agent: u64) -> Option<String> {
    match record.stands.as_ref()? {
        Stands::Held(hold) => {
            let held = held_by(hold, agent, view.called(), &view.waits);
            Some(format!("Waiting {held}"))
        }
        Stands::Failing(_) => Some("Stopped on an error".to_owned()),
        Stands::Again(_) => Some("Asking its model again by itself".to_owned()),
        Stands::Working | Stands::Stopped | Stands::Said(..) | Stands::Answered => None,
    }
}

impl Head {
    fn of(view: &Agents, named: Named, lead: &Lead) -> Head {
        let record = view.record();
        let (in_a_room, kind) = kind(view, lead);
        let stands = [kind, how_far(&record), rests(view, &record, lead.agent)];
        let now = record.now_said();
        let names = view.called().names;
        Head {
            title: view.subject_title(),
            in_a_room,
            stands: stands.into_iter().flatten().collect::<Vec<_>>().join(" · "),
            now: now.map(|now| Text::of(&now, &record.labels, names)),
            link: named.link,
        }
    }

    fn drawn(
        &self,
        id: &'static str,
        names: &Names,
        fences: &Fences,
        cx: &mut App,
        theme: &Theme,
        ladder: &Ladder,
    ) -> Stateful<Div> {
        let title = design::heading("work-title", self.title.clone(), 1, theme).text_type(TITLE);
        let glyph = self
            .in_a_room
            .then(|| design::icon("hash", ladder.icon_row).text_color(theme.muted));
        let stands = div()
            .id("work-stands")
            .flex()
            .items_center()
            .gap(space::XS)
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .children(glyph)
            .child(design::one_line(div().min_w_0(), ladder).child(self.stands.clone()));
        let now = self.now.as_ref().map(|now| {
            let words = now.whole("work-now".into(), names, fences, cx, theme, ladder);
            words.max_w(COLUMN).pt(space::MD)
        });
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(space::XXS)
            .child(title)
            .child(stands);
        let link = self.link.clone();
        let opens = link.map(|link| {
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| cx.host().open_link(&link)
        });
        let head = div().flex().gap(space::LG).child(words);
        let all = inset(div().id(id), ladder)
            .py(space::LG)
            .border_b_1()
            .border_color(theme.border);
        match (opens, ladder.touch) {
            (Some(opens), true) => {
                let under = div().id("work-open").absolute().inset_0();
                let open = design::pressed_row(under, ladder)
                    .role(Role::Button)
                    .aria_label(format!("Open {}", self.title))
                    .focusable()
                    .on_click(opens);
                all.relative()
                    .child(open)
                    .child(head.items_center().child(design::chevron(ladder, theme)))
                    .children(now)
            }
            (Some(opens), false) => {
                let open = design::button("work-open", "Open", ladder, theme, opens);
                let open = open.kind(design::Kind::Outline);
                all.child(head.items_start().child(open)).children(now)
            }
            (None, _) => all.child(head).children(now),
        }
    }
}

fn head(cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> Memo {
    const ID: &str = "work-head";
    let (theme, ladder) = (*theme, *ladder);
    cx.part("work-headed", move |view, _, cx| {
        let headed = div().id("work-headed");
        let comes = {
            let work = view.work();
            let reads = matches!(work.opened, Loadable::Idle | Loadable::Loading(_));
            let is_here = view.subject_lead().is_some();
            let names = matches!(*work.names, Loadable::Idle | Loadable::Loading(_));
            reads || (is_here && names)
        };
        if comes {
            return headed.child(placeholders::head(ID, &theme, &ladder));
        }
        let Some(lead) = view.subject_lead() else {
            return headed;
        };
        let named = view.subject_named().unwrap_or_default();
        let head = Head::of(view, named, &lead);
        let fences = view.record().fences.clone();
        headed.child(cx.memo(ID, head.clone(), move |view, _, cx| {
            head.drawn(ID, view.called().names, &fences, cx, &theme, &ladder)
        }))
    })
}

/// Where a person writes to the agent at work here: where it was last asked, else the thing itself.
pub(crate) fn write(cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> Memo {
    const ID: &str = "work-write";
    let (theme, ladder) = (*theme, *ladder);
    cx.part(ID, move |view, _, _| {
        let write = div().id(ID).flex_none();
        let asked = {
            let record = view.record();
            let at = record.asked_at().and_then(Opening::said_at);
            at.and_then(|at| at.link(&view.chain))
        };
        let named = view.subject_named().and_then(|named| named.link);
        let lead = view.subject_lead();
        let (Some(link), Some(lead)) = (asked.or(named), lead) else {
            return write;
        };
        let label = format!("Write to {}", view.called().name(lead.agent));
        let opens = move |_: &ClickEvent, _: &mut Window, cx: &mut App| cx.host().open_link(&link);
        match ladder.touch {
            true => write
                .px(space::LG)
                .py(space::SM)
                .border_t_1()
                .border_color(theme.border)
                .child(foot(label, opens, &theme, &ladder)),
            false => {
                let button = design::button("work-write-to", label, &ladder, &theme, opens);
                write.child(button.kind(design::Kind::Outline))
            }
        }
    })
}

fn foot(
    label: String,
    opens: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let foot = div()
        .id("work-write-to")
        .min_h(ladder.hit)
        .px(space::LG)
        .flex()
        .items_center()
        .gap(space::MD)
        .border_1()
        .border_color(theme.border_strong)
        .text_type(ladder.body)
        .text_color(theme.muted);
    design::pressed(foot, ladder)
        .role(Role::Button)
        .aria_label(label.clone())
        .focusable()
        .on_click(opens)
        .child(design::one_line(div().flex_1().min_w_0(), ladder).child(label))
        .child(design::icon("arrow-up-right", ladder.icon_row).text_color(theme.muted))
}
