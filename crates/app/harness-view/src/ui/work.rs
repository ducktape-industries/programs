//! What the agents work on, drawn alike under a pointer and a finger: the shelves of one agent, each
//! one Tab stop whose rows are named by all they draw, what stands for everyone's work (`front`)
//! until it is read, and what a piece of work is called. A row opens it (`subject`).
use store::standings::Tone;
use view::design::{Ladder, Orientation, Presses, Rows, space};
use view::faces::Wearer;
use view::prelude::*;
use view::{Div, FontWeight, Memo, Stateful};

use super::subject::{Text, inset, recorded};
use super::waiting;
use crate::waits::held_by;
use crate::walked::List;
use crate::words::{Called, place_label};
use crate::work::{self, About, Lead, Named, Shelf, Shelved, Stands};
use crate::{Agents, Look, Screen};

pub(crate) fn page(cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    const ID: &str = "work";
    let (theme, ladder) = (*theme, *ladder);
    let page = cx.part(ID, move |view, _, cx| {
        let work = view.work();
        let front = view.front.clone();
        let shown = match (front, nobody(view, cx, &theme, &ladder)) {
            (Some(front), _) if view.shows_the_front() => front.into_any_element(),
            (_, Some(offered)) => offered,
            (_, None) if work.opened.ready().is_none() => to_come(view, &work, cx, &theme, &ladder),
            (_, None) => design::empty_state(
                "work-empty",
                "bot",
                "Nothing in the last day",
                "What agents are asked and what comes of it shows here.",
                &ladder,
                &theme,
            )
            .into_any_element(),
        };
        div().id(ID).flex().flex_col().child(shown)
    });
    page.into_any_element()
}

pub(crate) fn of_agent(cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    const ID: &str = "agent-record";
    let day = super::day::of_agent(cx, theme, ladder);
    let (theme, ladder) = (*theme, *ladder);
    let of_agent = cx.part(ID, move |view, _, cx| {
        let by_work = view.look == Look::Work;
        let shelved = by_work.then(|| shelves(view, cx, &theme, &ladder));
        let asked = recorded(by_work, cx, &theme, &ladder);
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
            .children(shelved)
            .child(asked)
            .child(inset(div(), &ladder).py(space::MD).flex().child(every))
    });
    div()
        .flex()
        .flex_col()
        .gap(space::BLOCK)
        .child(day)
        .child(of_agent)
        .into_any_element()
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

pub(crate) fn shelf_id(shelf: Shelf) -> &'static str {
    match shelf {
        Shelf::Failing => "work-failing",
        Shelf::Yours => "work-yours",
        Shelf::Held => "work-held",
        Shelf::Again => "work-again",
        Shelf::Working => "work-working",
        Shelf::Finished => "work-finished",
        Shelf::Waiting => "work-waiting",
    }
}

fn shelf_label(shelf: Shelf) -> &'static str {
    match shelf {
        Shelf::Failing => "Stopped on an error",
        Shelf::Yours => "Waiting on you",
        Shelf::Held => "Waiting on others",
        Shelf::Again => "Asking again by itself",
        Shelf::Working => "Working now",
        Shelf::Finished => "Finished in the last day",
        Shelf::Waiting => "Waiting on something else",
    }
}

fn stood(
    view: &Agents,
    (shelf, goes_on): (Shelf, bool),
    said: Vec<Said>,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let presses = said.iter().map(|said| {
        let key = said.key.clone();
        let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.enter_work(key.clone(), cx)
        });
        Presses::of(said.id()).press(open)
    });
    let presses = presses.collect();
    let list = view.walks(List::Shelf(shelf), shelf_label(shelf), presses, cx);
    let (list, made) = design::partly(list, goes_on);
    let rows = said.into_iter().enumerate();
    let rows: Vec<Memo> = rows
        .map(|(at, said)| said.row(at, &made, cx, theme, ladder))
        .collect();
    list.flex().flex_col().children(rows)
}

fn shelves(view: &Agents, cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let work = view.work();
    let shelves = &work.shows.shelves;
    if shelves.is_empty() {
        return match work.opened.ready() {
            None => to_come(view, &work, cx, theme, ladder),
            Some(()) => div().into_any_element(),
        };
    }
    let mut page = div().flex().flex_col().gap(space::BLOCK);
    for Shelved {
        shelf, rows, more, ..
    } in shelves
    {
        let (shelf, more) = (*shelf, *more);
        let (id, label) = (shelf_id(shelf), shelf_label(shelf));
        let said: Vec<Said> = rows
            .iter()
            .map(|row| Said::of(view, shelf, row, theme))
            .collect();
        let is_empty = said.is_empty();
        let rows = (!is_empty).then(|| stood(view, (shelf, more), said, cx, theme, ladder));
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
            let words = match is_empty {
                true => "Show",
                false => "Show more",
            };
            let id = format!("{id}-more");
            inset(div(), ladder)
                .pt(space::XS)
                .flex()
                .child(design::button(SharedString::from(id), words, ladder, theme, press).small())
        });
        page = page.child(
            div()
                .id(id)
                .flex()
                .flex_col()
                .child(heading(id, label, theme, ladder))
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

fn line_pair(
    id: SharedString,
    lit: bool,
    face: Div,
    [title, aside]: [String; 2],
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
        .map(|row| design::wraps(row, ladder))
        .py(space::SM)
        .min_h(ladder.hit)
        .border_b_1()
        .border_color(theme.border)
        .cursor_pointer()
        .when(lit, |row| row.bg(theme.surface))
        .hover(move |style| style.bg(theme.surface));
    let row = match ladder.touch {
        true => row.px(space::BLOCK),
        false => row,
    };
    design::pressed_row(row, ladder)
        .child(div().flex_none().child(face))
        .child(
            design::beside(div())
                .flex()
                .flex_col()
                .child(
                    design::wraps(div().flex().gap(space::MD), ladder)
                        .items_baseline()
                        .child(
                            design::one_line(design::beside(div()), ladder)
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
        Some(place) => design::capital(&place_label(lead.agent, place, called)),
    }
}

/// A thing is called by its own title, and a conversation that is its own work by what gave it that.
fn title(view: &Agents, about: &About) -> Option<String> {
    let work = view.work();
    let given = work.given(about).map(|given| given.title(view.called()));
    given.or_else(|| work.title(about).map(str::to_owned))
}

pub(crate) fn called(view: &Agents, about: &About, lead: &Lead) -> (String, Option<String>) {
    let names = view.called();
    let title = title(view, about);
    let of_it = match about {
        About::Conversation(_) => {
            let is_said_in_a_room = title.is_some() && lead.place.is_some();
            is_said_in_a_room.then(|| known_as(lead, names))
        }
        About::Resource(_) => {
            let work = view.work();
            work.named(about).and_then(|named| named.topic.clone())
        }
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

#[derive(Clone, Copy)]
pub(crate) enum Ink {
    Agent,
    Danger,
    Muted,
}

/// What a line says of its piece of work: who leads it, and how it stands or what came of it.
pub(crate) struct Says {
    pub ink: Ink,
    pub words: String,
}

pub(crate) fn says(view: &Agents, shelf: Shelf, row: &work::Row) -> Says {
    let lead = &row.lead;
    let called = view.called();
    let (_, of_it) = self::called(view, &row.about, lead);
    let came_of_it = (shelf == Shelf::Finished).then(|| view.record());
    let came_of_it = came_of_it.and_then(|record| {
        let answer = record.answer(lead.conversation)?;
        Some(Text::of(answer, &record.labels, called.names).line(called.names))
    });
    let (ink, words) = match &row.stands {
        Stands::Working => (Ink::Agent, of_it.unwrap_or_else(|| "Working".to_owned())),
        Stands::Failing(reason) => (Ink::Danger, format!("Stopped: {reason}")),
        Stands::Again(reason) => (Ink::Muted, format!("Asking again by itself: {reason}")),
        Stands::Held(hold) => {
            let held = held_by(hold, lead.agent, called, &view.waits);
            (Ink::Muted, format!("Waiting {held}"))
        }
        Stands::Stopped => (
            Ink::Muted,
            "Stopped, and nothing says what it waits on".to_owned(),
        ),
        Stands::Said(word, tone) => {
            let said = came_of_it.map(|said| format!("{word} · {said}"));
            let ink = match tone {
                Tone::Danger => Ink::Danger,
                _ => Ink::Muted,
            };
            (ink, said.unwrap_or_else(|| word.clone()))
        }
        Stands::Answered => {
            let said = came_of_it.or(of_it);
            (Ink::Muted, said.unwrap_or_else(|| "Answered".to_owned()))
        }
    };
    Says {
        ink,
        words: format!("{} · {words}", called.name(lead.agent)),
    }
}

impl Said {
    fn of(view: &Agents, shelf: Shelf, row: &work::Row, theme: &Theme) -> Said {
        let lead = &row.lead;
        let (title, _) = self::called(view, &row.about, lead);
        let Says { ink, words } = says(view, shelf, row);
        Said {
            key: row.about.key(),
            wearer: view.faces().of(lead.agent),
            title,
            aside: row.ago.clone().unwrap_or_default(),
            words,
            colour: match ink {
                Ink::Agent => theme.agent,
                Ink::Danger => theme.danger,
                Ink::Muted => theme.muted,
            },
            works: row.stands == Stands::Working,
        }
    }

    fn id(&self) -> String {
        format!("work-{}", self.key)
    }

    fn heard(&self) -> String {
        let moved = match self.aside.is_empty() {
            true => String::new(),
            false => format!("Last moved {}", design::ago_spoken(&self.aside)),
        };
        design::heard([self.title.clone(), self.words.clone(), moved])
    }

    fn row(
        self,
        at: usize,
        made: &Rows,
        cx: &Context<Agents>,
        theme: &Theme,
        ladder: &Ladder,
    ) -> Memo {
        let (theme, ladder, made) = (*theme, *ladder, made.clone());
        let lit = made.is_lit(at);
        let shown = (self.clone(), made.kept(at));
        cx.memo(self.id(), shown, move |_, _, _| {
            let heard = self.heard();
            let row = self.drawn(lit, &theme, &ladder);
            made.option(at, row, false).aria_label(heard)
        })
    }

    fn drawn(self, lit: bool, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
        let id = self.id();
        let face = design::face(self.wearer, ladder.avatar, theme);
        let below = div().id(SharedString::from(format!("{id}-line")));
        let below = design::one_line(below, ladder)
            .text_type(ladder.secondary)
            .text_color(self.colour)
            .child(self.words);
        let below = match self.works {
            true => design::gleams(below, theme.agent, theme),
            false => below,
        };
        let ago = match self.aside.is_empty() {
            true => self.aside,
            false => format!("{} ago", self.aside),
        };
        line_pair(
            id.into(),
            lit,
            face,
            [self.title, ago],
            below,
            theme,
            ladder,
        )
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
            items.placed(
                index,
                design::tab(id, label, picked, ladder, theme, click),
                Role::Tab,
            )
        })
        .collect();
    design::strip(bar.build().flex().children(tabs), ladder, theme).mx(-space::BLOCK)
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
        let about = About::of_key(self.subject.as_deref()?);
        self.work().named(&about).cloned()
    }

    /// Who leads the piece of work that is open: the agent at work there, else the last that was.
    pub(crate) fn subject_lead(&self) -> Option<Lead> {
        let about = About::of_key(self.subject.as_deref()?);
        let work = self.work();
        let here = work.seats_at(&about);
        let lead = here.max_by_key(|seat| (seat.is_asking(), seat.last_moved(), seat.conversation));
        lead.map(Lead::of)
    }

    pub(crate) fn subject_title(&self) -> String {
        let about = self.subject.as_deref().map(About::of_key);
        let named = about.and_then(|about| title(self, &about));
        let lead = self.subject_lead();
        let known = lead.map(|lead| known_as(&lead, self.called()));
        named.or(known).unwrap_or_else(|| "Work".to_owned())
    }

    pub(crate) fn shows_the_front(&self) -> bool {
        !self.work().shows.shelves.is_empty()
    }

    pub(crate) fn enter_work(&mut self, subject: String, cx: &mut Context<Self>) {
        self.open_work(Some(subject), cx);
        self.turned = Some(crate::walked::Turned::Into);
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
