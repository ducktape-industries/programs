//! How a mail is shown to an agent: the control in the mail's head, the list of whom to show it to, and
//! the conversation with that agent beside the mail, or over it where only one of them has room.
use agents_trait::AskableAgent;
use view::design::{self, Nav, PickerList};
use view::prelude::*;
use view::{Anchor, Div, FrameAsked, Rems};

use super::{Cx, Look, icon_button};
use crate::show::PICKER;
use crate::{Email, words};

const SHOW: &str = "email-show";
const LIST_W: Rems = design::rem(240.);

fn face(view: &Email, agent: &AskableAgent, look: &Look) -> Div {
    let face = view.accounts.faces().of(agent.agent);
    design::face(face, look.ladder.avatar_inline, &look.theme)
}

/// The control of an open mail's head: by the face of the agent it shows the mail to, once one was picked.
pub(super) fn control(view: &Email, look: &Look, cx: Cx) -> Option<AnyElement> {
    if !view.may_show() {
        return None;
    }
    let Look { ladder, theme, .. } = look;
    let to = view.shows_to();
    let said = match to {
        Some(agent) => words::show_to(&agent.name),
        None => say!(show_to_agent).to_owned(),
    };
    let mark = match to {
        Some(agent) => face(view, agent, look).into_any_element(),
        None => design::icon("message-square", ladder.icon).into_any_element(),
    };
    let show = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| view.shows(cx));
    let is_open = view.show.picking.is_some();
    let control = match look.head_has_room {
        false => {
            let control = design::icon_button(SHOW, mark, said, ladder, theme, show);
            let control = match to {
                Some(_) => control,
                None => control.drops(is_open),
            };
            control.into_any_element()
        }
        true => {
            let hover = theme.hover;
            let row = div()
                .id(SHOW)
                .role(Role::Button)
                .aria_label(said.clone())
                .when(to.is_none(), |row| row.aria_expanded(is_open))
                .focusable()
                .on_click(show)
                .min_h(ladder.hit)
                .flex()
                .items_center()
                .gap(design::space::XS)
                .px(design::space::SM)
                .border_1()
                .border_color(theme.border_strong)
                .whitespace_nowrap()
                .hover(move |style| style.bg(hover))
                .child(mark)
                .child(said);
            design::pressed(row, ladder).into_any_element()
        }
    };
    let opens_here = !view.sees_beside(look.alone);
    let list = opens_here.then(|| list(view, Anchor::BottomRight, look, cx));
    let anchor = opens_here.then(|| anchor(view, cx));
    let held = design::picker_with(control, list.flatten()).flex_none();
    Some(held.children(anchor.flatten()).into_any_element())
}

fn anchor(view: &Email, cx: Cx) -> Option<AnyElement> {
    let open = view.show.picking.as_ref()?;
    let placed = cx.listener(|view: &mut Email, bounds: &Bounds<Pixels>, window, cx| {
        view.places_agents(*bounds, window, cx);
    });
    open.over.is_none().then(|| {
        sensor("email-show-anchor", div().size_full())
            .absolute()
            .inset_0()
            .on_bounds(placed)
            .into_any_element()
    })
}

fn list(view: &Email, corner: Anchor, look: &Look, cx: Cx) -> Option<PickerList> {
    let Look { ladder, theme, .. } = look;
    let open = view.show.picking.as_ref()?;
    let moved = cx.processor(|view: &mut Email, to: usize, _, cx| view.moves_in_agents(to, cx));
    let entered = cx.listener(|view: &mut Email, _: &(), _, cx| view.enters_agent(cx));
    let closed = cx.listener(|view: &mut Email, _: &(), _, cx| view.closes_agents(cx));
    let again = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| {
        view.look_for_agents_again(cx);
    });
    let (search, scroll) = (&open.search, &open.scroll);
    let list = design::picker_list(
        PICKER,
        say!(show_to_agent),
        open.over?,
        search,
        scroll,
        ladder,
        theme,
    )
    .out_from(corner, LIST_W)
    .placeholder(say!(find_agent))
    .active(open.active)
    .sought(view.show.is_answered(), move |window, app| {
        entered(&(), window, app);
    })
    .refused(view.show.unfound(), again)
    .on_move(moved)
    .on_dismiss(move |window, app| closed(&(), window, app));
    let now = view.shows_to().map(|agent| agent.agent);
    let choices = view.show.listed().iter().map(|agent| {
        let picked = agent.clone();
        let pick = cx.listener(move |view: &mut Email, _: &(), _, cx| {
            view.picks_agent(picked.clone(), cx);
        });
        let (wearer, size, theme) = (
            view.accounts.faces().of(agent.agent),
            ladder.avatar_inline,
            *theme,
        );
        let id = format!("{PICKER}-{}", agent.agent);
        design::picker_choice(id, agent.name.clone(), move |window, app| {
            pick(&(), window, app);
        })
        .face(move || design::face(wearer.clone(), size, &theme).into_any_element())
        .picked(now == Some(agent.agent))
    });
    Some(choices.fold(list, PickerList::choice))
}

/// The conversation with the agent the open mail is shown to, headed by whose it is, which another may be
/// picked from.
pub(super) fn talk(view: &Email, look: &Look, cx: Cx) -> Option<AnyElement> {
    let Look { ladder, theme, .. } = look;
    if !view.sees_beside(look.alone) {
        return None;
    }
    let (agent, link) = (view.beside()?, view.beside_link()?);
    let nav = match look.alone {
        true => {
            let back = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| {
                view.puts_agent_away(cx);
            });
            Nav::back(view.depth() + 1, back)
        }
        false => Nav::Child,
    };
    let picks = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| view.toggles_agents(cx));
    let is_open = view.show.picking.is_some();
    let page = design::page("email-show-page", agent.name.clone(), nav, ladder, theme)
        .leading(face(view, agent, look))
        .drops(words::picks_another_than(&agent.name), is_open, picks);
    let page = match look.alone {
        true => page,
        false => {
            let close = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| {
                view.puts_agent_away(cx);
            });
            page.trailing(icon_button(
                "email-show-close",
                "x",
                say!(close_conversation),
                look,
                close,
            ))
        }
    };
    let asked = cx.listener(|view: &mut Email, asked: &FrameAsked, _, cx| {
        view.frame_asked(asked, cx);
    });
    let given = view::Given {
        titled: true,
        ..view::Given::default()
    };
    let frame = view::embed(SharedString::from(format!("{SHOW}-{}", agent.agent)), link)
        .body()
        .shares_layer()
        .given(given.to_bytes())
        .on_ask(asked)
        .w_full()
        .flex_1()
        .min_h_0();
    let under_its_name = div().w_full().flex_none().h(design::space::HAIR);
    let list = list(view, Anchor::BottomLeft, look, cx);
    let under_its_name = design::picker_with(under_its_name, list)
        .flex_none()
        .children(anchor(view, cx));
    let held = div()
        .id("email-show-body")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(under_its_name)
        .child(frame);
    Some(page.child(held).into_any_element())
}
