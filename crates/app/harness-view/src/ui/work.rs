//! An agent's shelves and the name and link of a piece of work.
use view::FontWeight;
use view::design::{Ladder, space};
use view::prelude::*;

use super::waiting;
use super::ways::{Way, inset, listed};
use crate::walked::List;
use crate::words::{Called, place_label};
use crate::work::{About, Lead, Shelf, Shelved};
use crate::{Agents, Screen};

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
        let roster = waiting("work-roster", &view.roll().roster, cx, theme, ladder);
        return roster
            .or_else(|| waiting("work", &view.work().opened, cx, theme, ladder))
            .unwrap_or_else(|| div().into_any_element());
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
    for Shelved { shelf, rows, more } in shelves {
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

pub(super) fn called(view: &Agents, about: &About, lead: &Lead) -> String {
    title(view, about).unwrap_or_else(|| match view.is_to_be_named(about) {
        true => NOT_TOLD_YET.to_owned(),
        false => known_as(lead, view.called()),
    })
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

    pub(crate) fn enter_work(&mut self, subject: String, cx: &mut Context<Self>) {
        self.open_work(subject, cx);
        self.keys.owe(crate::walked::Turned::Into);
    }

    pub(crate) fn open_work(&mut self, subject: String, cx: &mut Context<Self>) {
        if self.subject.as_ref() != Some(&subject) {
            self.opened_from = None;
        }
        self.subject = Some(subject);
        self.go(Screen::Subject, cx);
    }

    pub(crate) fn open_work_from_here(&mut self, subject: String, cx: &mut Context<Self>) {
        let from = self.screen.agent();
        self.enter_work(subject, cx);
        self.opened_from = from;
    }
}
