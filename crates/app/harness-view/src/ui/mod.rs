//! The screens, the desktop's here and the phone's in `phone/`: both draw with what this module
//! holds (badges, folds, a pick, `setup`'s editor, a `conversation`'s page) and never with each
//! other's; their words are `words`'. Colour says something: an agent, a state.
mod agent;
mod context;
pub(crate) mod conversation;
mod create;
mod day;
mod external;
mod front;
mod hiding;
mod list;
pub(crate) mod model_pick;
mod pages;
pub(crate) mod payload;
pub(crate) mod phone;
mod placeholders;
mod plans;
pub(crate) mod said;
mod setup;
pub(crate) mod stats;
mod team;
pub(crate) mod tokens;
mod ways;
pub(crate) mod work;

use harness_contract::{AgentSetup, Thinking};
use view::design::{Face, Ladder, Rim};
use view::design::{fonts, space, text};
use view::faces::Worn;
use view::prelude::*;
use view::{Div, FontWeight, Stateful, UntilRead};

use crate::lately::Listed;
use crate::read::Unserved;
use crate::usage::Tab;
use crate::words::{
    file_link, models_link, runs_here, thinking_short, thinking_words, unserved_words,
};
use crate::{Agents, Look, Screen, State};

const LIST: f32 = 288.;
const BESIDE_THE_LIST: Pixels = px(8.);

#[derive(Clone, Copy)]
struct Panes {
    beside_the_list: bool,
    inset: Pixels,
}

impl Panes {
    fn of(view: &Agents, cx: &App) -> Self {
        Self {
            beside_the_list: view.active_screen().is_beside_the_agents(),
            inset: space::BLOCK.to_pixels(cx.rem_size()),
        }
    }

    fn docked(self, pane: Size<Pixels>) -> bool {
        let keeps = LIST + f32::from(self.inset) * 3.;
        self.beside_the_list && design::docks(pane.width.into(), keeps, LIST)
    }

    fn side(self, pane: Size<Pixels>) -> Pixels {
        match self.docked(pane) {
            true => pane.width - px(LIST) - self.inset * 3.,
            false => pane.width - self.inset * 2.,
        }
    }
}

pub(crate) fn docked(view: &Agents, cx: &App) -> bool {
    let panes = Panes::of(view, cx);
    cx.measure(move |pane| panes.docked(pane))
}

pub(crate) fn side_fits(view: &Agents, width: Pixels, cx: &App) -> bool {
    let panes = Panes::of(view, cx);
    cx.measure(move |pane| panes.side(pane) >= width)
}

/// What a front page takes from how far across it is, drawn again only where that moves.
fn front_across<T: PartialEq + Clone + 'static>(
    touch: bool,
    cx: &App,
    of: impl Fn(f32) -> T + 'static,
) -> T {
    let panes = Panes {
        beside_the_list: true,
        inset: space::BLOCK.to_pixels(cx.rem_size()),
    };
    cx.measure(move |pane| {
        let across = match touch {
            true => pane.width,
            false => panes.side(pane),
        };
        of(f32::from(across))
    })
}

fn fills(screen: Screen) -> bool {
    matches!(
        screen,
        Screen::Subject | Screen::Thread(_) | Screen::Usage(_)
    )
}

fn split(list: AnyElement, side: UntilRead, docked: bool, theme: &Theme) -> AnyElement {
    let panes = div().id("agents-panes").flex_1().min_h_0().flex();
    let list = div()
        .id("agents-list-pane")
        .overflow_y_scroll()
        .border_color(theme.border)
        .ml(-BESIDE_THE_LIST)
        .pl(BESIDE_THE_LIST)
        .child(list);
    match docked {
        true => panes
            .child(
                list.w(px(LIST) + BESIDE_THE_LIST)
                    .flex_none()
                    .pr(space::BLOCK)
                    .border_r_1(),
            )
            .child(side),
        false => panes.flex_col().gap(space::BLOCK).child(side).child(
            list.flex_1()
                .min_h_0()
                .mr(-BESIDE_THE_LIST)
                .pr(BESIDE_THE_LIST)
                .pt(space::BLOCK)
                .border_t_1(),
        ),
    }
    .into_any_element()
}

fn is_home(screen: Screen) -> bool {
    matches!(screen, Screen::Stats | Screen::Work)
}

fn has_panes(view: &Agents, cx: &App) -> bool {
    docked(view, cx) || is_home(view.active_screen())
}

fn arranged(view: &Agents, cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> UntilRead {
    let (theme, ladder) = (*theme, *ladder);
    let room = div()
        .id("agents-screen")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col();
    let which = match has_panes(view, cx) {
        true => say!(with_agents),
        false => "alone",
    };
    cx.until_read(room, which, view.is_page_read(), move |view, _, cx| {
        let docked = docked(view, cx);
        let page = side(view, docked, cx, &theme, &ladder);
        let shown = div().flex_1().min_h_0().flex().flex_col();
        match has_panes(view, cx) {
            true => {
                let list = list::render(cx, &theme, &ladder);
                let shown = shown.p(space::BLOCK);
                shown.child(split(list, page, docked, &theme))
            }
            false => shown.child(page),
        }
    })
}

fn side(
    view: &Agents,
    is_docked: bool,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> UntilRead {
    let (theme, ladder) = (*theme, *ladder);
    let room = div()
        .id("agents-side")
        .flex_1()
        .min_w_0()
        .min_h_0()
        .flex()
        .flex_col()
        .when(is_docked, |room| room.mr(-space::BLOCK));
    let (page, is_read) = (view.page_that_stands(), view.is_page_read());
    cx.until_read(room, page, is_read, move |view, _, cx| {
        let (panes, docked) = (has_panes(view, cx), docked(view, cx));
        let shown = screen(view, cx, &theme, &ladder);
        let page = div().flex_1().min_w_0().min_h_0().flex().flex_col();
        if fills(view.active_screen()) {
            let page = page.when(docked, |page| page.pl(space::BLOCK));
            return page.child(shown);
        }
        let scrolled = div()
            .id("agents-page")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .when(docked, |page| page.pl(space::BLOCK))
            .when(!panes, |page| page.p(space::BLOCK))
            .child(shown);
        page.child(scrolled)
    })
}

fn screen(view: &Agents, cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let active = view.active_screen();
    let is_tabbed = is_home(active) && view.look == Look::Work;
    if is_tabbed {
        return tabbed(view, cx, theme, ladder);
    }
    match active {
        Screen::List | Screen::Stats => stats::page(view),
        Screen::Work => work::page(cx, theme, ladder),
        Screen::Subject | Screen::Thread(_) => conversation::page(cx, theme, ladder),
        Screen::Usage(_) => conversation::used::page(cx, theme, ladder).into_any_element(),
        Screen::Create => create::render(view, cx, theme, ladder),
        Screen::Team => team::render(view, cx, theme, ladder),
        Screen::Agent(agent) | Screen::Part(agent, _) => agent::render(agent, cx, theme, ladder),
    }
}

fn tabbed(view: &Agents, cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let look = (*theme, *ladder);
    let tab = match view.active_screen() {
        Screen::Work => "work",
        _ => "stats",
    };
    let shown = div().id("home-tab");
    let shown = cx.until_read(shown, tab, view.is_tab_read(), move |view, _, cx| {
        let (theme, ladder) = &look;
        div().child(match view.active_screen() {
            Screen::Work => work::page(cx, theme, ladder),
            _ => stats::page(view),
        })
    });
    div()
        .flex()
        .flex_col()
        .gap(space::BLOCK)
        .child(work::tabs(view, cx, theme, ladder))
        .child(shown)
        .into_any_element()
}

pub(crate) fn render(view: &Agents, ladder: &Ladder, cx: &mut Context<Agents>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let panes = has_panes(view, cx);
    let strip = |strip: Stateful<Div>| match panes {
        true => strip.mx(space::BLOCK).mt(space::BLOCK),
        false => strip.m(space::BLOCK),
    };
    let screen = arranged(view, cx, &theme, ladder);
    let root = div()
        .id("agents")
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(text::BODY)
        .children({
            let strip = strip(panel("agents-notice", theme.warning_soft, &theme));
            noticed(view, strip, cx, &theme, ladder)
        })
        .children(view.under_way().map(|doing| {
            let doing = doing.to_owned();
            let strip = strip(panel("agents-doing", theme.surface, &theme)).child(
                div()
                    .flex()
                    .items_center()
                    .gap(space::XS)
                    .child(doing.clone())
                    .child(design::spinner("agents-doing-spinner", doing, &theme)),
            );
            design::passes_over_content("agents-doing-over", strip, &theme)
        }))
        .child(screen)
        .children(crate::policies::sheet(view, ladder, &theme))
        .child(view.told.tells(TOLD, view.tells(), cx))
        .role(Role::Group)
        .aria_label(say!(agents));
    let root = view.keys.ends_at_an_act(root, |view| &mut view.keys, cx);
    agent::over(view, root.into_any_element(), cx, &theme, ladder)
}

pub(crate) fn waiting<T>(
    name: &str,
    slot: &Loadable<T>,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    waiting_as(placeholders::rows, name, slot, cx, theme, ladder)
}

/// What stands in the list's place until it is read, and until whose agents are the reader's own is.
pub(crate) fn agents_to_come(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    const LISTED: &str = "agents";
    match view.is_seated {
        true => waiting(LISTED, &view.roll().roster, cx, theme, ladder),
        false => waiting(LISTED, &Loadable::<()>::Idle, cx, theme, ladder),
    }
}

fn managed_to_come(
    view: &Agents,
    cx: &Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    const ID: &str = "managed-agents";
    view.me?;
    let roll = view.roll();
    let read = &roll.external;
    if let Some(why) = read.unread().or(read.refused()) {
        let sentence = design::sentence(why);
        if read.is_tried() {
            return Some(design::refused_again(ID, sentence, ladder, theme));
        }
        let retry = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| {
            crate::told::tell(&view.roll, cx, crate::roll::Roll::try_external)
        });
        return Some(design::refused(ID, sentence, ladder, theme, retry));
    }
    read.ready().is_none().then(|| {
        design::coming(ID, crate::sentences::reading, ladder, theme)
            .rows(design::Lead::Face, 1)
            .build()
    })
}

/// What stands for `slot` until it is read: `shape`, laid out as what it reads is, or its refusal.
pub(crate) fn waiting_as<T>(
    shape: impl FnOnce(String, &Theme, &Ladder) -> Stateful<Div>,
    name: &str,
    slot: &Loadable<T>,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    match slot {
        Loadable::Idle | Loadable::Loading(_) => {
            Some(shape(format!("{name}-loading"), theme, ladder).into_any_element())
        }
        Loadable::Failed(refusal) => {
            let retry = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.read_again(cx));
            Some(
                design::refused(name, design::sentence(refusal), ladder, theme, retry)
                    .into_any_element(),
            )
        }
        Loadable::Ready(_) | Loadable::Reloading(..) => None,
    }
}

pub(crate) fn back(
    id: &'static str,
    label: String,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let go = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.back(cx));
    design::back_to(id, label, ladder, theme, go)
}

pub(crate) fn panel(id: &'static str, background: Hsla, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap(space::XS)
        .p(space::LG)
        .border_1()
        .border_color(theme.border)
        .bg(background)
}

pub(crate) fn caption(words: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .text_type(text::SECONDARY)
        .text_color(theme.muted)
        .child(words.into())
}

pub(crate) fn listed_face(listed: &Listed, size: impl Into<Face>, theme: &Theme) -> Stateful<Div> {
    let id = format!("agent-{}-face", listed.agent);
    worn_face(id, listed.worn.clone(), listed.rim, size.into(), theme)
}

/// An agent's face as it stands now.
fn face_by_now(
    id: impl Into<ElementId>,
    view: &Agents,
    agent: u64,
    card: Option<&crate::read::Card>,
    size: impl Into<Face>,
    theme: &Theme,
    cx: &App,
) -> Stateful<Div> {
    let (rim, stirs) = card.map_or((None, None), |card| view.at_work(card, None, cx));
    let worn = view.faces().stirring(agent, stirs);
    worn_face(id, worn, rim, size.into(), theme)
}

fn worn_face(
    id: impl Into<ElementId>,
    worn: Worn,
    rim: Option<Rim>,
    size: Face,
    theme: &Theme,
) -> Stateful<Div> {
    let snores = worn.stirs.and_then(design::Stirs::nods_off);
    let face = design::stirring(worn, size, theme);
    design::rimmed(id, face, size, rim, theme)
        .children(snores.map(|after_ms| design::snores(after_ms, size, theme)))
}

pub(crate) fn fact(label: &'static str, value: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(space::HAIR)
        .min_w(px(96.))
        .child(caption(label, theme))
        .child(div().font_weight(FontWeight::MEDIUM).child(value.into()))
}

pub(crate) fn state_words(state: State) -> &'static str {
    match state {
        State::Idle => say!(idle),
        State::External => say!(runs_elsewhere),
        State::Working => say!(working),
        State::Stuck => say!(stuck),
        State::Unserved => say!(cant_answer),
        State::Unconfigured => say!(not_configured),
        State::Suspended => say!(suspended),
        State::Revoked => say!(revoked),
    }
}

fn state_ink(state: State, theme: &Theme) -> (Hsla, Hsla) {
    match state {
        State::Idle | State::External | State::Suspended | State::Revoked => {
            (theme.muted, theme.surface_raised)
        }
        State::Working => (theme.highlight, theme.highlight_soft),
        State::Stuck => (theme.warning, theme.warning_soft),
        State::Unserved | State::Unconfigured => (theme.danger, theme.danger_soft),
    }
}

const DOT: Pixels = px(6.);

pub(crate) fn state_badge(
    id: impl Into<ElementId>,
    state: State,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let (foreground, background) = state_ink(state, theme);
    let mark = match state {
        State::Suspended => design::icon("pause", ladder.secondary.size)
            .text_color(foreground)
            .into_any_element(),
        _ => div()
            .size(DOT)
            .flex_none()
            .rounded_full()
            .bg(foreground)
            .into_any_element(),
    };
    let tag = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(space::XXS)
        .bg(background)
        .text_color(foreground);
    match ladder.touch {
        true => tag
            .h(px(design::height::touch::BADGE as f32))
            .px(space::XS)
            .text_type(ladder.secondary)
            .font_weight(FontWeight::MEDIUM),
        false => tag
            .px(space::XXS)
            .py(space::HAIR)
            .text_type(ladder.secondary),
    }
    .child(mark)
    .child(state_words(state))
}

pub(crate) fn current_badge(
    id: impl Into<ElementId>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    design::badge(
        id,
        say!(current),
        ladder,
        theme.highlight,
        theme.highlight_soft,
    )
}

pub(crate) fn closed_badge(
    id: impl Into<ElementId>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    design::badge(id, say!(closed), ladder, theme.muted, theme.surface_raised)
}

pub(crate) fn failing_badge(
    id: impl Into<ElementId>,
    failing: Option<&harness_contract::FinalError>,
    closed: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    let failing = failing.filter(|_| !closed)?;
    let badge = design::badge(
        id,
        say!(failing),
        ladder,
        theme.danger,
        theme.surface_raised,
    )
    .role(Role::Image)
    .aria_label(say!(failing))
    .aria_description(crate::words::failing_words(failing));
    Some(badge)
}

pub(crate) fn agent_gone(agent: u64, theme: &Theme, ladder: &Ladder) -> impl IntoElement + use<> {
    design::empty_state(
        "agent-gone",
        "bot-off",
        say!(not_run_here),
        say!(account_agent_isnt_run_here, agent),
        ladder,
        theme,
    )
}

/// Whether its day stands under the tabs and says how the agent stands, so the head does not. A day
/// that could not be read says nothing.
fn is_said_by_its_day(view: &Agents) -> bool {
    view.usage().tab == Tab::Record && view.work().opened.failed().is_none()
}

/// Whether its manager can still do anything to it here.
fn takes_an_act(setup: &AgentSetup) -> bool {
    setup.standing != identity_role::Standing::Revoked || runs_here(&setup.configured)
}

/// What stands in an agent's place until it is read, and the roster that says what it does.
pub(crate) fn agent_to_come(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let opens_on_its_day = matches!(view.screen, Screen::Agent(_)) && is_said_by_its_day(view);
    let its_day = opens_on_its_day.then(|| day::Sizes::of(view, ladder, cx));
    let shape = move |id: String, theme: &Theme, ladder: &Ladder| match its_day {
        Some(sizes) => day::to_come(id, &sizes, theme, ladder),
        None => placeholders::rows(id, theme, ladder),
    };
    let read = view.detail();
    if let Some(shown) = waiting_as(shape, "agent", &read.data, cx, theme, ladder) {
        return Some(shown);
    }
    if read
        .data
        .ready()
        .is_some_and(|detail| detail.setup.is_none())
    {
        return None;
    }
    let roll = view.roll();
    waiting_as(shape, "agent-roster", &roll.roster, cx, theme, ladder)
}

pub(crate) fn thread_gone(id: u64, theme: &Theme, ladder: &Ladder) -> impl IntoElement + use<> {
    design::empty_state(
        "thread-gone",
        "message-square",
        say!(no_such_conversation),
        say!(there_is_no_conversation_id, id),
        ladder,
        theme,
    )
}

/// What stands in a conversation's place until it is read, or where harness holds none.
pub(crate) fn thread_to_come(
    view: &Agents,
    id: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let Some(talk) = view.talk() else {
        return waiting("thread", &Loadable::<()>::Idle, cx, theme, ladder);
    };
    if let Some(shown) = waiting("thread", &talk.transcript, cx, theme, ladder) {
        return Some(shown);
    }
    let is_gone = talk.shown().is_none();
    is_gone.then(|| thread_gone(id, theme, ladder).into_any_element())
}

pub(crate) fn meter(
    context: harness_contract::Context,
    window: Option<u64>,
    threshold: Option<u64>,
    width: f32,
    theme: &Theme,
) -> Option<Div> {
    let window = window.filter(|window| *window > 0)?;
    let mark = threshold.filter(|at| *at < window).map(|at| {
        div()
            .absolute()
            .top_0()
            .left(view::relative(at as f32 / window as f32))
            .w(space::HAIR)
            .h_full()
            .bg(theme.warning)
    });
    let full = match context {
        harness_contract::Context::Measured(tokens) => (tokens as f32 / window as f32).min(1.),
        harness_contract::Context::Overflowed => 1.,
    };
    Some(
        div()
            .flex_none()
            .w(px(width))
            .max_w_full()
            .h(px(4.))
            .relative()
            .bg(theme.border)
            .child(div().w(view::relative(full)).h_full().bg(theme.foreground))
            .children(mark),
    )
}

pub(crate) fn thinking_choices() -> Vec<Option<Thinking>> {
    std::iter::once(None)
        .chain(Thinking::ALL.iter().copied().map(Some))
        .collect()
}

pub(crate) fn thinking_picker(
    id: &'static str,
    picked: Option<Thinking>,
    ladder: &Ladder,
    theme: &Theme,
    on_pick: impl Fn(Option<Thinking>, &mut view::Window, &mut App) + 'static,
) -> Stateful<Div> {
    let choices = thinking_choices();
    let at = choices.iter().position(|choice| *choice == picked);
    let labels: Vec<(ElementId, SharedString)> = choices
        .iter()
        .enumerate()
        .map(|(index, choice)| {
            (
                ElementId::Name(format!("{id}-{index}").into()),
                SharedString::from(match ladder.touch {
                    true => thinking_short(*choice),
                    false => thinking_words(*choice),
                }),
            )
        })
        .collect();
    design::segmented(
        id,
        say!(thinking),
        ladder,
        theme,
        at,
        labels,
        move |index, window, app| on_pick(choices[index], window, app),
    )
}

pub(crate) fn nobody_answers(
    id: &'static str,
    view: &Agents,
    unserved: &Unserved,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let words = unserved_words(unserved);
    let models = mends(unserved, format!("{id}-models"), view, theme, ladder);
    panel(id, theme.danger_soft, theme)
        .child(div().font_weight(FontWeight::MEDIUM).child(words))
        .children(models.map(|models| div().flex().pt(space::XS).child(models)))
}

/// The way to Models where an agent goes unanswered for want of an account, which nothing else mends.
pub(crate) fn mends(
    unserved: &Unserved,
    id: String,
    view: &Agents,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<design::Button<impl Fn(&ClickEvent, &mut view::Window, &mut App) + 'static + use<>>> {
    let wants_an_account = matches!(unserved, Unserved::NoAccount(_));
    opens_models(id, view, theme, ladder).filter(|_| wants_an_account)
}

/// A press that goes to what mends what is said beside it.
pub(crate) fn opens(
    id: String,
    words: &'static str,
    link: String,
    theme: &Theme,
    ladder: &Ladder,
) -> design::Button<impl Fn(&ClickEvent, &mut view::Window, &mut App) + 'static + use<>> {
    design::open_button(SharedString::from(id), words, link, ladder, theme)
}

/// The way to Models, where a provider's accounts are added and mended.
pub(crate) fn opens_models(
    id: String,
    view: &Agents,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<design::Button<impl Fn(&ClickEvent, &mut view::Window, &mut App) + 'static + use<>>> {
    models_link(view).map(|link| opens(id, say!(open_models), link, theme, ladder))
}

/// A press that asks harness `op`: busy while that is under way, and shut while another act is.
fn asks<F>(button: design::Button<F>, view: &Agents, op: &harness_contract::Op) -> design::Button<F>
where
    F: Fn(&ClickEvent, &mut view::Window, &mut App) + 'static,
{
    let acting = view.acting.as_ref();
    let is_asked = acting.is_some_and(|act| act.sent.asks.as_ref() == Some(op));
    button.busy(is_asked).enabled(is_asked || acting.is_none())
}

/// On the strip each look draws it on: what went wrong, until it was read or the reader acts again,
/// else that a link leads nowhere, until the reader goes on, since nothing else here says so.
fn noticed(
    view: &Agents,
    strip: Stateful<Div>,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Div> {
    const OVER: &str = "agents-notice-over";
    let line = |words: String, put_away: design::PutAway| {
        let glyph = design::icon("x", ladder.icon);
        let dismiss = design::icon_button(
            "agents-notice-dismiss",
            glyph,
            say!(dismiss),
            ladder,
            theme,
            put_away,
        );
        strip
            .flex_row()
            .items_center()
            .gap(space::SM)
            .child(div().flex_1().min_w_0().child(words))
            .child(dismiss)
    };
    if let Some(notice) = view.notice.clone() {
        let dismiss = cx.listener(|view: &mut Agents, _: &(), _, cx| {
            view.notice = None;
            cx.notify();
        });
        let words = notice.clone();
        let line = |put_away: design::PutAway| line(notice, put_away);
        return Some(design::goes_over_content(OVER, words, theme, dismiss, line));
    }
    let nowhere = view.led_nowhere()?.to_owned();
    let dismiss = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| {
        view.led = None;
        cx.notify();
    });
    let line = line(nowhere, Box::new(dismiss));
    Some(design::stays_over_content(OVER, line, theme))
}

pub(crate) const REVOKED: &str = "agents-revoked";

pub(crate) fn opened(view: &Agents, key: &str, starts_open: bool) -> bool {
    starts_open != view.open.contains(key)
}

pub(crate) fn toggler(
    key: String,
    cx: &mut Context<Agents>,
) -> impl Fn(&ClickEvent, &mut view::Window, &mut App) + 'static {
    cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
        if !view.open.remove(&key) {
            view.open.insert(key.clone());
        }
        cx.notify();
    })
}

pub(crate) fn fold(
    key: String,
    open: bool,
    label: impl IntoElement,
    caption: Option<String>,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let toggle = toggler(key.clone(), cx);
    div()
        .id(SharedString::from(key))
        .flex()
        .items_center()
        .gap(space::SM)
        .min_h(ladder.hit)
        .role(Role::Button)
        .aria_expanded(open)
        .focusable()
        .on_click(toggle)
        .consumes_click()
        .map(|row| design::pressed_row(design::wraps(row, ladder), ladder))
        .child(design::fold_mark(open, ladder.icon_row).text_color(theme.faint))
        .child(label)
        .children(caption.map(|caption| {
            design::one_line(div().min_w_0(), ladder)
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(caption)
        }))
}

/// Where a [`fold`] would open on nothing: what it is called and what is said of it, and no press.
fn holds_nothing(label: &'static str, said: String, theme: &Theme, ladder: &Ladder) -> Div {
    let line = div().flex().items_center().gap(space::SM).min_h(ladder.hit);
    design::wraps(line, ladder)
        .child(div().flex_none().w(ladder.icon_row))
        .child(label)
        .child(
            design::one_line(div().min_w_0(), ladder)
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(said),
        )
}

pub(crate) fn pick(
    id: impl Into<ElementId>,
    picked: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    picked_row(id, picked, theme, ladder)
        .role(Role::Button)
        .aria_toggled(picked.into())
        .focusable()
}

fn picked_row(
    id: impl Into<ElementId>,
    picked: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let row = div()
        .id(id)
        .flex()
        .items_center()
        .gap(space::LG)
        .min_h(ladder.row)
        .px(space::LG)
        .border_1()
        .border_color(match picked {
            true => theme.foreground,
            false => theme.border,
        });
    design::pressed_row(design::wraps(row, ladder), ladder)
}

/// The way to the file an agent is configured in, for whoever has to mend it.
fn opens_the_file(
    view: &Agents,
    setup: &AgentSetup,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<design::Button<impl Fn(&ClickEvent, &mut view::Window, &mut App) + 'static + use<>>> {
    let id = "agent-problem-file".to_owned();
    file_link(&view.chain, view.files.program(), &setup.path)
        .map(|link| opens(id, say!(open_file), link, theme, ladder))
}

/// What a rename says under its field while no name is in it.
fn unnamed(view: &Agents, theme: &Theme) -> Option<Stateful<Div>> {
    let is_empty = view.rename.text().trim().is_empty();
    let is_said = view.is_unnamed & is_empty;
    is_said.then(|| refusal("agent-rename-problem", say!(name_agent).to_owned(), theme))
}

fn refusal(id: impl Into<ElementId>, why: String, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .text_color(theme.danger)
        .role(Role::Alert)
        .aria_live(view::accesskit::Live::Assertive)
        .child(why)
}

const TOLD: &str = "agents-told";

fn flow() -> Div {
    div().min_w_0().max_w_full().whitespace_normal()
}

fn part_head(id: impl Into<ElementId>, line: Div) -> Stateful<Div> {
    line.id(id).role(Role::Heading).aria_level(2)
}

fn folded_head(fold: impl IntoElement, key: &str) -> Stateful<Div> {
    let id = SharedString::from(format!("{key}-head"));
    part_head(id, div()).child(fold)
}

pub(crate) fn copy_chip(
    id: impl Into<ElementId>,
    words: String,
    answer: Option<design::Answered>,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let label = div().min_w_0().child(words.clone());
    let chip = flow()
        .min_h(ladder.hit)
        .font_family(fonts::FAMILY_MONO)
        .text_type(ladder.secondary);
    copy_as(chip.id(id), label, words, answer, cx, theme)
}

/// A clock can stand for the full date and frame number it copies.
pub(crate) fn copy_as(
    chip: Stateful<Div>,
    label: Div,
    words: String,
    answer: Option<design::Answered>,
    cx: &mut Context<Agents>,
    theme: &Theme,
) -> Stateful<Div> {
    let theme = *theme;
    let text = words.clone();
    let copy =
        cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.copy(text.clone(), cx));
    chip.text_color(theme.muted)
        .hover(move |style| style.text_color(theme.foreground))
        .role(Role::Button)
        .aria_label(say!(copy_words, words))
        .focusable()
        .on_click(copy)
        .flex()
        .items_center()
        .gap(space::XS)
        .relative()
        .child(label)
        .children(answer.map(|answered| {
            let said = say!(copied_words, words);
            let mark = design::done_mark(said, answered, text::SECONDARY.size, &theme);
            let beside = div().absolute().right_full().top_0().h_full().pr(space::XS);
            beside.flex().items_center().child(mark)
        }))
}

pub(crate) fn sessions_toggle(
    detail: &crate::read::Detail,
    cx: &Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let choices: [(ElementId, SharedString); 2] = [
        ("agent-sessions-open".into(), say!(open).into()),
        ("agent-sessions-closed".into(), say!(closed).into()),
    ];
    design::segmented(
        "agent-sessions",
        say!(conversations_shown),
        ladder,
        theme,
        Some(usize::from(detail.closed)),
        choices,
        cx.processor(|view: &mut Agents, picked: usize, _, cx| view.show_sessions(picked == 1, cx)),
    )
}

fn detail_refused(
    id: &str,
    read: &crate::detail::Detailed,
    cx: &Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    let why = design::sentence(read.data.refused()?);
    let retry = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.read_again(cx));
    Some(design::refused(id, why, ladder, theme, retry))
}

/// What stands under an agent's conversations: why they were not read again, and the way to more.
pub(crate) fn sessions_more(
    read: &crate::detail::Detailed,
    cx: &Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<impl IntoElement + use<>> {
    let unread = detail_refused("agent-sessions-unread", read, cx, theme, ladder);
    let has_more = read.data.ready().is_some_and(|detail| detail.more);
    let more = has_more.then(|| {
        let more = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.read_more(cx));
        let button = design::button("agent-sessions-more", say!(more), ladder, theme, more);
        let button = button.kind(design::Kind::Outline);
        div().py(space::SM).child(button)
    });
    (unread.is_some() || more.is_some()).then(|| div().children(unread).children(more))
}
