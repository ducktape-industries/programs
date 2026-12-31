//! Every step of a conversation, a row each: what was said to its agent, what that wrote, and each
//! call with what came back folded into it. A row is drawn from what it shows alone, so a step taken
//! next draws none of those above it.
use harness_contract::{Partial, Place, Said};
use view::design::{Face, Ladder, Orientation, rem, space};
use view::faces::Wearer;
use view::prelude::*;
use view::{Div, FontWeight, Memo, Paged, Rems, Stateful, Window};
use working_view::kind_drawn_as;

use super::about::asker;
use super::before::{day, said_by};
use super::call::Made;
use super::{Look, payload_beside, said_in, to_come};
use crate::Agents;
use crate::entries::{Entry, Voice, described_step, named};
use crate::moments::is_to_come;
use crate::page::Pick;
use crate::talk::{Row, Talk};
use crate::ui::said::Text;
use crate::ui::{copy_chip, opened, placeholders, thread_to_come, toggler};
use crate::words::{flow_failed, flow_words, steps};

const PAGE: &str = "conversation-record";
const FORMING: &str = "record-forming";
const COLUMN: Rems = rem(32.);
const FACE: Face = Face::of(20.);
const GLYPH: Rems = rem(16.);
const CHIP: Rems = rem(32.);
const PICKS: [(Pick, Words, &str); 3] = [
    (Pick::All, crate::sentences::all, "all"),
    (
        Pick::Messages,
        crate::sentences::asked_and_answered,
        "messages",
    ),
    (Pick::Failed, crate::sentences::failed, "failed"),
];

/// What stands before a row.
#[derive(Clone, PartialEq)]
enum Mark {
    Face(Wearer),
    Icon(&'static str),
}

/// Some words, and whose they are.
#[derive(Clone, PartialEq)]
struct Spoken {
    mark: Mark,
    name: String,
    aside: String,
    said: Text,
    is_quiet: bool,
    is_open: bool,
    copied: Option<design::Answered>,
}

#[derive(Clone, PartialEq)]
enum Part {
    Said(Box<Spoken>),
    Made(Made),
}

#[derive(Clone, PartialEq)]
struct Drawn {
    row: Row,
    conversation: u64,
    day: Option<String>,
    parts: Vec<Part>,
}

fn spoken(view: &Agents, talk: &Talk, voice: &Voice, said: Text) -> Spoken {
    let record = view.record();
    let agent = talk.shown().map(|shown| shown.thread.agent);
    let its = || match agent {
        Some(agent) => (
            Mark::Face(view.faces().of(agent)),
            view.called().name(agent),
        ),
        None => (Mark::Icon("bot"), String::new()),
    };
    let ((mark, name), aside, is_quiet) = match voice {
        Voice::Heard { by, name, at } => {
            let (wearer, name) = asker(view, *by, name.as_ref());
            let place = at.as_ref().map(|at| said_in(view, &record, at));
            ((Mark::Face(wearer), name), place, false)
        }
        Voice::Posted { at } => {
            let at = at.as_ref().map(Place::resource);
            let place = at.map(|at| said_in(view, &record, &at));
            (its(), place, false)
        }
        Voice::Wrote => (its(), None, false),
        Voice::Thought => ((Mark::Icon("brain"), say!(thinking).to_owned()), None, true),
        Voice::Summed => {
            let name = say!(summed_up_all_that_was).to_owned();
            ((Mark::Icon("archive"), name), None, true)
        }
        Voice::Noted => ((Mark::Icon("info"), say!(note).to_owned()), None, true),
    };
    Spoken {
        mark,
        name,
        aside: aside.unwrap_or_default(),
        said,
        is_quiet,
        is_open: false,
        copied: None,
    }
}

impl Drawn {
    fn of(view: &Agents, talk: &Talk, row: Row, cx: &App) -> Drawn {
        let record = view.record();
        let names = view.called().names;
        let parts = row
            .entries
            .iter()
            .enumerate()
            .map(|(at, entry)| match entry {
                Entry::Called(call) => Part::Made(Made::of(view, talk, call, &row.meta, cx)),
                Entry::Said(voice, words) => {
                    let said = Text::of(words, &record.labels, names);
                    let was_read = talk.saw_written(row.seq);
                    let is_open = opened(view, &key(talk.id, row.seq, at), was_read);
                    Part::Said(Box::new(Spoken {
                        is_open,
                        copied: view.answers.of(&row.meta, cx).filter(|_| is_open),
                        ..spoken(view, talk, voice, said)
                    }))
                }
            });
        Drawn {
            parts: parts.collect(),
            conversation: talk.id,
            day: row.starts_a_day.then(|| day(record.now, row.time)),
            row,
        }
    }

    fn row(self, look: Look, cx: &Context<Agents>) -> Memo {
        let id = SharedString::from(format!("step-{}", self.row.seq));
        cx.memo(id.clone(), self.clone(), move |view, _, cx| {
            self.drawn(id.clone(), view, &look, cx)
        })
    }

    fn drawn(
        &self,
        id: SharedString,
        view: &Agents,
        look: &Look,
        cx: &mut Context<Agents>,
    ) -> Stateful<Div> {
        let day = self.day.clone().map(|day| {
            look.inset(div().id(SharedString::from(format!("{id}-day"))))
                .role(Role::Heading)
                .aria_level(2)
                .pt(space::LG)
                .pb(space::XS)
                .text_type(look.sizes.small)
                .font_weight(FontWeight::MEDIUM)
                .text_color(look.theme.muted)
                .child(day)
        });
        let entries = self.row.entries.iter().zip(&self.parts).enumerate();
        let entries = entries.filter_map(|(at, (entry, part))| {
            let id = format!("{id}-{at}");
            match (entry, part) {
                (Entry::Called(call), Part::Made(made)) => {
                    let icon = kind_drawn_as(call.kind);
                    let title = design::one_line(design::beside(div()), &look.ladder)
                        .text_type(look.sizes.words)
                        .font_weight(FontWeight::MEDIUM)
                        .child(call.doing.clone());
                    let line = Line {
                        id: id.clone(),
                        mark: &Mark::Icon(icon),
                        title,
                        time: self.row.time,
                        is_refused: made.is_refused(),
                        is_open: made.is_open(),
                        named: call.doing.clone(),
                        words: made.line(call),
                    };
                    let (says, held) = (made.says(call, look), made.held(&id, call, look, cx));
                    let pressed = call.clone();
                    let unfold = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                        view.unfold_call(&pressed, cx);
                    });
                    Some(line.drawn(says, held, look, unfold))
                }
                (Entry::Said(..), Part::Said(spoken)) => {
                    let line = Line {
                        id: id.clone(),
                        mark: &spoken.mark,
                        title: said_by(&spoken.name, &spoken.aside, look),
                        time: self.row.time,
                        is_refused: false,
                        is_open: spoken.is_open,
                        named: spoken.named(),
                        words: spoken.line(view),
                    };
                    let words = spoken.words(&id, view, look, cx);
                    let (says, whole) = match spoken.is_open {
                        true => (None, words),
                        false => (words, None),
                    };
                    let held = spoken.is_open.then(|| {
                        let meta = copy_chip(
                            format!("{id}-meta"),
                            self.row.meta.clone(),
                            spoken.copied,
                            cx,
                            &look.theme,
                            &look.ladder,
                        );
                        let meta = div().flex().child(meta);
                        div().pb(space::XS).children(whole).child(meta)
                    });
                    let unfold = toggler(key(self.conversation, self.row.seq, at), cx);
                    Some(line.drawn(says, held, look, unfold))
                }
                _ => None,
            }
        });
        let entries: Vec<Stateful<Div>> = entries.collect();
        div().id(id).w_full().children(day).children(entries)
    }
}

fn key(conversation: u64, seq: u64, at: usize) -> String {
    format!("said-{conversation}-{seq}-{at}")
}

impl Spoken {
    fn named(&self) -> String {
        match self.aside.is_empty() {
            true => self.name.clone(),
            false => format!("{}, {}", self.name, self.aside),
        }
    }

    fn line(&self, view: &Agents) -> String {
        let line = (!self.is_open).then(|| self.said.line(view.called().names));
        line.unwrap_or_default()
    }

    fn words(&self, id: &str, view: &Agents, look: &Look, cx: &mut Context<Agents>) -> Option<Div> {
        let Look {
            sizes,
            ladder,
            theme,
            ..
        } = look;
        let names = view.called().names;
        let line = self.said.line(names);
        if line.is_empty() {
            return None;
        }
        let words = div()
            .min_w_0()
            .text_type(sizes.words)
            .text_color(match self.is_quiet {
                true => theme.muted,
                false => theme.foreground,
            });
        if !self.is_open {
            return Some(words.line_clamp(3).child(line));
        }
        let read = (names, &view.fences);
        let id = format!("{id}-whole");
        Some(words.child(self.said.whole(id, sizes.words, read, cx, theme, ladder)))
    }
}

/// How a row lies: its mark, its title with the time and what it says under that, all one press that
/// unfolds what is held under it. Words that are read whole are held too, since their links are
/// presses of their own. It is named by its title, the time and `Refused`, and `words`, what it says
/// under them, is its description, since drawing cuts it and a name would be read through.
struct Line<'a> {
    id: String,
    mark: &'a Mark,
    title: Div,
    time: u64,
    is_refused: bool,
    is_open: bool,
    named: String,
    words: String,
}

impl Line<'_> {
    fn drawn(
        self,
        says: Option<Div>,
        held: Option<Div>,
        look: &Look,
        unfold: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        let Look {
            sizes,
            ladder,
            theme,
            ..
        } = look;
        let ink = match self.is_refused {
            true => theme.danger,
            false => theme.muted,
        };
        let mark = match self.mark {
            Mark::Face(wearer) => design::face(wearer.clone(), FACE, theme).into_any_element(),
            Mark::Icon(icon) => design::icon(icon, GLYPH).text_color(ink).into_any_element(),
        };
        let small = || div().flex_none().text_type(sizes.small).text_color(ink);
        let refused = self.is_refused.then(|| small().child(say!(refused)));
        let time = design::clock(self.time);
        let state = self.is_refused.then(|| say!(refused).to_owned());
        let named = [self.named, time.clone()].into_iter().chain(state);
        let (named, words) = (design::heard(named), design::heard([self.words]));
        let head = design::wraps(div().flex(), ladder)
            .items_baseline()
            .gap_x(space::SM)
            .child(self.title)
            .children(refused)
            .child(small().text_color(theme.muted).child(time));
        let id = self.id;
        let press = look
            .inset(div().id(SharedString::from(format!("{id}-press"))))
            .min_h(ladder.hit)
            .py(space::SM)
            .flex()
            .child(div().flex_none().w(COLUMN).pt(space::HAIR).child(mark))
            .child(div().flex_1().min_w_0().child(head).children(says));
        let press = design::pressed_row(press, ladder)
            .role(Role::Button)
            .aria_label(named)
            .when(!words.is_empty(), |press| press.aria_description(words))
            .aria_expanded(self.is_open)
            .focusable()
            .on_click(unfold);
        let held = held.map(|held| look.inset(div()).child(div().pl(COLUMN).child(held)));
        let rule = div()
            .absolute()
            .bottom_0()
            .left(look.left + COLUMN)
            .right_0()
            .h(px(1.))
            .bg(theme.border);
        div()
            .id(SharedString::from(id.clone()))
            .relative()
            .w_full()
            .child(press)
            .child(design::unfolded(format!("{id}-unfolded"), held))
            .child(rule)
    }
}

fn picks(view: &Agents, look: &Look, cx: &mut Context<Agents>) -> Div {
    let picked = view.on_page.pick;
    let at = PICKS.iter().position(|(pick, ..)| *pick == picked);
    let at = at.unwrap_or(0);
    let group = design::composite("record-picks", Role::RadioGroup, say!(what_is_shown))
        .orientation(Orientation::Horizontal)
        .wrap()
        .active(at, PICKS.len())
        .on_move(cx.processor(|view: &mut Agents, index: usize, _, cx| {
            view.pick(PICKS[index].0, cx);
        }));
    let items = group.items();
    let chips = PICKS
        .into_iter()
        .enumerate()
        .map(|(index, (_, label, name))| {
            let is_picked = index == at;
            let press = chip_press(format!("record-pick-{name}"), look)
                .aria_label(label)
                .aria_toggled(is_picked.into())
                .on_click(items.click(index));
            let press = items.placed(index, press, Role::RadioButton);
            chip(is_picked, look).child(label).child(press)
        });
    let chips: Vec<Div> = chips.collect();
    let whose = whose(view, look, cx);
    look.inset(div())
        .flex_none()
        .py(space::MD)
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::SM)
        .child(
            design::wraps(group.build().flex(), &look.ladder)
                .gap(space::SM)
                .children(chips),
        )
        .children(whose)
}

fn chip(is_picked: bool, look: &Look) -> Div {
    let theme = &look.theme;
    design::tall(div().relative(), CHIP, &look.ladder)
        .px(space::MD)
        .flex()
        .flex_none()
        .items_center()
        .gap(space::XS)
        .border_1()
        .border_color(theme.border)
        .text_type(look.sizes.small)
        .font_weight(FontWeight::MEDIUM)
        .text_color(match is_picked {
            true => theme.foreground,
            false => theme.muted,
        })
        .when(is_picked, |chip| chip.bg(theme.surface_raised))
}

fn chip_press(id: String, look: &Look) -> Stateful<Div> {
    let ladder = &look.ladder;
    let press = design::hit(SharedString::from(id), ladder.hit, CHIP, px(1.), ladder);
    design::pressed(press, ladder)
}

fn whose(view: &Agents, look: &Look, cx: &mut Context<Agents>) -> Vec<Div> {
    let read = view.conversation_read();
    let agents: Vec<(u64, u64)> = {
        let record = view.record();
        let page = record.page_lead_first().into_iter();
        page.map(|(conversation, bearing)| (conversation, bearing.row.agent))
            .collect()
    };
    if agents.len() < 2 {
        return Vec::new();
    }
    let chips = agents.iter().map(|(conversation, agent)| {
        let (conversation, agent) = (*conversation, *agent);
        let namesakes = agents.iter().filter(|(_, other)| *other == agent).count();
        let name = view.called().name(agent);
        let name = match namesakes {
            1 => name,
            _ => format!("{name} {conversation}"),
        };
        let is_read = read == Some(conversation);
        let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.read_of_another(conversation, cx);
        });
        let face = design::face(view.faces().of(agent), FACE, &look.theme);
        let press = chip_press(format!("record-of-{conversation}"), look)
            .role(Role::Button)
            .aria_toggled(is_read.into())
            .aria_label(say!(read_what_name_did, name))
            .focusable()
            .on_click(open);
        chip(is_read, look).child(face).child(name).child(press)
    });
    chips.collect()
}

fn stretch(view: &Agents, look: &Look, cx: &mut Context<Agents>) -> Option<Div> {
    let Pick::Stretch(stretch) = view.on_page.pick else {
        return None;
    };
    let Look {
        sizes,
        ladder,
        theme,
        ..
    } = look;
    let (from, to) = (design::clock(stretch.from), design::clock(stretch.to));
    let said = say!(from_to_to_steps, from, to, steps = steps(stretch.leg.steps));
    let all = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.show_all(cx));
    let show = div()
        .id("record-show-all")
        .flex_none()
        .min_h(ladder.hit)
        .flex()
        .items_center()
        .text_color(theme.muted);
    let show = design::pressed(show, ladder)
        .role(Role::Button)
        .focusable()
        .on_click(all)
        .child(say!(show_all));
    Some(
        design::wraps(look.inset(div()), ladder)
            .flex_none()
            .flex()
            .items_center()
            .gap_x(space::MD)
            .text_type(sizes.small)
            .child(
                design::beside(div().id("record-stretch"))
                    .font_weight(FontWeight::MEDIUM)
                    .child(said),
            )
            .child(show),
    )
}

fn none_of_them(view: &Agents, look: &Look, cx: &mut Context<Agents>) -> Option<AnyElement> {
    const NAME: &str = "record-moments";
    let Look { ladder, theme, .. } = look;
    let talk = view.talk()?;
    let moments = talk.moments.as_ref()?;
    if is_to_come(moments.rows()) {
        let words = match view.on_page.pick {
            Pick::Failed => say!(what_failed_shows_here_once),
            _ => {
                say!(what_was_asked_and_answered)
            }
        };
        let title = say!(still_being_read_through);
        let to_come = design::empty_state("record-to-come", "clock", title, words, ladder, theme);
        return Some(to_come.into_any_element());
    }
    if !moments.rows().is_empty() {
        return None;
    }
    if let Some(refusal) = moments.failed().or(moments.refused()) {
        let again = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.read_again(cx));
        let why = design::sentence(refusal);
        return Some(design::refused(NAME, why, ladder, theme, again).into_any_element());
    }
    let is_on_its_way = moments.is_loading() || moments.goes_on();
    if is_on_its_way {
        let id = format!("{NAME}-loading");
        return Some(placeholders::lines(id, theme, ladder).into_any_element());
    }
    let (icon, title, words) = match view.on_page.pick {
        Pick::Failed => (
            "check",
            say!(nothing_failed),
            say!(every_step_came_back_well),
        ),
        _ => (
            "message-square",
            say!(nothing_asked_or_answered),
            say!(what_agent_says_to_itself),
        ),
    };
    let nothing = design::empty_state("record-nothing", icon, title, words, ladder, theme);
    Some(nothing.into_any_element())
}

fn listed(view: &Agents, look: Look, cx: &mut Context<Agents>) -> Option<AnyElement> {
    let rows = view.talk()?.rows.clone();
    let steps = list(
        "record-steps",
        rows,
        cx.processor(move |view: &mut Agents, index: usize, _, cx| row(view, index, look, cx)),
    );
    let steps = steps
        .with_sizing_behavior(ListSizingBehavior::Auto)
        .flex_1()
        .min_h(px(0.))
        .w_full();
    Some(steps.into_any_element())
}

fn row(view: &Agents, at: usize, look: Look, cx: &mut Context<Agents>) -> AnyElement {
    let Some(talk) = view.talk() else {
        return div().into_any_element();
    };
    if talk.is_forming(at) {
        return forming(view, &talk, look, cx).into_any_element();
    }
    let Some(row) = talk.row(at) else {
        let is_unread = talk.unread.is_some();
        let id = format!("record-row-{at}");
        let stands = look.inset(div()).py(space::SM);
        return match is_unread {
            true => stands
                .child(design::quiet(say!(not_read), &look.theme))
                .into_any_element(),
            false => stands
                .child(placeholders::words(id, &look.theme, &look.ladder))
                .into_any_element(),
        };
    };
    Drawn::of(view, &talk, row, cx)
        .row(look, cx)
        .into_any_element()
}

fn forming(view: &Agents, talk: &Talk, look: Look, cx: &Context<Agents>) -> Memo {
    let agent = talk.shown().map(|shown| shown.thread.agent);
    let wearer = agent.map(|agent| view.faces().of(agent));
    let name = agent.map(|agent| view.called().name(agent));
    let (wearer, name) = (wearer, name.unwrap_or_default());
    let reply = talk.forming.clone();
    cx.memo(
        FORMING,
        (talk.id, wearer.clone(), name.clone()),
        move |_, _, _| {
            let row = div().id(FORMING).w_full();
            match reply.get().partial() {
                Some(partial) => row.child(written(partial, wearer.clone(), &name, &look)),
                None => row,
            }
        },
    )
}

fn written(partial: &Partial, wearer: Option<Wearer>, name: &str, look: &Look) -> Div {
    let Look { sizes, theme, .. } = look;
    let (flow, _) = flow_words(partial);
    let is_broken = flow_failed(partial);
    let step = |does: String| {
        div()
            .text_type(sizes.words)
            .font_weight(FontWeight::MEDIUM)
            .child(does)
    };
    let said = partial.said.iter().filter_map(|said| match said {
        Said::Text(text) | Said::Cited { text, .. } => {
            Some(div().text_type(sizes.words).child(text.clone()))
        }
        Said::Thinking { text, .. } => Some(
            div()
                .text_type(sizes.words)
                .text_color(theme.muted)
                .child(text.clone()),
        ),
        Said::ToolUse { name, .. } => Some(step(named(name))),
        Said::ServerToolUse { name, input, .. } => {
            let own = described_step(name, input).map(|(words, _)| words.to_owned());
            Some(step(own.unwrap_or_else(|| named(name))))
        }
        Said::RedactedThinking(_) | Said::ServerToolResult(_) => None,
    });
    let said: Vec<Div> = said.collect();
    let head = said_by(name, "", look).child(
        div()
            .text_type(sizes.small)
            .text_color(match is_broken {
                true => theme.danger,
                false => theme.muted,
            })
            .child(flow),
    );
    let mark = wearer.map(|wearer| design::face(wearer, FACE, theme));
    look.inset(div())
        .py(space::SM)
        .flex()
        .child(div().flex_none().w(COLUMN).children(mark))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(space::XXS)
                .child(head)
                .children(said),
        )
}

pub(super) fn page(cx: &Context<Agents>, theme: Theme, ladder: Ladder) -> Memo {
    cx.part(PAGE, move |view, _, cx| {
        let look = Look::of(view, cx, &theme, &ladder);
        let Look { ladder, theme, .. } = &look;
        let page = div()
            .id(PAGE)
            .flex_1()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col();
        let stands = |to_come: AnyElement| look.inset(div()).py(space::LG).child(to_come);
        let Some(conversation) = view.conversation_read() else {
            let to_come = to_come(view, &look, cx).map(stands);
            return page.children(to_come);
        };
        if let Some(to_come) = thread_to_come(view, conversation, cx, theme, ladder) {
            return page.child(stands(to_come));
        }
        let picks = picks(view, &look, cx);
        let stretch = stretch(view, &look, cx);
        let unread = view.talk().and_then(|talk| {
            let moments = talk.moments.as_ref();
            let moments = moments.filter(|moments| !moments.rows().is_empty());
            let refusal = moments.and_then(Paged::refused);
            let why = design::sentence(talk.unread.as_ref().or(refusal)?);
            let again = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.read_again(cx));
            Some(design::refused("record-unread", why, ladder, theme, again))
        });
        let unread = unread.map(|unread| look.inset(div()).flex_none().child(unread));
        let room = div()
            .id("record-picked")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .border_t_1()
            .border_color(theme.border);
        let picked = format!("{conversation}-{:?}", view.on_page.pick);
        let steps = cx.until_read(room, picked, view.is_record_read(), move |view, _, cx| {
            let look = Look::of(view, cx, &look.theme, &look.ladder);
            let page = div().flex_1().min_w_0().min_h_0().flex().flex_col();
            match none_of_them(view, &look, cx) {
                Some(none) => page.child(look.inset(div()).py(space::LG).child(none)),
                None => page.children(listed(view, look, cx)),
            }
        });
        let below = div()
            .flex_1()
            .min_h_0()
            .flex()
            .child(steps)
            .children(payload_beside(view, &look, cx));
        page.child(picks)
            .children(stretch)
            .children(unread)
            .child(below)
    })
}
