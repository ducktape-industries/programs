//! A conversation's page, one under a pointer and under a finger: how far its work has come on one tab
//! and every step of it on the other, with what it uses over it (`used`). Each part is drawn from what
//! it shows alone, so a step an agent takes draws the line that says it and nothing else. A link's card
//! (`card`) holds the same parts, but for what only its screen has.
mod about;
mod before;
mod call;
mod hours;
mod kinds;
mod made;
mod now;
mod record;
mod stands;
pub(crate) mod used;

use harness_contract::rooms::program_now;
use resource_trait::Resource;
use view::design::{Face, Ladder, Orientation, POINTER, TOUCH, Type, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Linked, Memo, Rems, Stateful, Window};

pub(super) use self::record::picks_sheet;
use super::{back, docked, payload, placeholders, thread_gone, waiting_as};
use crate::page::Tab;
use crate::places::{Opening, is_a_room};
use crate::record::{Says, State};
use crate::words::conversation_label;
use crate::{Agents, Screen};

const PAGE: &str = "conversation";
const PROGRESS: &str = "conversation-progress";
const TOLD: &str = "conversation-told";
const WRITE: &str = "conversation-write";
const TABS: [(Tab, Words); 2] = [
    (Tab::Progress, crate::sentences::progress),
    (Tab::Record, crate::sentences::record),
];

impl Tab {
    fn key(self) -> &'static str {
        match self {
            Tab::Progress => "progress",
            Tab::Record => "record",
        }
    }
}

/// What tells one state from another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ink {
    Highlight,
    Warning,
    Danger,
    Good,
    Muted,
    Plain,
}

impl Ink {
    pub(super) fn of(tone: store::standings::Tone) -> Ink {
        use store::standings::Tone;
        match tone {
            Tone::Good => Ink::Good,
            Tone::Warning => Ink::Warning,
            Tone::Danger => Ink::Danger,
            Tone::Quiet => Ink::Muted,
        }
    }

    pub(super) fn hue(self, theme: &Theme) -> Hsla {
        match self {
            Ink::Highlight => theme.highlight,
            Ink::Warning => theme.warning,
            Ink::Danger => theme.danger,
            Ink::Good => theme.success,
            Ink::Muted => theme.muted,
            Ink::Plain => theme.foreground,
        }
    }
}

/// How large the page is drawn in the room it has.
#[derive(Clone, Copy)]
struct Sizes {
    title: Type,
    small: Type,
    face: Face,
    beside_the_face: Rems,
    state: Type,
    now: Type,
    answer: Type,
    section: Type,
    words: Type,
    gutter: Rems,
    apart: Rems,
    high: f32,
    gap: Rems,
}

const UNDER_A_FINGER: Sizes = Sizes {
    title: TOUCH.title,
    small: TOUCH.secondary,
    face: Face::of(56.),
    beside_the_face: rem(16.),
    state: TOUCH.title,
    now: TOUCH.title,
    answer: TOUCH.body,
    section: TOUCH.body,
    words: TOUCH.body,
    gutter: rem(62.),
    apart: rem(24.),
    high: 48.,
    gap: rem(3.),
};

const IN_A_WINDOW: Sizes = Sizes {
    title: POINTER.title,
    small: POINTER.secondary,
    face: Face::of(72.),
    beside_the_face: rem(16.),
    state: POINTER.title,
    now: POINTER.title,
    answer: POINTER.body,
    section: POINTER.body,
    words: POINTER.body,
    gutter: rem(66.),
    apart: rem(24.),
    high: 64.,
    gap: rem(4.),
};

impl Sizes {
    /// Among the words of a message, none of which is as large as a page's.
    fn in_a_card(self) -> Sizes {
        Sizes {
            title: self.words,
            face: Face::of(32.),
            beside_the_face: space::MD,
            state: self.words,
            now: self.words,
            answer: self.words,
            ..self
        }
    }
}

/// What every part of the page is drawn with.
#[derive(Clone, Copy)]
struct Look {
    sizes: Sizes,
    ladder: Ladder,
    theme: Theme,
    left: Rems,
    right: Rems,
    bleed: Rems,
}

impl Look {
    fn of(view: &Agents, cx: &App, theme: &Theme, ladder: &Ladder) -> Look {
        let none = rem(0.);
        let (left, right, bleed) = match (ladder.touch, docked(view, cx)) {
            (true, _) => (space::BLOCK, space::BLOCK, none),
            (false, true) => (none, space::BLOCK, space::BLOCK),
            (false, false) => (rem(24.), rem(24.), none),
        };
        Look {
            left,
            right,
            bleed,
            ..Look::flush(theme, ladder)
        }
    }

    fn flush(theme: &Theme, ladder: &Ladder) -> Look {
        let none = rem(0.);
        Look {
            sizes: match ladder.touch {
                true => UNDER_A_FINGER,
                false => IN_A_WINDOW,
            },
            ladder: *ladder,
            theme: *theme,
            left: none,
            right: none,
            bleed: none,
        }
    }

    fn in_a_card(theme: &Theme, ladder: &Ladder) -> Look {
        let page = Look::flush(theme, ladder);
        Look {
            sizes: page.sizes.in_a_card(),
            ..page
        }
    }

    fn inset<E: Styled>(&self, element: E) -> E {
        element.pl(self.left).pr(self.right)
    }

    fn section(&self, id: &'static str, label: &'static str) -> Stateful<Div> {
        div()
            .id(id)
            .pb(space::SM)
            .role(Role::Heading)
            .aria_level(2)
            .text_type(self.sizes.section)
            .font_weight(FontWeight::SEMIBOLD)
            .child(label)
    }
}

fn said_in(view: &Agents, record: &State, at: &Resource) -> String {
    if !is_a_room(at) {
        let program = program_now(&at.program, view.keeps_rooms.program());
        return say!(in_program, program = design::program_called(program));
    }
    if rooms_trait::direct::is_direct(&at.id) {
        return say!(in_direct_message).to_owned();
    }
    let named = record.room_name(at).map(str::to_owned);
    let named = named.or_else(|| view.called().room(&at.id));
    match named {
        Some(name) => say!(in_name, name = name.trim_start_matches('#')),
        None => say!(in_room).to_owned(),
    }
}

pub(crate) fn page(cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let (theme, ladder) = (*theme, *ladder);
    let page = cx.part(PAGE, move |view, _, cx| {
        let look = Look::of(view, cx, &theme, &ladder);
        let (tab, is_read) = (view.on_page.tab, view.is_conversations_tab_read());
        let room = div()
            .id("conversation-tab")
            .flex_1()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col();
        let shown = cx.until_read(room, tab.key(), is_read, move |_, _, cx| {
            let page = div().flex_1().min_h_0().min_w_0().flex().flex_col();
            match tab {
                Tab::Progress => page.child(progress(cx, theme, ladder)),
                Tab::Record => page.child(record::page(cx, theme, ladder)),
            }
        });
        let back = (!ladder.touch).then(|| {
            let to = view.parent_name();
            let to = back("conversation-back", to, cx, &theme, &ladder);
            look.inset(div())
                .flex_none()
                .flex()
                .items_center()
                .justify_between()
                .child(to)
                .children(usage(view, &look, cx))
        });
        div()
            .id(PAGE)
            .relative()
            .flex_1()
            .size_full()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .child(told(cx))
            .children(back)
            .child(tabs(view, &look, cx))
            .child(shown)
            .when(ladder.touch, |page| page.child(write(cx, look)))
    });
    page.into_any_element()
}

fn told(cx: &Context<Agents>) -> Memo {
    cx.part(TOLD, move |view, _, cx| {
        let place = match &view.subject {
            Some(subject) => format!("{TOLD}-{subject}"),
            None => {
                let thread = view.screen.thread().unwrap_or_default();
                format!("{TOLD}-thread-{thread}")
            }
        };
        let is_read = !view.record().is_unread();
        let told = is_read.then(|| {
            let said = view.tells_of_the_page();
            view.told_of_an_answer.tells(place, said, cx)
        });
        div().id(TOLD).children(told)
    })
}

fn usage(view: &Agents, look: &Look, cx: &mut Context<Agents>) -> Option<AnyElement> {
    let conversation = view.conversation_read()?;
    let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
        view.enter(Screen::Usage(conversation), cx);
    });
    let (label, id) = (say!(usage_and_context), "conversation-usage");
    let button = design::button(id, label, &look.ladder, &look.theme, open);
    Some(button.kind(design::Kind::Quiet).into_any_element())
}

fn tabs(view: &Agents, look: &Look, cx: &mut Context<Agents>) -> Div {
    let Look { ladder, theme, .. } = look;
    let shown = view.on_page.tab;
    let at = TABS.iter().position(|(tab, _)| *tab == shown);
    let bar = design::composite("conversation-tabs", Role::TabList, say!(conversation))
        .orientation(Orientation::Horizontal)
        .active(at.unwrap_or(0), TABS.len())
        .on_move(cx.processor(|view: &mut Agents, index: usize, _, cx| {
            view.show_tab(TABS[index].0, cx);
        }));
    let items = bar.items();
    let tabs = TABS.into_iter().enumerate().map(|(index, (tab, label))| {
        let click = items.click(index);
        let picked = tab == shown;
        let id = SharedString::from(format!("conversation-tab-{}", tab.key()));
        items.placed(
            index,
            design::tab(id, label, picked, ladder, theme, click),
            Role::Tab,
        )
    });
    let tabs: Vec<_> = tabs.collect();
    let strip = design::strip(bar.build().flex().children(tabs), ladder, theme);
    let picks = (shown == Tab::Record).then(|| record::picks(view, look, cx));
    let row = div()
        .flex_none()
        .flex()
        .items_center()
        .gap(space::SM)
        .border_b_1()
        .border_color(theme.border);
    let row = match ladder.touch {
        true => row.pr(look.right),
        false => look.inset(row),
    };
    row.child(strip.flex_1().min_w_0().border_b_0())
        .children(picks)
}

fn payload_beside(view: &Agents, look: &Look, cx: &mut Context<Agents>) -> Option<Stateful<Div>> {
    let Look { ladder, theme, .. } = look;
    if ladder.touch {
        return None;
    }
    let opened = payload::body(view, cx, theme, ladder)?;
    Some(
        div()
            .id("conversation-payload")
            .flex_1()
            .max_w(rem(384.))
            .min_w_0()
            .overflow_y_scroll()
            .border_l_1()
            .border_t_1()
            .border_color(theme.border)
            .p(space::LG)
            .child(opened),
    )
}

fn to_come(view: &Agents, look: &Look, cx: &mut Context<Agents>) -> Option<AnyElement> {
    const NAME: &str = "conversation";
    let Look { ladder, theme, .. } = look;
    let record = view.record();
    let wanted = record.page_ids();
    if wanted.is_empty() {
        let work = view.work();
        let unread = waiting_as(
            placeholders::progress,
            NAME,
            &work.opened,
            cx,
            theme,
            ladder,
        );
        let is_on_its_way = !work.recorded(view.look).is_empty();
        return Some(unread.unwrap_or_else(|| match is_on_its_way {
            true => {
                placeholders::progress(format!("{NAME}-loading"), theme, ladder).into_any_element()
            }
            false => nothing(look),
        }));
    }
    if let Some(refusal) = record.refusal(wanted) {
        let again = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.record_again(cx));
        let why = design::sentence(refusal);
        return Some(design::refused(NAME, why, ladder, theme, again).into_any_element());
    }
    if record.is_unread() {
        let to_come = placeholders::progress(format!("{NAME}-loading"), theme, ladder);
        return Some(to_come.into_any_element());
    }
    let is_nowhere = record.lead().is_none();
    is_nowhere.then(|| thread_gone(wanted[0], theme, ladder).into_any_element())
}

fn nothing(look: &Look) -> AnyElement {
    design::empty_state(
        "conversation-empty",
        "bot",
        say!(nothing_in_last_day),
        say!(what_agents_did_for_this),
        &look.ladder,
        &look.theme,
    )
    .into_any_element()
}

fn progress(cx: &Context<Agents>, theme: Theme, ladder: Ladder) -> Memo {
    cx.part(PROGRESS, move |view, _, cx| {
        let look = Look::of(view, cx, &theme, &ladder);
        let page = div()
            .id(PROGRESS)
            .flex_1()
            .min_h_0()
            .ml(-look.bleed)
            .pl(look.bleed)
            .overflow_y_scroll()
            .flex()
            .flex_col();
        if let Some(to_come) = to_come(view, &look, cx) {
            return page.child(look.inset(div()).py(space::LG).child(to_come));
        }
        let is_answered = {
            let record = view.record();
            matches!(record.said_under_the_face(), Some((Says::Answer(_), _)))
        };
        let page = page
            .child(about::part(cx, look))
            .child(stands::part(cx, look));
        let page = match is_answered {
            true => page
                .child(made::part(cx, look))
                .child(now::part(cx, look))
                .child(hours::part(cx, look)),
            false => page
                .child(now::part(cx, look))
                .child(hours::part(cx, look))
                .child(made::part(cx, look)),
        };
        page.child(before::part(cx, look))
    })
}

/// How what a card's link names stands, by what `to_come` says of it.
pub(crate) fn linked(view: &Agents) -> Linked {
    let record = view.record();
    let wanted = record.page_ids();
    if wanted.is_empty() {
        let work = view.work();
        let is_on_its_way = !work.recorded(view.look).is_empty();
        return match &work.opened {
            Loadable::Failed(_) => Linked::Missing,
            opened if opened.ready().is_some() && !is_on_its_way => Linked::Missing,
            _ => Linked::ToBeRead,
        };
    }
    if record.refusal(wanted).is_some() {
        return Linked::Missing;
    }
    match (record.is_unread(), record.lead()) {
        (true, _) => Linked::ToBeRead,
        (false, None) => Linked::Missing,
        (false, Some(_)) => Linked::Read,
    }
}

/// What the page tells first, for a link's card. What was last said stands there however the work
/// stands: where the page has it among what was before, the card shows that one alone.
pub(crate) fn card(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let look = Look::in_a_card(theme, ladder);
    if let Some(to_come) = to_come(view, &look, cx) {
        return vec![to_come];
    }
    let said = now::said(view, &look, cx).or_else(|| before::newest(view, &look, cx));
    let parts = [
        about::drawn(view, &look, cx),
        stands::drawn(view, &look, cx),
        now::why_it_stopped(view, &look, cx),
        said,
    ];
    let parts = parts.into_iter().flatten();
    parts.map(IntoElement::into_any_element).collect()
}

/// Where a person writes to the agent at work here: where it was last asked, else the thing itself.
fn writes_to(view: &Agents) -> Option<(String, String)> {
    let record = view.record();
    let (_, bearing) = record.lead()?;
    let rooms = view.keeps_rooms.program();
    let asked = record.last_asked_at();
    let asked = asked.and_then(|spot| Opening::said_at(rooms, spot)?.link(&view.chain));
    let link = asked.or_else(|| record.about().cloned())?;
    let name = view.called().name(bearing.row.agent);
    Some((say!(write_to_name, name), link))
}

fn write(cx: &Context<Agents>, look: Look) -> Memo {
    cx.part(WRITE, move |view, _, _| {
        let Look { ladder, theme, .. } = look;
        let foot = div().id(WRITE).flex_none();
        let Some((label, link)) = writes_to(view) else {
            return foot;
        };
        let address = link.clone();
        let opens = move |_: &ClickEvent, _: &mut Window, cx: &mut App| cx.host().open_link(&link);
        let field = div()
            .id("conversation-write-to")
            .resource(address)
            .min_h(ladder.hit)
            .px(space::LG)
            .flex()
            .items_center()
            .gap(space::MD)
            .border_1()
            .border_color(theme.border_strong)
            .text_type(ladder.body)
            .text_color(theme.muted);
        let field = design::pressed(field, &ladder)
            .role(Role::Button)
            .aria_label(label.clone())
            .focusable()
            .on_click(opens)
            .child(design::one_line(div().flex_1().min_w_0(), &ladder).child(label))
            .child(design::icon("arrow-up-right", ladder.icon_row).text_color(theme.foreground));
        foot.px(space::LG)
            .py(space::SM)
            .border_t_1()
            .border_color(theme.border)
            .child(field)
    })
}

impl Agents {
    pub(crate) fn page_title(&self) -> String {
        if self.subject.is_some() {
            return self.subject_title();
        }
        let record = self.record();
        let named = record.about().and_then(|link| record.labels.label(link));
        let label = record
            .lead()
            .map(|(_, bearing)| conversation_label(&bearing.row, self.called()));
        named.map(str::to_owned).or(label).unwrap_or_default()
    }
}
