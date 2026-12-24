//! What the agents work on, drawn alike under a pointer and a finger: the shelves of the front page
//! and of one agent, each row of which is drawn as its words move, and what a piece of work is
//! called. A row opens the piece of work (`subject`).
use store::standings::Tone;
use view::design::{Ladder, Orientation, space};
use view::faces::Wearer;
use view::prelude::*;
use view::{Div, FontWeight, Memo, Stateful};

use super::subject::{Text, inset, recorded};
use super::waiting;
use crate::waits::held_by;
use crate::words::{Called, place_label, upper_first};
use crate::work::{self, About, Lead, Named, Seat, Shelf, Shelved, Stands};
use crate::{Agents, Look, Screen};

const ONLY_RECORDED: &str =
    "Only waits an agent recorded. A question asked in words alone isn’t listed here.";

pub(crate) fn page(cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    const ID: &str = "work";
    let (theme, ladder) = (*theme, *ladder);
    let page = cx.part(ID, move |view, _, cx| {
        let shelves = shelves(view, None, cx, &theme, &ladder);
        div().id(ID).flex().flex_col().child(shelves)
    });
    page.into_any_element()
}

pub(crate) fn of_agent(
    agent: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    const ID: &str = "agent-record";
    let (theme, ladder) = (*theme, *ladder);
    let of_agent = cx.part(ID, move |view, _, cx| {
        let work = view.work();
        let day = work.day();
        let track = day.map(|day| super::day::track(&work, &day, cx, &theme, &ladder));
        let below = match &work.shows.past {
            Some((past, more)) => vec![super::day::past(view, past, *more, cx, &theme, &ladder)],
            None => as_it_stands(view, agent, cx, &theme, &ladder),
        };
        let every = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.usage_tab(crate::usage::Tab::Conversations, cx)
        });
        let every = design::button(
            "agent-conversations",
            "All conversations",
            &ladder,
            &theme,
            every,
        )
        .kind(design::Kind::Quiet);
        div()
            .id(ID)
            .flex()
            .flex_col()
            .children(track)
            .children(below)
            .child(inset(div(), &ladder).py(space::MD).flex().child(every))
    });
    of_agent.into_any_element()
}

fn as_it_stands(
    view: &Agents,
    agent: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let by_work = view.look == Look::Work;
    let shelved = by_work.then(|| shelves(view, Some(agent), cx, theme, ladder));
    let asked = recorded(by_work, cx, theme, ladder);
    shelved.into_iter().chain([asked]).collect()
}

/// What a phone, which lists the agents on a page of their own, offers while there are none.
fn nobody(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let roll = view.roll();
    let roster = roll.roster.ready().filter(|roster| roster.is_empty())?;
    ladder
        .touch
        .then(|| super::team::empty(view, roster, cx, theme, ladder))
}

/// The day before it is read, for which the roster is read first.
fn to_come(
    view: &Agents,
    work: &work::State,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let roll = view.roll();
    let roster = waiting("work-roster", &roll.roster, cx, theme, ladder);
    let day = roster.or_else(|| waiting("work", &work.opened, cx, theme, ladder));
    day.unwrap_or_else(|| div().into_any_element())
}

fn shelves(
    view: &Agents,
    agent: Option<u64>,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let work = view.work();
    let shelves = &work.shows.shelves;
    if shelves
        .iter()
        .all(|shelved| shelved.rows.is_empty() && !shelved.more)
    {
        let offered = match agent {
            None => nobody(view, cx, theme, ladder),
            Some(_) => None,
        };
        if let Some(offered) = offered {
            return offered;
        }
        if work.opened.ready().is_none() {
            return to_come(view, &work, cx, theme, ladder);
        }
        let resting = agent.is_none() || view.record().recorded.is_empty();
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
    let mut page = div().flex().flex_col().gap(space::BLOCK);
    for Shelved { shelf, rows, more } in shelves {
        let (shelf, more) = (*shelf, *more);
        let rows: Vec<Memo> = rows
            .iter()
            .map(|row| Said::of(view, shelf, row, theme).row(cx, theme, ladder))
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
                unanswered("work-answers", view, &work.finished(), cx, theme, ladder)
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

fn known_as(lead: &Lead, called: Called) -> String {
    match &lead.place {
        None => format!("Conversation {}", lead.conversation),
        Some(place) => upper_first(&place_label(lead.agent, place, called)),
    }
}

pub(super) fn called(view: &Agents, about: &About, lead: &Lead) -> (String, Option<String>) {
    let names = view.called();
    let work = view.work();
    let named = work.named(about);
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

/// All that a row of a shelf is drawn from: it is drawn again only as some of it moves.
#[derive(Clone, PartialEq)]
struct Said {
    key: String,
    wearer: Wearer,
    title: String,
    aside: String,
    words: String,
    colour: Hsla,
    works: bool,
}

impl Said {
    fn of(view: &Agents, shelf: Shelf, row: &work::Row, theme: &Theme) -> Said {
        let lead = &row.lead;
        let called = view.called();
        let (title, of_it) = self::called(view, &row.about, lead);
        let came_of_it = (shelf == Shelf::Finished).then(|| view.record());
        let came_of_it = came_of_it.and_then(|record| {
            let answer = record.answer(lead.conversation)?;
            Some(Text::of(answer, &record, called.names).line(called.names))
        });
        let (colour, words) = match &row.stands {
            Stands::Working => (theme.agent, of_it.unwrap_or_else(|| "Working".to_owned())),
            Stands::Failing(reason) => (theme.danger, format!("Stopped: {reason}")),
            Stands::Held(hold) => {
                let held = held_by(hold, lead.agent, called, &view.waits);
                (theme.muted, format!("Waiting {held}"))
            }
            Stands::Stopped => (
                theme.muted,
                "Stopped, and nothing says what it waits on".to_owned(),
            ),
            Stands::Said(word, tone) => {
                let said = came_of_it.map(|said| format!("{word} · {said}"));
                let colour = match tone {
                    Tone::Danger => theme.danger,
                    _ => theme.muted,
                };
                (colour, said.unwrap_or_else(|| word.clone()))
            }
            Stands::Answered => {
                let said = came_of_it.or(of_it);
                (theme.muted, said.unwrap_or_else(|| "Answered".to_owned()))
            }
        };
        let ago = row.ago.as_ref().map(|ago| format!("{ago} ago"));
        Said {
            key: row.about.key(),
            wearer: view.faces().of(lead.agent),
            title,
            aside: ago.unwrap_or_default(),
            words: format!("{} · {words}", called.name(lead.agent)),
            colour,
            works: row.stands == Stands::Working,
        }
    }

    fn id(&self) -> String {
        format!("work-{}", self.key)
    }

    fn row(self, cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> Memo {
        let (theme, ladder) = (*theme, *ladder);
        cx.memo(self.id(), self.clone(), move |_, _, cx| {
            self.drawn(cx, &theme, &ladder)
        })
    }

    fn drawn(self, cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
        let id = self.id();
        let face = design::face(self.wearer, ladder.avatar, theme);
        let below = div()
            .id(SharedString::from(format!("{id}-line")))
            .truncate()
            .text_type(ladder.secondary)
            .text_color(self.colour)
            .child(self.words);
        let below = match self.works {
            true => design::gleams(below, theme.agent, theme),
            false => below,
        };
        let key = self.key;
        let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.open_work(Some(key.clone()), cx)
        });
        line_pair(
            id.into(),
            face,
            self.title,
            self.aside,
            below,
            theme,
            ladder,
        )
        .on_click(open)
    }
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

fn unanswered(
    name: &'static str,
    view: &Agents,
    conversations: &[u64],
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let refusal = design::sentence(view.record().refusal(conversations)?);
    let again = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.record_again(cx));
    Some(design::refused(name, refusal, ladder, theme, again).into_any_element())
}

impl Agents {
    pub(crate) fn subject_named(&self) -> Option<Named> {
        let key = self.subject.as_ref()?;
        let work = self.work();
        let mut names = work.names.ready()?.iter();
        let named = names.find(|(about, _)| about.key() == *key);
        named.map(|(_, named)| named.clone())
    }

    /// Who leads the piece of work that is open: the agent at work there, else the last that was.
    pub(crate) fn subject_lead(&self) -> Option<Lead> {
        let work = self.work();
        let seats = work.seats();
        let mut here: Vec<&Seat> = seats
            .filter(|seat| Some(seat.about.key()) == self.subject)
            .collect();
        here.sort_by_key(|seat| (seat.is_asking(), seat.last_moved()));
        here.last().map(|seat| Lead::of(seat))
    }

    pub(crate) fn subject_title(&self) -> String {
        let named = self.subject_named().and_then(|named| named.title);
        let lead = self.subject_lead();
        let known = lead.map(|lead| known_as(&lead, self.called()));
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
