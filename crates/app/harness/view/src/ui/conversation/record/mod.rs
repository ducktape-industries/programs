//! What happened in a conversation, in order (`rows`): who called its agent and what else set it off,
//! what it did (`steps`) and what it said (`told`), each hung on one line (`rail`), under what it
//! holds now (`holds`). A row is drawn from what it shows alone, so a step taken next draws none of
//! those above it.
mod holds;
mod rail;
mod rows;
mod steps;
mod told;

use view::design::{Face, Ladder, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Memo, Paged, Rems, Stateful};

use self::rail::Lane;
use self::rows::Row;
use super::{Look, payload_beside, to_come};
use crate::Agents;
use crate::Sheet;
use crate::groups::Line;
use crate::moments::is_to_come;
use crate::page::Pick;
use crate::ui::{placeholders, thread_to_come};
use crate::words::steps as steps_said;

const PAGE: &str = "conversation-record";
const FACE: Face = Face::of(20.);
const CHIP: Rems = rem(32.);
const PICKS: [(Pick, Words, &str); 3] = [
    (Pick::All, crate::sentences::all, "all"),
    (Pick::Messages, crate::sentences::talk, "messages"),
    (Pick::Failed, crate::sentences::failed, "failed"),
];

fn picked(view: &Agents) -> Option<usize> {
    let picked = view.on_page.pick;
    PICKS.iter().position(|(pick, ..)| *pick == picked)
}

/// Which of the record is read, at the end of the row the tabs stand in: side by side where there is
/// room, else what is picked, which a press opens the others from.
pub(super) fn picks(view: &Agents, look: &Look, cx: &mut Context<Agents>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let at = picked(view);
    if !ladder.touch {
        let choices = PICKS.map(|(_, label, name)| {
            let id = SharedString::from(format!("record-pick-{name}"));
            (ElementId::from(id), SharedString::from(label.said()))
        });
        let pick = cx.processor(|view: &mut Agents, index: usize, _, cx| {
            view.pick(PICKS[index].0, cx);
        });
        let label = say!(what_is_shown);
        let picks = design::segmented("record-picks", label, ladder, theme, at, choices, pick);
        return picks.into_any_element();
    }
    let label = at.map_or_else(|| say!(part), |at| PICKS[at].1.said());
    let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
        view.show_sheet(Some(Sheet::Record), cx);
    });
    let press = div()
        .id("record-picks")
        .relative()
        .min_h(ladder.hit)
        .pl(space::SM)
        .flex()
        .items_center()
        .gap(space::XS)
        .text_type(look.sizes.small)
        .text_color(theme.muted);
    let press = design::pressed(press, ladder)
        .role(Role::Button)
        .aria_label(design::heard([
            say!(what_is_shown).to_owned(),
            label.to_owned(),
        ]))
        .aria_expanded(view.sheet == Some(Sheet::Record))
        .focusable()
        .on_click(open)
        .child(design::icon("list-filter", ladder.icon_row))
        .child(label)
        .child(design::icon("chevron-down", ladder.icon_row).text_color(theme.faint));
    press.into_any_element()
}

/// The same choices on a phone, in a sheet like the conversation's actions.
pub(crate) fn picks_sheet(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let dismiss = cx.listener(|view: &mut Agents, _: &(), _, cx| view.show_sheet(None, cx));
    let choices = PICKS.map(|(pick, label, name)| {
        let run = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.show_sheet(None, cx);
            view.pick(pick, cx);
        });
        let id = SharedString::from(format!("record-pick-{name}"));
        design::sheet_row(id, label.said(), ladder, theme, run).picked(view.on_page.pick == pick)
    });
    let rows = div()
        .id("record-pick-options")
        .role(Role::RadioGroup)
        .aria_label(say!(what_is_shown))
        .flex()
        .flex_col()
        .pb(space::BLOCK)
        .children(choices);
    design::sheet("record-picks-sheet", say!(what_is_shown), ladder, theme)
        .on_dismiss(dismiss)
        .child(rows)
        .into_any_element()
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

/// Whose record is read, where several agents are at one work.
fn whose(view: &Agents, look: &Look, cx: &mut Context<Agents>) -> Option<Div> {
    let read = view.conversation_read();
    let agents: Vec<(u64, u64)> = {
        let record = view.record();
        let page = record.page_lead_first().into_iter();
        page.map(|(conversation, bearing)| (conversation, bearing.row.agent))
            .collect()
    };
    if agents.len() < 2 {
        return None;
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
    let chips: Vec<Div> = chips.collect();
    let row = look.inset(div()).flex_none().py(space::SM);
    Some(row.flex().flex_wrap().gap(space::SM).children(chips))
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
    let said = say!(
        from_to_to_steps,
        from,
        to,
        steps = steps_said(stretch.leg.steps)
    );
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
    if !talk.lines.is_empty() {
        return None;
    }
    if is_to_come(moments.rows()) {
        let words = match view.on_page.pick {
            Pick::Failed => say!(what_failed_shows_here_once),
            _ => say!(what_was_asked_and_answered),
        };
        let title = say!(still_being_read_through);
        let to_come = design::empty_state("record-to-come", "clock", title, words, ladder, theme);
        return Some(to_come.into_any_element());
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
        Pick::Messages => (
            "message-square",
            say!(nothing_asked_or_answered),
            say!(what_agent_says_to_itself),
        ),
        Pick::All | Pick::Stretch(_) => (
            "message-square",
            say!(nothing_happened_yet),
            say!(what_agent_hears_and_does),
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
    let nothing = || div().id(("record-row", at)).into_any_element();
    let Some(talk) = view.talk() else {
        return nothing();
    };
    let Some(line) = talk.drawn(at) else {
        return nothing();
    };
    match line {
        Line::Told(seq) => {
            let Some((group, _)) = talk.group(seq) else {
                return nothing();
            };
            let row = Row::told(view, &talk, (group, at), &look, cx);
            row.drawn(look, cx).into_any_element()
        }
        Line::Did(seq, share) => {
            let Some(held) = talk.frames.get(seq) else {
                return to_be_read(rows::row_id(line), talk.unread.is_some(), &look);
            };
            let row = Row::did(view, &talk, (seq, share, at), held, &look, cx);
            row.drawn(look, cx).into_any_element()
        }
        Line::Forming => steps::forming(&talk, at > 0, look, cx).into_any_element(),
    }
}

fn to_be_read(id: SharedString, is_unread: bool, look: &Look) -> AnyElement {
    let words = match is_unread {
        true => design::quiet(say!(not_read), &look.theme).into_any_element(),
        false => {
            let id = format!("{id}-to-come");
            placeholders::words(id, &look.theme, &look.ladder).into_any_element()
        }
    };
    let row = look.inset(div().id(id).w_full()).py(space::XS);
    row.child(div().pl(Lane::of(look).words()).child(words))
        .into_any_element()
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
        let whose = whose(view, &look, cx);
        let stretch = stretch(view, &look, cx);
        let holds = stretch.is_none().then(|| holds::part(cx, look));
        let unread = view.talk().and_then(|talk| {
            let moments = talk.moments.as_ref();
            let moments = moments.filter(|moments| !moments.rows().is_empty());
            let refusal = moments
                .and_then(Paged::refused)
                .or(talk.holds.refused.as_ref());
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
            .flex_col();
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
        page.children(whose)
            .children(holds)
            .children(stretch)
            .children(unread)
            .child(below)
    })
}
