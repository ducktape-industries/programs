//! Expo `src/network/explorer/parts.tsx` and the `src/kit` pieces the
//! explorer's screens share: the rows (a block, a run of empty blocks, a
//! transaction), `Notice`, `Quiet`, `EmptyState`, `SectionHead`, `Facts`,
//! `KeyValue`, `Row`, `Button small`, `Avatar`, `Linked` and `CopyLink`,
//! at the Expo kit's sizes. Each draws what it is handed; a press goes
//! through the model's actions (`go`, `copy`, `read_all`).
//!
//! The Expo line numbers below are mobile dev 266633c.
use std::ops::Range;

use activity_contract::{Frame, Sent};
use view::accounts::Holder;
use view::design::{Face, mono, space};
use view::faces::Wearer;
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::account::place_of;
use crate::actions::{COPY_LINK, DONE};
use crate::chain::{Line, lines};
use crate::decode::{ago, clip, date, grouped, short};
use crate::ui::figures::{Fact, figures};
use crate::ui::{aged, heard, spoken_ago};
use crate::words;
use crate::{BlockRow, Cx, Explorer, Note, Route, TxList, TxRow};

use super::{Look, back};

const CAPTION_LINE: Pixels = px(16.);
const SMALL_LINE: Pixels = px(19.);
const NOTICE_ACTION_H: Pixels = px(30.);
const NOTICE_REACH: Pixels = px(8.);
const MORE_REACH: Pixels = px(12.);
const LINK_REACH: Pixels = px(18.);
const MARK: Pixels = px(8.);
const TARGET_TEXT: Pixels = px(12.);
const TX_DOWN: Pixels = px(120.);
const SENT_DOWN: Pixels = px(96.);

pub(super) type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub(super) fn scroller(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .pb(space::BLOCK)
}

pub(super) fn over(
    id: &'static str,
    title: impl Into<SharedString>,
    view: &Explorer,
    cx: Cx,
    k: &Look,
) -> design::Page {
    let nav = match view.visits.landed_on(k.depth) {
        true => {
            let show = cx.listener(|view: &mut Explorer, _: &ClickEvent, _, cx| view.show_list(cx));
            design::Nav::landed(k.depth, back(cx), say!(explorer), show)
        }
        false => design::Nav::back(k.depth, back(cx)),
    };
    let page = design::page(id, title, nav, &k.ladder, &k.theme);
    page.children(note(view, cx, k))
}

pub(super) fn gone(
    id: &'static str,
    title: &'static str,
    icon: &str,
    heading: &'static str,
    note: &Note,
    cx: Cx,
    k: &Look,
) -> AnyElement {
    let dismiss = cx.listener(|view: &mut Explorer, _: &ClickEvent, _, cx| view.dismiss_note(cx));
    let nav = design::Nav::back(k.depth + 1, dismiss);
    design::page(id, title, nav, &k.ladder, &k.theme)
        .child(empty(
            "explorer-gone-why",
            icon,
            heading,
            words::note(note),
            k,
        ))
        .into_any_element()
}

pub(super) fn copy_link(view: &Explorer, route: &Route, cx: Cx, k: &Look) -> Option<AnyElement> {
    let link = view.link(route)?;
    let copy = cx.listener(move |view: &mut Explorer, _: &ClickEvent, _, cx| {
        view.copy(link.clone(), COPY_LINK, cx)
    });
    let answer = view.here.answers.of(COPY_LINK, cx);
    let (side, theme) = (k.ladder.icon, &k.theme);
    Some(
        design::icon_button(
            COPY_LINK,
            design::done_icon("link", say!(link_copied), answer, side, theme),
            say!(copy_link),
            &k.ladder,
            &k.theme,
            copy,
        )
        .into_any_element(),
    )
}

pub(super) fn reach(
    id: impl Into<ElementId>,
    height: Pixels,
    side: Pixels,
    k: &Look,
) -> Stateful<Div> {
    let to_hit = (f32::from(k.ladder.hit.to_pixels(k.rem)) - f32::from(height)) / 2.;
    let y = px(to_hit.max(f32::from(side)));
    div()
        .id(id)
        .absolute()
        .top(-y)
        .bottom(-y)
        .left(-side)
        .right(-side)
}

#[derive(Clone, Copy)]
pub(super) enum Tone {
    Quiet,
    Success,
    Danger,
}

impl Tone {
    pub(super) fn of_run(applied: bool) -> Tone {
        if applied { Tone::Success } else { Tone::Danger }
    }

    pub(super) fn ink(self, theme: &Theme) -> Hsla {
        match self {
            Tone::Quiet => theme.muted,
            Tone::Success => theme.success,
            Tone::Danger => theme.danger,
        }
    }

    pub(super) fn ground(self, theme: &Theme) -> Hsla {
        match self {
            Tone::Quiet => theme.surface,
            Tone::Success => theme.success_soft,
            Tone::Danger => theme.danger_soft,
        }
    }
}

pub(super) fn note(view: &Explorer, cx: Cx, k: &Look) -> Option<Div> {
    let note = view.here.note.as_ref()?;
    let said = words::note(note);
    let words = div().id("explorer-note-words");
    let tone = match note {
        Note::Sent(_) => {
            let answered = view.here.answers.of(DONE, cx)?;
            let words = words.child(said.clone());
            let line = notice("explorer-note", words, Tone::Success, None, k);
            return design::done_line(said, answered, line, &k.theme);
        }
        Note::Refused(_) => Tone::Danger,
        Note::NotFound(_) | Note::NoSuchHash { .. } | Note::Unlinked(_) => Tone::Quiet,
    };
    let words = heard(words, note).child(said.clone());
    let dismiss = cx.listener(|view: &mut Explorer, _: &(), _, cx| view.dismiss_note(cx));
    let line = |press: design::PutAway| {
        let dismiss = Act {
            id: "explorer-note-dismiss",
            label: say!(dismiss),
            press,
        };
        notice("explorer-note", words, tone, Some(dismiss), k)
    };
    let id = "explorer-note-over";
    Some(design::goes_over_content(id, said, &k.theme, dismiss, line))
}

pub(super) struct Act {
    pub(super) id: &'static str,
    pub(super) label: &'static str,
    pub(super) press: Press,
}

pub(super) fn notice(
    id: &'static str,
    words: Stateful<Div>,
    tone: Tone,
    action: Option<Act>,
    k: &Look,
) -> Stateful<Div> {
    let (theme, ladder) = (&k.theme, &k.ladder);
    let (ground, ink) = (tone.ground(theme), tone.ink(theme));
    let action = action.map(|Act { id, label, press }| {
        div()
            .relative()
            .flex_none()
            .h(NOTICE_ACTION_H)
            .flex()
            .items_center()
            .pl(space::SM)
            .text_type(ladder.secondary)
            .font_weight(FontWeight::MEDIUM)
            .text_color(ink)
            .child(label)
            .child(
                reach(id, NOTICE_ACTION_H, NOTICE_REACH, k)
                    .role(Role::Button)
                    .aria_label(label)
                    .focusable()
                    .on_click(press),
            )
    });
    div()
        .id(id)
        .flex_none()
        .flex()
        .items_center()
        .gap(space::MD)
        .py(space::MD)
        .px(space::BLOCK)
        .bg(ground)
        .when(matches!(tone, Tone::Quiet), |strip| {
            strip.border_b_1().border_color(theme.border)
        })
        .child(
            words
                .flex_1()
                .min_w_0()
                .text_type(ladder.secondary)
                .text_color(ink),
        )
        .children(action)
}

pub(super) fn refused(sentence: &str, cx: Cx, k: &Look) -> AnyElement {
    let retry = cx.listener(|view: &mut Explorer, _: &ClickEvent, _, cx| view.read_all(cx));
    design::refused("explorer", sentence.to_owned(), &k.ladder, &k.theme, retry).into_any_element()
}

pub(super) fn quiet(id: &'static str, text: impl Into<SharedString>, k: &Look) -> AnyElement {
    design::quiet(text, &k.theme)
        .id(id)
        .text_type(k.ladder.secondary)
        .p(space::BLOCK)
        .into_any_element()
}

pub(super) fn empty(
    id: &'static str,
    icon: &str,
    title: impl Into<SharedString>,
    body: impl Into<SharedString>,
    k: &Look,
) -> AnyElement {
    design::empty_state(id, icon, title, body, &k.ladder, &k.theme).into_any_element()
}

pub(super) fn section(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    aside: Option<AnyElement>,
    k: &Look,
) -> Stateful<Div> {
    design::section_head(id, label, &k.ladder, &k.theme)
        .flex_none()
        .children(aside)
}

pub(super) fn aside(text: impl Into<SharedString>, k: &Look) -> AnyElement {
    design::one_line(div(), &k.ladder)
        .child(text.into())
        .into_any_element()
}

pub(super) fn ends_with(row: Stateful<Div>, words: Div, tail: Div, k: &Look) -> Stateful<Div> {
    match k.ladder.narrow {
        true => row.child(words.child(tail)),
        false => row.child(words).child(tail),
    }
}

pub(super) fn more_link(
    id: &'static str,
    label: &'static str,
    route: Route,
    cx: Cx,
    k: &Look,
) -> AnyElement {
    let go = cx.listener(move |view: &mut Explorer, _: &ClickEvent, window, cx| {
        view.go_in(route.clone(), window, cx)
    });
    div()
        .relative()
        .flex_none()
        .h(CAPTION_LINE)
        .flex()
        .items_center()
        .child(label)
        .child(
            reach(id, CAPTION_LINE, MORE_REACH, k)
                .role(Role::Link)
                .aria_label(label)
                .focusable()
                .on_click(go),
        )
        .into_any_element()
}

pub(super) fn facts(
    id: &'static str,
    facts: impl IntoIterator<Item = Fact>,
    k: &Look,
) -> Stateful<Div> {
    figures(id, facts, &k.ladder, &k.theme).flex_none()
}

pub(super) fn key_value(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    value: impl IntoElement,
    k: &Look,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    div()
        .id(id.into())
        .flex_none()
        .py(space::XS)
        .px(space::BLOCK)
        .border_b_1()
        .border_color(k.theme.border)
        .child(design::fact(label, value, &k.ladder, &k.theme))
}

pub(super) fn data(text: impl Into<SharedString>) -> Div {
    div()
        .font_family(design::fonts::FAMILY_MONO)
        .child(text.into())
}

pub(super) fn time_and_age(time: u64, k: &Look) -> Div {
    div()
        .flex()
        .flex_wrap()
        .font_family(design::fonts::FAMILY_MONO)
        .child(format!("{} ", date(time)))
        .child(
            div()
                .text_color(k.theme.muted)
                .child(design::aged("ago", time, words::age)),
        )
}

pub(super) fn linked(
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    route: Route,
    cx: Cx,
    k: &Look,
) -> Div {
    let text: SharedString = text.into();
    linked_as(id, text.clone(), text, route, cx, k)
}

pub(super) fn linked_as(
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    named: impl Into<SharedString>,
    route: Route,
    cx: Cx,
    k: &Look,
) -> Div {
    let text: SharedString = text.into();
    let go = cx.listener(move |view: &mut Explorer, _: &ClickEvent, window, cx| {
        view.go_in(route.clone(), window, cx)
    });
    div()
        .relative()
        .flex()
        .items_center()
        .text_type(k.ladder.small)
        .text_color(k.theme.foreground)
        .underline()
        .when(!k.ladder.narrow, |link| {
            link.flex_none().h(SMALL_LINE).whitespace_nowrap()
        })
        .child(text)
        .child(
            reach(id.into(), SMALL_LINE, LINK_REACH, k)
                .role(Role::Link)
                .aria_label(named)
                .focusable()
                .on_click(go),
        )
}

pub(super) fn list_row(id: impl Into<ElementId>, k: &Look) -> Stateful<Div> {
    design::row(id, &k.ladder, &k.theme).min_h(k.ladder.row_tall)
}

pub(super) fn opens(
    row: Stateful<Div>,
    label: impl Into<SharedString>,
    route: Route,
    cx: Cx,
    k: &Look,
) -> Stateful<Div> {
    let go = cx.listener(move |view: &mut Explorer, _: &ClickEvent, window, cx| {
        view.go_in(route.clone(), window, cx)
    });
    design::pressed(row, &k.ladder)
        .role(Role::Button)
        .aria_label(label.into())
        .focusable()
        .on_click(go)
}

pub(super) fn title_and_caption(title: impl IntoElement, caption: impl IntoElement) -> Div {
    design::row_words(title).child(caption)
}

pub(super) fn caption(text: impl Into<SharedString>, k: &Look) -> Div {
    design::row_caption(text, &k.ladder, &k.theme)
}

pub(super) fn chevron(k: &Look) -> impl IntoElement {
    design::chevron(&k.ladder, &k.theme)
}

pub(super) fn tail(text: impl Into<SharedString>, k: &Look) -> Div {
    in_the_tail(mono(text), k)
}

pub(super) fn in_the_tail(said: Div, k: &Look) -> Div {
    said.text_type(k.ladder.caption).text_color(k.theme.muted)
}

pub(super) fn column(id: &'static str, rows: Vec<Stateful<Div>>) -> Stateful<Div> {
    div().id(id).flex_none().flex().flex_col().children(rows)
}

pub(super) fn small(
    id: impl Into<SharedString>,
    (label, named): (String, String),
    kind: design::Kind,
    press: Option<Press>,
    k: &Look,
) -> AnyElement {
    let enabled = press.is_some();
    let press = press.unwrap_or_else(|| Box::new(|_: &ClickEvent, _: &mut Window, _: &mut App| {}));
    design::button(
        ElementId::Name(id.into()),
        label,
        &k.ladder,
        &k.theme,
        press,
    )
    .named(named)
    .kind(kind)
    .small()
    .enabled(enabled)
    .into_any_element()
}

pub(super) fn module_face(name: &str, size: Face, k: &Look) -> Div {
    design::face(Wearer::program(name.to_owned()), size, &k.theme)
}

pub(super) fn block_lines(view: &Explorer, most: usize, cx: Cx, k: &Look) -> Vec<Stateful<Div>> {
    lines(&view.chain.blocks, most)
        .into_iter()
        .map(|line| match line {
            Line::Block(block) => block_line(block, cx, k),
            Line::Empty { newest, oldest } => empty_run(newest, oldest, k),
        })
        .collect()
}

fn block_line(block: &BlockRow, cx: Cx, k: &Look) -> Stateful<Div> {
    let height = block.height;
    let carries = block.txs > 0;
    let row = list_row(SharedString::from(format!("explorer-block-{height}")), k);
    let says = format!(
        "{}, {}",
        words::tx_count(block.txs as u64),
        spoken_ago(block.time, cx)
    );
    let row = opens(
        row,
        say!(block_height_plain, height),
        Route::Block(height),
        cx,
        k,
    )
    .aria_description(says);
    let words = title_and_caption(
        mono(grouped(height))
            .text_type(k.ladder.body)
            .when(carries, |height| height.font_weight(FontWeight::MEDIUM))
            .text_color(if carries {
                k.theme.foreground
            } else {
                k.theme.muted
            }),
        tail(short(&block.id), k),
    );
    let count = format!("{} · ", words::tx_count(block.txs as u64));
    let count_and_age = tail(count, k)
        .flex()
        .child(design::aged("ago", block.time, ago));
    ends_with(row, words, count_and_age, k).child(chevron(k))
}

fn empty_run(newest: u64, oldest: u64, k: &Look) -> Stateful<Div> {
    div()
        .id(SharedString::from(format!("explorer-empty-{newest}")))
        .flex_none()
        .min_h(k.ladder.row)
        .flex()
        .items_center()
        .px(space::BLOCK)
        .border_b_1()
        .border_color(k.theme.border)
        .child(
            mono(words::empty_run(oldest, newest))
                .text_type(k.ladder.secondary)
                .text_color(k.theme.muted),
        )
}

fn mark(applied: Option<bool>, k: &Look) -> Div {
    design::lead(
        div().children(
            applied.map(|applied| div().size(MARK).bg(Tone::of_run(applied).ink(&k.theme))),
        ),
    )
}

fn signer_words(view: &Explorer, key: &[u8]) -> String {
    let name = view.signer_name(key);
    match view.holder(key) {
        Holder::Account(number) if !name.is_empty() => format!("{name} #{number}"),
        _ => name,
    }
}

#[derive(Clone, Copy)]
pub(super) enum Who {
    Signer,
    /// a list of what this account sent, whose rows say where they stand in its place
    Sent(u64),
}

pub(super) fn tx_window(
    view: &Explorer,
    id: &'static str,
    of: TxList,
    count: usize,
    who: Who,
    cx: Cx,
    k: &Look,
) -> AnyElement {
    let look = *k;
    let rows = uniform_list(
        SharedString::from(format!("{id}-rows")),
        count,
        cx.processor(move |view: &mut Explorer, range: Range<usize>, _, cx| {
            view.drew(&of, range.clone());
            range
                .map(|index| match view.shown_at(&of, index) {
                    Some(tx) => tx_line(view, &tx, who, cx, &look),
                    None => reading_line(index, &look),
                })
                .collect::<Vec<_>>()
        }),
    )
    .track_scroll(&view.phone_rows)
    .flex_1()
    .min_h_0();
    div()
        .id(id)
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(rows)
        .into_any_element()
}

fn tx_row(id: String, k: &Look) -> Stateful<Div> {
    list_row(SharedString::from(id), k).when(k.ladder.narrow, |row| row.flex_nowrap().h(TX_DOWN))
}

fn reading_line(index: usize, k: &Look) -> Stateful<Div> {
    let fill = k.theme.surface_raised;
    let title = design::placeholder::title_at(index);
    let caption = design::placeholder::caption_at(index);
    let words = design::row_words(design::placeholder::line(k.ladder.body, title, fill))
        .child(design::placeholder::line(k.ladder.caption, caption, fill));
    let shapes = design::placeholder::region("reading", say!(reading_transaction), words);
    tx_row(format!("explorer-tx-reading-{index}"), k).child(shapes.flex_1())
}

fn line_name(program: &str) -> &str {
    design::program_name(abi::shown_name(program))
}

struct Ran<'a> {
    place: TxPlace,
    by: Option<u64>,
    target: &'a str,
    applied: Option<bool>,
    signer: &'a [u8],
    time: u64,
}

pub(super) fn tx_line(view: &Explorer, tx: &TxRow, who: Who, cx: Cx, k: &Look) -> Stateful<Div> {
    let line = || match k.ladder.narrow {
        true => div().flex().flex_col().min_w_0(),
        false => div().flex().items_baseline().min_w_0(),
    };
    let did = tx.did().map_or_else(String::new, |did| clip(&did));
    let title = line()
        .text_type(k.ladder.body)
        .child(
            mono(format!("{} ", line_name(&tx.target)))
                .flex_none()
                .text_size(TARGET_TEXT)
                .text_color(k.theme.muted),
        )
        .child(div().min_w_0().truncate().child(did.clone()));
    let beside = match who {
        Who::Signer => signer_words(view, &tx.signer),
        Who::Sent(_) => say!(block_height_in_text, height = tx.height),
    };
    let beside = match k.ladder.narrow | beside.is_empty() {
        true => beside,
        false => format!(" · {beside}"),
    };
    let place = line()
        .text_type(k.ladder.caption)
        .text_color(k.theme.muted)
        .child(mono(short(&tx.hash)).flex_none())
        .child(div().min_w_0().truncate().child(beside));
    let ran = Ran {
        place: tx.place(),
        by: match who {
            Who::Signer => None,
            Who::Sent(account) => Some(account),
        },
        target: &tx.target,
        applied: tx.applied,
        signer: &tx.signer,
        time: tx.time,
    };
    ran_line(view, &ran, &did, title_and_caption(title, place), cx, k)
}

pub(super) fn sent_line(
    account: u64,
    program: &str,
    sent: &Sent,
    cx: Cx,
    k: &Look,
) -> Stateful<Div> {
    let (height, position) = (sent.height, sent.position);
    let route = Route::Tx {
        height,
        position,
        by: Some(account),
    };
    let label = activity_contract::view::label(program, sent.applied, &grouped(height), position);
    let row = sent_row(format!("explorer-tx-{height}-{position}"), k);
    let row = opens(row, label, route, cx, k)
        .aria_description(spoken_ago(sent.time, cx))
        .child(mark(Some(sent.applied), k));
    let block = words::block(height);
    let place = match sent.applied {
        true => block,
        false => format!("{} · {block}", activity_contract::view::verdict(false)),
    };
    let place = in_the_tail(div().child(place), k);
    let words = title_and_caption(
        mono(date(sent.time)).text_type(k.ladder.secondary),
        design::one_line(place, &k.ladder),
    );
    let age = in_the_tail(aged(sent.time, ago), k);
    ends_with(row, words, age, k).child(chevron(k))
}

pub(super) fn sent_row(id: String, k: &Look) -> Stateful<Div> {
    list_row(SharedString::from(id), k).when(k.ladder.narrow, |row| row.flex_nowrap().h(SENT_DOWN))
}

pub(super) fn frame_line(
    view: &Explorer,
    account: u64,
    frame: &Frame,
    cx: Cx,
    k: &Look,
) -> Stateful<Div> {
    let did = view::described::untold(&frame.target);
    let title = div()
        .text_type(k.ladder.body)
        .min_w_0()
        .truncate()
        .child(did.clone());
    let place = caption(words::block(frame.height), k);
    let ran = Ran {
        place: place_of(frame),
        by: Some(account),
        target: &frame.target,
        applied: Some(frame.applied),
        signer: &frame.signer,
        time: frame.time,
    };
    ran_line(view, &ran, &did, title_and_caption(title, place), cx, k)
}

fn ran_line(
    view: &Explorer,
    ran: &Ran<'_>,
    did: &str,
    words: Div,
    cx: Cx,
    k: &Look,
) -> Stateful<Div> {
    let TxPlace { height, position } = ran.place;
    let label = match ran.applied {
        Some(applied) => {
            activity_contract::view::label(ran.target, applied, &grouped(height), position)
        }
        None => say!(
            target_block_height_position,
            target = abi::shown_name(ran.target),
            height,
            position
        ),
    };
    let signed = words::signed_by(&signer_words(view, ran.signer), spoken_ago(ran.time, cx));
    let says = match did.is_empty() {
        true => signed,
        false => format!("{did}, {signed}"),
    };
    let row = tx_row(format!("explorer-tx-{height}-{position}"), k);
    let route = Route::Tx {
        height,
        position,
        by: ran.by,
    };
    let row = opens(row, label, route, cx, k)
        .aria_description(says)
        .child(mark(ran.applied, k));
    let age = in_the_tail(aged(ran.time, ago), k);
    ends_with(row, words, age, k).child(chevron(k))
}
