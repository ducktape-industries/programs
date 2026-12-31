//! The agents at work on a block or a line of a table, in the lane right of its words: each one's face, with a ring going
//! round it while its turn does, and beside one that is there alone what it does, where the margin
//! has room for the words.
use pages_contract::BlockId;
use view::design::{self, Rim, space};
use view::prelude::*;
use view::{Div, Rems, Stateful};
use working_view::{Doing, Shown};

use super::across::margin_holds_what_an_agent_does;
use super::blocks::tipped;
use super::reads::Marks;
use crate::page_lines::Beside;
use crate::{Cx, Kit, Pages};

const FACE: Rems = design::rem(18.);
const PRESSED_ACROSS: Rems = design::rem(24.);

fn rim(doing: &Doing) -> Option<Rim> {
    match doing {
        Doing::Held | Doing::Unanswered => None,
        Doing::Stopped => Some(Rim::Stopped),
        Doing::Thinking
        | Doing::Reaching { .. }
        | Doing::Tool { .. }
        | Doing::Writing
        | Doing::Waiting
        | Doing::Retrying => Some(Rim::Runs),
    }
}

fn ringed_w() -> Rems {
    let ring = f64::from(f32::from(Rim::Runs.reaches_past_the_face()));
    Rems(FACE.0 + 2. * design::rem(ring).0)
}

/// What the faces of `agents` at work take of the lane at every width of the pane.
pub(super) fn faces_w(agents: usize) -> Option<Rems> {
    let between = space::XS.0 * agents.checked_sub(1)? as f32;
    Some(Rems(ringed_w().0 * agents as f32 + between))
}

pub(super) fn says_what_it_does(
    view: &Pages,
    at: Beside,
    blocks_before_it: &[BlockId],
    marks: &Marks,
    cx: &App,
) -> bool {
    let is_alone = marks.at_work(at).len() == 1;
    let commenters = |block: &BlockId| {
        let byline = marks.bylines.get(block);
        byline.map_or(0, |by| by.commenters.len())
    };
    match blocks_before_it {
        [] => is_alone && margin_holds_what_an_agent_does(view, 0, cx),
        [block] => is_alone && margin_holds_what_an_agent_does(view, commenters(block), cx),
        _ => false,
    }
}

pub(super) fn faces(
    view: &Pages,
    at: Beside,
    marks: &Marks,
    says_what_it_does: bool,
    cx: Cx,
    k: &Kit,
) -> Vec<Stateful<Div>> {
    let agents = marks.at_work(at).iter();
    agents
        .map(|shown| face(view, at.0, shown, says_what_it_does, cx, k))
        .collect()
}

fn face(
    view: &Pages,
    id: u64,
    shown: &Shown,
    says_what_it_does: bool,
    cx: Cx,
    k: &Kit,
) -> Stateful<Div> {
    let theme = &k.theme;
    let (agent, conversation) = (shown.agent, shown.conversation);
    let opens = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
        view.open_work(agent, conversation, cx)
    });
    let key = format!("pages-row-{id}-working-{}", shown.key);
    let leads = view.work_link(agent, conversation);
    let said: SharedString = shown.said().into();
    let rim = rim(&shown.doing);
    let face = design::face(view.faces().of(agent), FACE, theme);
    let face = design::rimmed(format!("{key}-face"), face, FACE, rim, theme)
        .mx(Rim::Runs.reaches_past_the_face());
    let does = says_what_it_does.then(|| {
        let does = div()
            .id(ElementId::Name(format!("{key}-does").into()))
            .min_w_0()
            .truncate()
            .text_type(k.ladder.secondary)
            .child(shown.doing.act());
        match rim {
            Some(Rim::Runs) => design::gleams(does, theme.highlight, theme),
            _ => does.text_color(theme.highlight),
        }
    });
    let past_the_face = Rems((FACE.0 - PRESSED_ACROSS.0) / 2.);
    let mark = div()
        .id(ElementId::Name(key.into()))
        .motion(design::appears())
        .flex()
        .min_w_0()
        .h(PRESSED_ACROSS)
        .my(past_the_face)
        .items_center()
        .gap(space::XXS)
        .role(Role::Button)
        .focusable()
        .aria_label(said.clone())
        .when_some(leads, |mark, link| mark.resource(link))
        .on_click(opens)
        .consumes_click()
        .child(face)
        .children(does);
    tipped(mark, said, *theme)
}
