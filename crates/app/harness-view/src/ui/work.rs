//! What the agents work on, drawn alike under a pointer and a finger: the shelves of the front page
//! and of one agent, one piece of work across every agent at it, and an ask with its answer, which
//! unfolds to its words whole and each thing done for it.
use store::standings::Tone;
use view::design::{Ladder, Orientation, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::steps::{self, Went};
use super::{opened, toggler, waiting};
use crate::entries::{Asked, Entry};
use crate::read::Roster;
use crate::record::Drawn;
use crate::waits::held_by;
use crate::words::{Called, ago, in_a_line, mentions, place_label, upper_first};
use crate::work::{About, Seat, Shelf, Stands, Work};
use crate::{Agents, Look, Screen};

const ONLY_RECORDED: &str =
    "Only waits an agent recorded. A question asked in words alone isn’t listed here.";
const ONE_LINE: usize = 1;
const FOLDED_LINES: usize = 2;

pub(crate) fn page(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    div()
        .id("work")
        .flex()
        .flex_col()
        .child(shelves(view, None, cx, theme, ladder))
        .into_any_element()
}

pub(crate) fn of_agent(
    view: &Agents,
    agent: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let day = view.day();
    let track = day.map(|day| super::day::track(view, &day, cx, theme, ladder));
    let below = match view.past() {
        Some((past, more)) => vec![super::day::past(view, &past, more, cx, theme, ladder)],
        None => as_it_stands(view, agent, cx, theme, ladder),
    };
    let every = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
        view.usage_tab(crate::usage::Tab::Conversations, cx)
    });
    let every = design::button(
        "agent-conversations",
        "All conversations",
        ladder,
        theme,
        every,
    )
    .kind(design::Kind::Quiet);
    div()
        .id("agent-record")
        .flex()
        .flex_col()
        .children(track)
        .children(below)
        .child(inset(div(), ladder).py(space::MD).flex().child(every))
        .into_any_element()
}

fn as_it_stands(
    view: &Agents,
    agent: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let by_work = view.look == Look::Work;
    let entries = view.recorded();
    let shelved = by_work.then(|| shelves(view, Some(agent), cx, theme, ladder));
    let asked = match (by_work, entries.is_empty()) {
        (true, true) => None,
        _ => Some(record(view, &entries, cx, theme, ladder)),
    };
    shelved.into_iter().chain(asked).collect()
}

pub(super) fn inset(element: Div, ladder: &Ladder) -> Div {
    match ladder.touch {
        true => element.px(space::BLOCK),
        false => element,
    }
}

fn shelves(
    view: &Agents,
    agent: Option<u64>,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    if let Some(shown) = waiting("work-roster", &view.roster, cx, theme, ladder)
        .or_else(|| waiting("work", &view.work.opened, cx, theme, ladder))
    {
        return shown;
    }
    let Some(roster) = view.roster.ready() else {
        return div().into_any_element();
    };
    let shelves = &view.work.shelves;
    let mut page = div().flex().flex_col().gap(space::BLOCK);
    let mut drawn_any = false;
    for shelf in [
        Shelf::Failing,
        Shelf::Held,
        Shelf::Working,
        Shelf::Finished,
        Shelf::Waiting,
    ] {
        let works = shelves.get(&shelf).map(Vec::as_slice).unwrap_or_default();
        let (drawn, more) = view.work.drawn(shelf, works);
        let holds_nothing = drawn.is_empty() && !more;
        if holds_nothing {
            continue;
        }
        drawn_any = true;
        let rows: Vec<AnyElement> = drawn
            .iter()
            .map(|work| row(view, work, shelf, roster, cx, theme, ladder))
            .collect();
        let (id, label) = match shelf {
            Shelf::Failing => ("work-failing", "Stopped on an error"),
            Shelf::Held => ("work-held", "Waiting on a person"),
            Shelf::Working => ("work-working", "Working now"),
            Shelf::Finished => ("work-finished", "Finished in the last day"),
            Shelf::Waiting => ("work-waiting", "Waiting on something else"),
        };
        let only_recorded = (shelf == Shelf::Held).then(|| {
            inset(div(), ladder)
                .py(space::XS)
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(ONLY_RECORDED)
        });
        let answers_refused = match shelf {
            Shelf::Finished => {
                let leads = &view.work.leads_of_finished_rows;
                unanswered("work-answers", view, leads, cx, theme, ladder)
            }
            _ => None,
        };
        let shown_more = more.then(|| {
            let press = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                view.work_shelf_more(shelf, cx)
            });
            let words = match rows.is_empty() {
                true => "Show",
                false => "Show more",
            };
            let id = format!("{id}-more");
            inset(div(), ladder).pt(space::XS).flex().child(
                design::button(SharedString::from(id), words, ladder, theme, press)
                    .kind(design::Kind::Quiet),
            )
        });
        page = page.child(
            div()
                .id(id)
                .flex()
                .flex_col()
                .child(heading(id, label, theme, ladder))
                .children(only_recorded)
                .children(answers_refused)
                .children(rows)
                .children(shown_more),
        );
    }
    if !drawn_any {
        let resting = agent.is_none() || view.recorded().is_empty();
        return match resting {
            true => design::empty_state(
                "work-empty",
                "bot",
                "Nothing in the last day",
                "What agents are asked and what comes of it shows here.",
                ladder,
                theme,
            )
            .into_any_element(),
            false => div().into_any_element(),
        };
    }
    page.into_any_element()
}

pub(super) fn heading(
    id: &'static str,
    label: &'static str,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let head = div()
        .id(SharedString::from(format!("{id}-head")))
        .pb(space::XS)
        .border_b_1()
        .border_color(theme.border)
        .role(Role::Heading)
        .aria_level(2)
        .text_type(ladder.title)
        .font_weight(FontWeight::SEMIBOLD);
    match ladder.touch {
        true => head.px(space::BLOCK).pt(space::LG).child(label),
        false => head.child(label),
    }
}

pub(super) fn line_pair(
    id: SharedString,
    face: Div,
    title: String,
    aside: String,
    below: impl IntoElement,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let theme = *theme;
    let row = div()
        .id(id)
        .flex()
        .items_start()
        .gap(space::MD)
        .py(space::SM)
        .min_h(ladder.hit)
        .border_b_1()
        .border_color(theme.border)
        .cursor_pointer()
        .hover(move |style| style.bg(theme.surface))
        .role(Role::Button)
        .focusable();
    let row = match ladder.touch {
        true => row.px(space::BLOCK),
        false => row,
    };
    design::pressed(row, ladder)
        .child(div().flex_none().child(face))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(space::MD)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(title),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_type(ladder.caption)
                                .text_color(theme.muted)
                                .child(aside),
                        ),
                )
                .child(below),
        )
}

fn known_as(seat: &Seat, called: Called) -> String {
    match &seat.place {
        None => format!("Conversation {}", seat.conversation),
        Some(place) => upper_first(&place_label(seat.agent, place, called)),
    }
}

pub(super) fn called(view: &Agents, about: &About, lead: &Seat) -> (String, Option<String>) {
    let names = view.called();
    let named = view.work.named(about);
    let title = named.and_then(|named| named.title.clone());
    let of_it = match about {
        About::Conversation(_) => {
            let beside_its_topic = title.is_some() && lead.place.is_some();
            beside_its_topic.then(|| known_as(lead, names))
        }
        About::Resource(_) => named.and_then(|named| named.topic.clone()),
    };
    let title = title.unwrap_or_else(|| known_as(lead, names));
    (title, of_it)
}

fn row(
    view: &Agents,
    work: &Work,
    shelf: Shelf,
    roster: &Roster,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let lead = work.lead();
    let name = view.called().name(lead.agent);
    let face = design::face(view.faces().of(lead.agent, cx), ladder.avatar, theme);
    let aside = match shelf {
        Shelf::Working => String::new(),
        _ => ago(roster.now.max(view.now), work.moved),
    };
    let (title, of_it) = called(view, &work.about, lead);
    let came_of_it = view.record.answer(lead.conversation);
    let came_of_it = came_of_it.map(|answer| in_a_line(answer, view.called()));
    let (colour, words) = match &work.stands {
        Stands::Working => (theme.agent, of_it.unwrap_or_else(|| "Working".to_owned())),
        Stands::Failing(reason) => (theme.danger, format!("Stopped: {reason}")),
        Stands::Held(hold) => {
            let held = held_by(hold, lead.agent, view.called(), &view.waits);
            (theme.muted, format!("Waiting {held}"))
        }
        Stands::Stopped => (
            theme.muted,
            "Stopped, and nothing says what it waits on".to_owned(),
        ),
        Stands::Said(word, tone) => {
            let words = came_of_it.map_or_else(|| word.clone(), |said| format!("{word} · {said}"));
            let colour = match tone {
                Tone::Danger => theme.danger,
                _ => theme.muted,
            };
            (colour, words)
        }
        Stands::Answered => {
            let said = came_of_it.or(of_it);
            (theme.muted, said.unwrap_or_else(|| "Answered".to_owned()))
        }
    };
    let words = format!("{name} · {words}");
    let id = format!("work-{}", work.about.key());
    let below = div()
        .id(SharedString::from(format!("{id}-line")))
        .truncate()
        .text_type(ladder.secondary)
        .text_color(colour)
        .child(words);
    let below = match work.stands {
        Stands::Working => design::gleams(below, theme.agent, theme),
        _ => below,
    };
    let about = work.about.clone();
    let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
        view.open_work(Some(about.key()), cx)
    });
    line_pair(id.into(), face, title, aside, below, theme, ladder)
        .on_click(open)
        .into_any_element()
}

pub(crate) fn subject(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let entries = view.recorded();
    let named = view.subject_named();
    let opens = named.and_then(|named| named.link.clone()).map(|link| {
        design::button(
            "work-open",
            "Open",
            ladder,
            theme,
            move |_, _, cx: &mut App| cx.host().open_link(&link),
        )
        .kind(design::Kind::Outline)
    });
    let title = view.subject_title();
    let head = div()
        .flex()
        .items_start()
        .gap(space::LG)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(space::XXS)
                .children((!ladder.touch).then(|| design::heading("work-title", title, 1, theme)))
                .children(named.and_then(|named| named.topic.clone()).map(|topic| {
                    div()
                        .id("work-topic")
                        .text_type(ladder.secondary)
                        .text_color(theme.muted)
                        .child(topic)
                })),
        )
        .children(opens);
    let back = (!ladder.touch).then(|| {
        div()
            .flex()
            .child(super::back("work-back", "Work".into(), cx, theme, ladder))
    });
    div()
        .id("work-subject")
        .flex()
        .flex_col()
        .gap(space::LG)
        .children(back)
        .child(inset(head, ladder))
        .child(record(view, &entries, cx, theme, ladder))
        .into_any_element()
}

fn record(
    view: &Agents,
    conversations: &[u64],
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    if let Some(shown) = waiting("record", &view.work.opened, cx, theme, ladder) {
        return shown;
    }
    if let Some(refused) = unanswered("record", view, conversations, cx, theme, ladder) {
        return refused;
    }
    let (drawn, more) = view.record.drawn(conversations);
    if drawn.is_empty() {
        return match view.record.unread(conversations) {
            true => design::waiting("record-loading", "Reading", theme).into_any_element(),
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
    let Some(roster) = view.roster.ready() else {
        return div().into_any_element();
    };
    let more = more.then(|| {
        let press = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.record_more(cx));
        inset(div(), ladder).pt(space::XS).flex().child(
            design::button("record-more", "Show more", ladder, theme, press)
                .kind(design::Kind::Quiet),
        )
    });
    let (live, answered): (Vec<&Drawn>, Vec<&Drawn>) = drawn.iter().partition(|drawn| drawn.live);
    let under_way = !live.is_empty();
    let head = |id: &'static str, label: &'static str, first: bool| {
        div()
            .id(SharedString::from(format!("{id}-slides")))
            .motion(design::slides())
            .when(!first, |head| head.pt(space::BLOCK))
            .child(heading(id, label, theme, ladder))
    };
    let mut entries = |drawn: Vec<&Drawn>| -> Vec<AnyElement> {
        let drawn = drawn.into_iter();
        let entries = drawn.map(|drawn| entry(view, drawn, roster, cx, theme, ladder));
        entries.collect()
    };
    let below =
        (under_way && !answered.is_empty()).then(|| head("record-answered", "Before that", false));
    div()
        .id("record")
        .flex()
        .flex_col()
        .when(!under_way, |record| {
            record.border_t_1().border_color(theme.border)
        })
        .children(under_way.then(|| head("record-live", "Working now", true)))
        .children(entries(live))
        .children(below)
        .children(entries(answered))
        .children(more)
        .into_any_element()
}

fn unanswered(
    name: &'static str,
    view: &Agents,
    conversations: &[u64],
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let refusal = design::sentence(view.record.refusal(conversations)?);
    let again = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.record_again(cx));
    Some(design::refused(name, refusal, ladder, theme, again).into_any_element())
}

fn asker(asked: &Asked, called: Called) -> String {
    match (&asked.name, asked.by) {
        (_, Some(account)) => called.name(account),
        (Some(name), None) => name.clone(),
        (None, None) => "harness".to_owned(),
    }
}

fn entry(
    view: &Agents,
    drawn: &Drawn,
    roster: &Roster,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let Entry { asked, .. } = drawn.entry;
    let (row, seq) = (&drawn.run.row, drawn.entry.seq);
    let key = format!("entry-{}-{seq}", row.id);
    let open = opened(view, &key, false);
    let called = view.called();
    let agent = called.name(row.agent);
    let first = asked.first();
    let who = first.map(|asked| asker(asked, called));
    let asked_by = first.and_then(|asked| asked.by).unwrap_or(row.agent);
    let face = design::face(view.faces().of(asked_by, cx), ladder.avatar, theme);
    let title = match &who {
        Some(who) => format!("{who} → {agent}"),
        None => agent.clone(),
    };
    let place = first
        .and_then(|asked| asked.at.as_ref())
        .and_then(|at| at.label.as_ref())
        .map(|label| label.title.clone());
    let when = match drawn.live {
        true => String::new(),
        false => ago(roster.now.max(view.now), drawn.entry.until),
    };
    let muted = |words: String| {
        div()
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(words)
    };
    let said = |words: &str, lines: usize| {
        let words = mentions(words.trim(), called);
        let said = div().min_w_0().whitespace_normal().child(words);
        match open {
            true => said,
            false => said.line_clamp(lines),
        }
    };
    let asks: Vec<Div> = match open {
        true => asked
            .iter()
            .map(|asked| muted(String::new()).child(said(&asked.text, FOLDED_LINES)))
            .collect(),
        false => {
            let rest = asked.len().saturating_sub(1);
            first
                .map(|asked| {
                    let text = &asked.text;
                    let folded = muted(String::new()).child(said(text, FOLDED_LINES));
                    let more = (rest > 0).then(|| muted(format!("+{rest} more while it worked")));
                    folded.children(more)
                })
                .into_iter()
                .collect()
        }
    };
    let went = Went {
        steps: drawn.entry.did(drawn.live).len(),
        live: drawn.live,
    };
    let went = view.went.row((row.id, seq), went, cx);
    let watched = went.is_some_and(|went| went.from.live);
    let steps = match drawn.live {
        true => {
            let now = view.work_doing(row.id);
            let steps = steps::under_way(drawn.entry, now, watched, open, theme, ladder);
            Some(steps.into_any_element())
        }
        false => steps::finished(drawn.entry, watched, open, theme, ladder)
            .map(IntoElement::into_any_element),
    };
    let answer = drawn.entry.answer().map(|answer| {
        let answer = said(answer, FOLDED_LINES).id("answer");
        match watched {
            true => answer.motion(design::arrives()),
            false => answer,
        }
    });
    let below = div()
        .flex()
        .flex_col()
        .gap(space::XXS)
        .children(place.map(|place| muted(place).line_clamp(ONE_LINE)))
        .children(asks)
        .children(steps)
        .children(answer);
    let toggle = toggler(key.clone(), cx);
    let folded = line_pair(key.clone().into(), face, title, when, below, theme, ladder)
        .aria_expanded(open)
        .on_click(toggle);
    let conversation = row.id;
    let whole = open.then(|| {
        let press = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.go(Screen::Thread(conversation), cx)
        });
        let id = SharedString::from(format!("{key}-conversation"));
        inset(div(), ladder).py(space::XS).flex().child(
            design::button(id, "Open the conversation", ladder, theme, press)
                .kind(design::Kind::Outline),
        )
    });
    div()
        .id(SharedString::from(format!("{key}-row")))
        .motion(design::slides())
        .flex()
        .flex_col()
        .child(folded)
        .children(whole)
        .into_any_element()
}

const TABS: [(Screen, &str, &str); 2] = [
    (Screen::Work, "Work", "work"),
    (Screen::Stats, "Stats", "stats"),
];

pub(crate) fn tabs(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let active = view.active_screen();
    let at = TABS.iter().position(|(screen, ..)| *screen == active);
    let bar = design::composite("home-tabs", Role::TabList, "Agents")
        .orientation(Orientation::Horizontal)
        .active(at.unwrap_or(0), TABS.len())
        .on_move(cx.processor(|view: &mut Agents, index: usize, _, cx| {
            view.go(TABS[index].0, cx);
        }));
    let items = bar.items();
    let tabs: Vec<_> = TABS
        .into_iter()
        .enumerate()
        .map(|(index, (screen, label, key))| {
            let click = items.click(index);
            let picked = screen == active;
            let id = SharedString::from(format!("home-tab-{key}"));
            design::item(
                design::tab(id, label, picked, ladder, theme, click),
                Role::Tab,
                picked,
            )
        })
        .collect();
    design::strip(bar.build().flex().children(tabs), ladder, theme)
}

impl Agents {
    pub(crate) fn subject_named(&self) -> Option<&crate::work::Named> {
        let key = self.subject.as_ref()?;
        let mut names = self.work.names.ready()?.iter();
        names
            .find(|(about, _)| about.key() == *key)
            .map(|(_, named)| named)
    }

    pub(crate) fn subject_title(&self) -> String {
        let named = self.subject_named().and_then(|named| named.title.clone());
        let mut seats = self.work.seats().rev();
        let seat = seats.find(|seat| Some(seat.about.key()) == self.subject);
        let known = seat.map(|seat| known_as(seat, self.called()));
        named.or(known).unwrap_or_else(|| "Work".to_owned())
    }

    pub(crate) fn open_work(&mut self, subject: Option<String>, cx: &mut Context<Self>) {
        let screen = match (self.look, &subject) {
            (Look::Work, Some(_)) => Screen::Subject,
            (Look::Work, None) => Screen::Work,
            (Look::Log | Look::Activity, _) => Screen::List,
        };
        self.subject = subject;
        self.go(screen, cx);
    }
}
