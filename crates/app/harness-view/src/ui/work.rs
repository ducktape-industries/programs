//! What the agents work on, drawn alike under a pointer and a finger: what one agent did in the last
//! day, on its shelves or as its conversations, each list one Tab stop (`ways`), what stands for
//! everyone's work (`front`) until it is read, and what a piece of work is called.
use view::FontWeight;
use view::design::{Ladder, Orientation, space};
use view::prelude::*;

use super::said::Text;
use super::waiting;
use super::ways::{Way, inset, listed};
use crate::waits::held_by;
use crate::walked::List;
use crate::words::{Called, place_label};
use crate::work::{self, About, Lead, Shelf, Shelved, Stands};
use crate::{Agents, Screen};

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
                say!(nothing_in_last_day),
                say!(what_agents_are_asked_and),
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
        let every = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.usage_tab(crate::usage::Tab::Conversations, cx)
        });
        let label = say!(all_conversations);
        let every = design::button("agent-conversations", label, &ladder, &theme, every)
            .kind(design::Kind::Quiet);
        let every = view.does_its_work_stand().then_some(every);
        let did = match view.has_shelves() {
            true => shelves(view, cx, &theme, &ladder),
            false => conversations(view, cx, &theme, &ladder),
        };
        div()
            .id(ID)
            .flex()
            .flex_col()
            .child(did)
            .child(inset(div(), &ladder).py(space::MD).flex().children(every))
    });
    div()
        .flex()
        .flex_col()
        .gap(space::BLOCK)
        .child(day)
        .child(of_agent)
        .into_any_element()
}

fn conversations(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    const NAME: &str = "agent-ways";
    if view.work().opened.ready().is_none() {
        return to_come(view, &view.work(), cx, theme, ladder);
    }
    let record = view.record();
    let wanted = record.rows();
    if wanted.is_empty() {
        let words = say!(what_it_is_asked_and);
        let nothing = design::empty_state(
            "agent-idle",
            "bot",
            say!(nothing_asked_yet),
            words,
            ladder,
            theme,
        );
        return nothing.into_any_element();
    }
    if let Some(refused) = unanswered(NAME, view, wanted, cx, theme, ladder) {
        return refused;
    }
    let ways = wanted.iter();
    let ways = ways.filter_map(|conversation| Way::of_run(view, &record, *conversation));
    let ways: Vec<Way> = ways.collect();
    const LABEL: Words = crate::sentences::conversations;
    let Some(rows) = listed(
        view,
        (List::Ways, false),
        LABEL.said(),
        ways,
        cx,
        theme,
        ladder,
    ) else {
        return super::placeholders::rows(format!("{NAME}-loading"), theme, ladder)
            .into_any_element();
    };
    div()
        .id(NAME)
        .flex()
        .flex_col()
        .child(heading(NAME, LABEL.said(), theme, ladder))
        .child(rows)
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
        Shelf::Failing => say!(stopped_on_error),
        Shelf::Yours => say!(waiting_on_you),
        Shelf::Held => say!(waiting_on_others),
        Shelf::Again => say!(asking_again_by_itself),
        Shelf::Working => say!(working_now),
        Shelf::Finished => say!(finished_in_last_day),
        Shelf::Waiting => say!(waiting_on_something_else),
    }
}

fn shelves(view: &Agents, cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let work = view.work();
    let shelves = &work.shows.shelves;
    let mut page = div().flex().flex_col().gap(space::BLOCK);
    for Shelved {
        shelf, rows, more, ..
    } in shelves
    {
        let (shelf, more) = (*shelf, *more);
        let (id, label) = (shelf_id(shelf), shelf_label(shelf));
        let ways = rows.iter().map(|row| Way::of_shelf(view, row));
        let ways: Vec<Way> = ways.collect();
        let is_empty = ways.is_empty();
        let rows = listed(
            view,
            (List::Shelf(shelf), more),
            label,
            ways,
            cx,
            theme,
            ladder,
        );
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
                true => say!(show),
                false => say!(show_more),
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

pub(super) const NOT_TOLD_YET: &str = "\u{a0}";

fn known_as(lead: &Lead, called: Called) -> String {
    match &lead.place {
        None => say!(conversation_conversation, conversation = lead.conversation),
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
    let title = title.unwrap_or_else(|| match view.is_to_be_named(about) {
        true => NOT_TOLD_YET.to_owned(),
        false => known_as(lead, names),
    });
    (title, of_it)
}

/// What a line says of its piece of work: who leads it, and how it stands or what came of it.
pub(crate) fn says(view: &Agents, shelf: Shelf, row: &work::Row) -> String {
    let lead = &row.lead;
    let called = view.called();
    let (_, of_it) = self::called(view, &row.about, lead);
    let came_of_it = (shelf == Shelf::Finished).then(|| view.record());
    let came_of_it = came_of_it.and_then(|record| {
        let answer = record.answer_since_last_asked(lead.conversation)?;
        Some(Text::of(answer, &record.labels, called.names).line(called.names))
    });
    let words = match &row.stands {
        Stands::Working => of_it.unwrap_or_else(|| say!(working).to_owned()),
        Stands::Failing(reason) => say!(stopped_reason, reason),
        Stands::Again(reason) => say!(asking_again_by_itself_reason, reason),
        Stands::Held(hold) => {
            let held = held_by(hold, lead.agent, called, &view.waits());
            say!(waiting_held, held)
        }
        Stands::Stopped => say!(stopped_and_nothing_says_what).to_owned(),
        Stands::Said(word, _) => match came_of_it {
            Some(said) => format!("{word} · {said}"),
            None => word.clone(),
        },
        Stands::Answered => {
            let said = came_of_it.or(of_it);
            let said = said.or_else(|| ended(view, lead.conversation).map(str::to_owned));
            let Some(said) = said else {
                return called.name(lead.agent).to_string();
            };
            said
        }
    };
    format!("{} · {words}", called.name(lead.agent))
}

pub(super) fn ended(view: &Agents, conversation: u64) -> Option<&'static str> {
    let record = view.record();
    let is_answered = record.answer_since_last_asked(conversation).is_some();
    let is_known = is_answered || !record.is_answer_to_come(conversation);
    is_known.then_some(match is_answered {
        true => say!(answered),
        false => say!(at_rest),
    })
}

const TABS: [(Screen, Words, &str); 2] = [
    (Screen::Work, crate::sentences::work, "work"),
    (Screen::Stats, crate::sentences::stats, "stats"),
];

pub(crate) fn tabs(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let active = view.active_screen();
    let at = TABS.iter().position(|(screen, ..)| *screen == active);
    let bar = design::composite("home-tabs", Role::TabList, say!(agents))
        .orientation(Orientation::Horizontal)
        .active(at.unwrap_or(0), TABS.len())
        .on_move(cx.processor(|view: &mut Agents, index: usize, _, cx| {
            view.turn_to(TABS[index].0, cx);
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
    /// Who leads the piece of work that is open: the agent at work there, else the last that was.
    pub(crate) fn subject_lead(&self) -> Option<Lead> {
        let about = About::of_key(self.subject.as_deref()?);
        let work = self.work();
        let here = work.seats_at(&about);
        let lead = here.max_by_key(|seat| {
            let works = work.is_at_work(seat.conversation);
            (works, seat.last_moved(), seat.conversation)
        });
        lead.map(Lead::of)
    }

    pub(crate) fn subject_title(&self) -> String {
        let about = self.subject.as_deref().map(About::of_key);
        let named = about.and_then(|about| title(self, &about));
        let lead = self.subject_lead();
        let known = lead.map(|lead| known_as(&lead, self.called()));
        named.or(known).unwrap_or_else(|| say!(work).to_owned())
    }

    pub(crate) fn shows_the_front(&self) -> bool {
        !self.work().shows.shelves.is_empty()
    }

    pub(crate) fn enter_work(&mut self, subject: String, cx: &mut Context<Self>) {
        self.open_work(Some(subject), cx);
        self.keys.owe(crate::walked::Turned::Into);
    }

    pub(crate) fn open_work(&mut self, subject: Option<String>, cx: &mut Context<Self>) {
        let screen = match &subject {
            Some(_) => Screen::Subject,
            None => self.look.root(),
        };
        if self.subject != subject {
            self.opened_from = None;
        }
        self.subject = subject;
        self.go(screen, cx);
    }

    pub(crate) fn open_work_from_here(&mut self, subject: String, cx: &mut Context<Self>) {
        let from = self.screen.agent();
        self.enter_work(subject, cx);
        self.opened_from = from;
    }
}
