//! What more than one forge phone screen draws, in one home: the Expo
//! app's `src/forge/parts.tsx` (the change row, the commit row, the ref
//! sheet, the outbox's rows of a scope), the pieces of
//! `src/forge/repo.tsx` its screens share (`FileBar`, `sizeOf`, `Stage`),
//! and the kit pieces of `src/kit/*.tsx` the SDK does not ship yet (the
//! small button's glyph, chips, the notice, key/value). Each kit piece is
//! marked `SDK gap`: every view needs it, so it lands once in the SDK and
//! this copy goes. Each part reads the model and draws; none writes but
//! through the press it is handed.
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;

use view::Rems;
use view::design::{Ladder, TextType};
use view::prelude::*;
use view::{Div, FontWeight, HighlightStyle, Paged, Stateful, StyledText};

use crate::id;
use crate::list;
use crate::select::{revision_name, summary_of};
use crate::state::{Dropdown, Menu, Progress, Scope};
use crate::ui::branch::{self, Place};
use crate::ui::components::{Count, rest_of};
use crate::ui::to_come::Reading;
use crate::words::{self, ref_label};
use crate::{Forge, Stage};
use forge_contract::{ChangeState, ChangeSummary, CommitInfo, Query, Reply, Revision};

/// A press, as a row or a control takes it.
pub(crate) type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
/// A press that carries what was pressed: a row's index, a ref's name.
pub(crate) type Route<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;

/// The kit's small button (`theme.ts` `size.small`).
pub(crate) const SMALL: Rems = design::rem(36.);
/// A small button's icon (`Button.tsx`: 16 small, 18 otherwise).
const SMALL_ICON: Rems = design::rem(16.);
/// A filter chip's height (`theme.ts` `size.chip`).
pub(crate) const CHIP: Rems = design::rem(32.);
/// The label column of a key/value row (`Facts.tsx` `KeyValue`).
/// A change row's state dot (`parts.tsx` `StateDot`).
const DOT: Pixels = px(8.);

// ------------------------------------------------------------------ text

/// Caption text, muted, on the lines a caption has (the kit's `Text role="caption"`):
/// plain words, or runs of their own (a `+a −d` delta).
// SDK gap: a caption of runs (`design::row_caption` takes plain words); the
// SDK builds it later
pub(crate) fn caption(text: impl IntoElement, ladder: &Ladder, theme: &Theme) -> Div {
    design::caption_lines(div(), ladder)
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(text)
}

/// `whole` with each range in its colour.
fn tinted(whole: String, runs: Vec<(Range<usize>, Hsla)>) -> StyledText {
    let highlights = runs
        .into_iter()
        .map(|(range, color)| {
            let style = HighlightStyle {
                color: Some(color),
                ..Default::default()
            };
            (range, style)
        })
        .collect::<Vec<_>>();
    StyledText::new(whole).with_highlights(highlights)
}

/// `{before}+a −d` with `+a` in success and `−d` in danger
/// (`DiffList.tsx` `Delta`): a file that only adds or only removes shows
/// its one side.
pub(crate) fn delta(before: &str, additions: u64, deletions: u64, theme: &Theme) -> StyledText {
    let mut whole = before.to_owned();
    let mut runs = Vec::new();
    if additions > 0 || deletions == 0 {
        let start = whole.len();
        whole.push_str(&format!("+{additions}"));
        runs.push((start..whole.len(), theme.success));
    }
    if additions > 0 && deletions > 0 {
        whole.push(' ');
    }
    if deletions > 0 {
        let start = whole.len();
        whole.push_str(&format!("−{deletions}"));
        runs.push((start..whole.len(), theme.danger));
    }
    tinted(whole, runs)
}

/// `212 B`, `6.8 KB`, `12 KB`, `1.4 MB` (`repo.tsx` `sizeOf`).
pub(crate) fn size_of(bytes: u64) -> String {
    const KB: f64 = 1024.;
    let value = bytes as f64;
    if value < KB {
        return say!(bytes_b, bytes);
    }
    let (amount, unit) = match value < KB * KB {
        true => (value / KB, "KB"),
        false => (value / (KB * KB), "MB"),
    };
    match amount < 10. {
        true => format!("{amount:.1} {unit}"),
        false => format!("{} {unit}", amount.round()),
    }
}

/// `<source> → <target>` of a change, short names (`parts.tsx`
/// `endpoints`).
pub(crate) fn endpoints(from: &Revision, into: &[u8]) -> String {
    words::endpoints(&revision_name(from), into)
}

pub(crate) fn under_the_title(
    (key, named): (&str, &'static str),
    parts: impl IntoIterator<Item = AnyElement>,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let parts = parts.into_iter();
    if !ladder.narrow {
        return parts.collect();
    }
    let whole = div()
        .id(id(key.to_owned()))
        .role(Role::Group)
        .aria_label(named)
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .children(parts);
    vec![whole.into_any_element()]
}

pub(crate) fn rest<E: Styled>(part: E, ladder: &Ladder) -> E {
    match ladder.narrow {
        true => part.flex_none(),
        false => part.flex_1().min_h(px(0.)),
    }
}

/// What fills the rest of the page, its own parts under each other.
pub(crate) fn under<E: Styled>(part: E, ladder: &Ladder) -> E {
    rest(part, ladder).flex().flex_col()
}

const LONG: f32 = 0.75;

pub(crate) fn long<E: Styled>(list: E, ladder: &Ladder, cx: &App) -> E {
    match ladder.narrow {
        true => list.flex_none().h(cx.measure(|size| size.height * LONG)),
        false => list.flex_1().min_h(px(0.)),
    }
}

/// What a [`window`]'s rows hold: titles are as tall as the first one, a caption may take a second line.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Holds {
    Titles,
    Captions,
}

pub(crate) fn window(
    (list_id, key): (&'static str, &str),
    (count, holds): (usize, Holds),
    scroll: &UniformListScrollHandle,
    paint: impl Fn(Range<usize>, &mut Window, &mut App) -> Vec<AnyElement> + 'static,
    forge: &Forge,
    ladder: &Ladder,
) -> AnyElement {
    let are_alike = holds == Holds::Titles;
    if are_alike & !ladder.narrow {
        return list::window(key, count, None, Some(scroll), paint);
    }
    let (at, _) = list::cursor(forge, list_id);
    let rows = forge.on_page.tall.rows(list_id, count, at);
    let row = move |index: usize, window: &mut Window, app: &mut App| {
        let drawn = paint(index..index + 1, window, app).pop();
        drawn.unwrap_or_else(|| div().into_any_element())
    };
    view::list(id(key.to_owned()), rows, row)
        .flex_1()
        .min_h(px(0.))
        .into_any_element()
}

// ------------------------------------------------------------------ rows

/// A Lucide icon leading a row, muted.
pub(crate) fn lead_icon(name: &str, ladder: &Ladder, theme: &Theme) -> AnyElement {
    design::icon(name, ladder.icon_row)
        .text_color(theme.muted)
        .into_any_element()
}

/// A list row (`Row.tsx`, the SDK's `design::row` and its words): at
/// least a row tall (56 with a caption), the lead in its 24 column, the
/// title over its caption, what trails it, a chevron when it pushes a
/// screen. The caller makes it a press ([`Row::press`]).
pub(crate) struct Row {
    id: ElementId,
    title: Title,
    place: Option<Place>,
    lead: Option<AnyElement>,
    caption: Option<AnyElement>,
    tail: Vec<AnyElement>,
    chevron: bool,
    chosen: bool,
    said: String,
    told: Option<String>,
}

/// What a [`Row`]'s title is.
enum Title {
    /// `design::row_title`
    Words(SharedString),
    /// `design::row_title` in the data face at the secondary size
    Data(SharedString),
    /// drawn by the caller: runs of their own
    Drawn(AnyElement),
}

impl Row {
    /// A row whose title is `title` as it is drawn.
    pub(crate) fn new(id: impl Into<ElementId>, title: impl IntoElement) -> Row {
        Row::of(id.into(), Title::Drawn(title.into_any_element()))
    }

    /// A row titled in body text on one line.
    pub(crate) fn titled(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Row {
        Row::of(id.into(), Title::Words(title.into()))
    }

    /// A row titled in the data face, at the secondary size (`mono`).
    pub(crate) fn data(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Row {
        Row::of(id.into(), Title::Data(title.into()))
    }

    fn of(id: ElementId, title: Title) -> Row {
        let said = match &title {
            Title::Words(words) | Title::Data(words) => words.to_string(),
            Title::Drawn(_) => String::new(),
        };
        Row {
            id,
            title,
            place: None,
            lead: None,
            caption: None,
            tail: Vec::new(),
            chevron: false,
            chosen: false,
            said,
            told: None,
        }
    }

    pub(crate) fn says(mut self, said: String) -> Row {
        self.said = said;
        self
    }

    pub(crate) fn tells(mut self, told: String) -> Row {
        self.told = Some(told);
        self
    }

    fn on_the_logs_line(mut self, place: Place) -> Row {
        self.place = Some(place);
        self
    }

    pub(crate) fn lead(mut self, lead: impl IntoElement) -> Row {
        self.lead = Some(lead.into_any_element());
        self
    }

    pub(crate) fn caption(mut self, caption: impl IntoElement) -> Row {
        self.caption = Some(caption.into_any_element());
        self
    }

    pub(crate) fn tail(mut self, tail: impl IntoElement) -> Row {
        self.tail.push(tail.into_any_element());
        self
    }

    /// The row pushes a screen.
    pub(crate) fn chevron(mut self) -> Row {
        self.chevron = true;
        self
    }

    /// The row is the picked one: on `accent_soft`.
    pub(crate) fn chosen(mut self, chosen: bool) -> Row {
        self.chosen = chosen;
        self
    }

    /// [`Row::draw`] as a press: it dims while a finger holds it
    /// (`design::pressed`). The caller adds its role and its click.
    pub(crate) fn press(self, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
        design::pressed(self.draw(ladder, theme), ladder)
    }

    pub(crate) fn draw(self, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
        let captioned = self.caption.is_some();
        let title = match self.title {
            Title::Words(words) => design::row_title(words, ladder, theme).into_any_element(),
            Title::Data(words) => design::row_title(words, ladder, theme)
                .font_family(design::fonts::FAMILY_MONO)
                .text_type(ladder.secondary)
                .into_any_element(),
            Title::Drawn(title) => title,
        };
        let words_arrive = self.place.and_then(Place::words_arrive);
        let lines = design::row_words(title)
            .children(self.caption)
            .id("words")
            .when_some(words_arrive.clone(), Stateful::motion);
        let on_the_line = self.place.filter(|_| !ladder.narrow).map(|place| {
            let over_the_rule = view::Rems(design::space::XS.0 + design::of_px(px(1.)).0);
            branch::stretch_with_its_dot(place, over_the_rule, theme)
        });
        design::row(self.id, ladder, theme)
            .when(captioned, |row| row.min_h(ladder.row_tall))
            .when(self.chosen, |row| row.bg(theme.accent_soft))
            .children(on_the_line)
            .children(self.lead.map(design::lead))
            .child(lines)
            .when(!self.tail.is_empty(), |row| {
                row.child(
                    design::wraps(div().flex().gap(design::space::SM), ladder)
                        .when(!ladder.narrow, Styled::flex_none)
                        .items_center()
                        .children(self.tail),
                )
            })
            .when(self.chevron, |row| {
                let opens = div().id("opens").flex_none();
                let opens = opens.when_some(words_arrive, Stateful::motion);
                row.child(opens.child(design::chevron(ladder, theme)))
            })
    }
}

/// A list's rows as one Tab stop (`components::list`), each row an option
/// the arrows walk; `open` presses row `index`.
pub(crate) fn rows_list(
    (list_id, label): (&'static str, &str),
    (rows, goes_on): (Vec<Row>, bool),
    open: impl Fn(&mut Forge, usize, &mut Window, &mut Context<Forge>) + 'static,
    forge: &Forge,
    cx: &mut Context<Forge>,
    (ladder, theme): (&Ladder, &Theme),
) -> Stateful<Div> {
    let (list, items) = list::list(list_id, label, rows.len(), None, forge, cx, open);
    let items = items.goes_on(goes_on);
    let mut list = list.flex_none();
    for (index, row) in rows.into_iter().enumerate() {
        list = list.child(option((&items, index), row, ladder, theme));
    }
    list
}

/// Row `index` as an option of a list, called what the row says, described by
/// what it tells and selected where it is the chosen one.
pub(crate) fn option(
    (items, index): (&design::Items, usize),
    row: Row,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let (said, told, chosen) = (row.said.clone(), row.told.clone(), row.chosen);
    let row = row.press(ladder, theme);
    let row = row.aria_label(said).aria_selected(chosen);
    let row = row.when_some(told, |row, told| row.aria_description(told));
    items.item(index, row, Role::ListBoxOption)
}

/// A virtual list of `count` rows as one Tab stop ([`list::list`]),
/// named `label`: the arrows walk them, the list scrolled to the active
/// one; `paint` draws row `index` as it comes into view, `open` presses it.
pub(crate) fn virtual_list(
    (list_id, label): (&'static str, &str),
    (count, goes_on, scroll): (usize, bool, &UniformListScrollHandle),
    open: impl Fn(&mut Forge, usize, &mut Window, &mut Context<Forge>) + 'static,
    paint: impl Fn(usize, &design::Items) -> AnyElement + 'static,
    forge: &Forge,
    ladder: &Ladder,
    cx: &mut Context<Forge>,
) -> Stateful<Div> {
    let (list, items) = list::list(list_id, label, count, Some(scroll), forge, cx, open);
    let items = items.goes_on(goes_on);
    let rows = window(
        (list_id, &format!("{list_id}-rows")),
        (count, Holds::Titles),
        scroll,
        move |range, _, _| range.map(|index| paint(index, &items)).collect(),
        forge,
        ladder,
    );
    long(list, ladder, cx).child(rows)
}

pub(crate) fn key_value(
    label: &str,
    value: impl IntoElement,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    design::section(theme)
        .w_full()
        .child(design::fact(label.to_owned(), value, ladder, theme))
}

/// A value in the data face: a hash, a ref, a number. The caller sizes it
/// (`design::mono` is the pointer's size).
pub(crate) fn data(text: impl Into<SharedString>) -> Div {
    div()
        .font_family(design::fonts::FAMILY_MONO)
        .child(text.into())
}

// ------------------------------------------------------------------ states

/// One muted status line, 16 all round (`States.tsx` `Quiet`).
// SDK gap: the kit's `Quiet` at the ladder's sizes (`design::quiet` is the
// pointer's); the SDK builds it later
pub(crate) fn quiet(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .p(design::space::BLOCK)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(text.into())
}

/// A notice's tone (`Notice.tsx` `NoticeKind`): its ground and its words'
/// colour.
#[derive(Clone, Copy)]
// SDK gap: the kit's `Notice` (the SDK draws only its refusal,
// `design::refused`); the SDK builds it later
pub(crate) enum Tone {
    /// a refusal
    Danger,
    /// a gate
    Warning,
    /// a status
    Quiet,
}

impl Tone {
    fn colours(self, theme: &Theme) -> (Hsla, Hsla) {
        match self {
            Tone::Danger => (theme.danger_soft, theme.danger),
            Tone::Warning => (theme.warning_soft, theme.warning),
            Tone::Quiet => (theme.surface, theme.muted),
        }
    }
}

/// A strip above or under content (`Notice.tsx`): edge to edge, 10 over
/// and under, 16 in, secondary text in its tone on its ground; a quiet one
/// keeps a hairline under it.
// SDK gap: the kit's `Notice`; the SDK builds it later
pub(crate) fn notice(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    tone: Tone,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let (ground, words) = tone.colours(theme);
    div()
        .id(id)
        .w_full()
        .flex_none()
        .flex()
        .items_center()
        .gap(design::space::MD)
        .map(|strip| design::wraps(strip, ladder))
        .py(design::space::MD)
        .px(design::space::BLOCK)
        .bg(ground)
        .when(matches!(tone, Tone::Quiet), |strip| {
            strip.border_b_1().border_color(theme.border)
        })
        .child(
            design::beside(div())
                .text_type(ladder.secondary)
                .text_color(words)
                .child(text.into()),
        )
}

pub(crate) fn stage<'a>(
    forge: &'a Forge,
    query: &Query,
    element_id: &str,
    loading: Reading,
    cx: &mut Context<Forge>,
    (ladder, theme): (&Ladder, &Theme),
) -> Result<&'a Reply, AnyElement> {
    match forge.stage(query) {
        Stage::Ready(reply) => Ok(reply),
        Stage::Loading => Err(reading(element_id, loading, ladder, theme)),
        Stage::Failed(refusal) => Err(refused(query, element_id, refusal, cx, (ladder, theme))),
    }
}

pub(crate) fn landed<'a, T>(
    forge: &'a Forge,
    lists: fn(&Forge) -> &BTreeMap<Query, Paged<T, Forge>>,
    query: &Query,
    (element_id, loading): (&str, Reading),
    cx: &mut Context<Forge>,
    (ladder, theme): (&Ladder, &Theme),
) -> Result<&'a Paged<T, Forge>, AnyElement> {
    let list = lists(forge).get(query).filter(|list| !list.is_loading());
    let Some(list) = list else {
        return Err(reading(element_id, loading, ladder, theme));
    };
    match list.failed() {
        Some(refusal) => Err(refused(query, element_id, refusal, cx, (ladder, theme))),
        None => Ok(list),
    }
}

fn reading(element_id: &str, reads: Reading, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let key = id(format!("{element_id}-loading"));
    reads.drawn(key, ladder, theme).into_any_element()
}

pub(crate) fn refused(
    query: &Query,
    element_id: &str,
    refusal: &view::host::Error,
    cx: &mut Context<Forge>,
    (ladder, theme): (&Ladder, &Theme),
) -> AnyElement {
    let query = query.clone();
    let retry = cx.listener(move |forge, _: &ClickEvent, _, cx| forge.retry(query.clone(), cx));
    design::refused(element_id, design::sentence(refusal), ladder, theme, retry).into_any_element()
}

pub(crate) fn reading_on(key: &str, reads: Reading, ladder: &Ladder, theme: &Theme) -> AnyElement {
    design::reading(id(key.to_owned()), reads.said, theme)
        .px(design::space::BLOCK)
        .min_h(ladder.row_tall)
        .into_any_element()
}

/// How tall a notice's action is: its `secondary` line and 6 over and
/// under (`Notice.tsx`), and how far its press reaches past it on every
/// side (its `hitSlop`).
const NOTICE_ACTION: Rems = design::rem(30.);
const NOTICE_SLOP: Rems = design::rem(8.);

/// A notice's one action at its right (`Notice.tsx` `action`): medium, in
/// the notice's tone, 8 in from its left; its press reaches 8 past it on
/// every side, padded by the reach and handed back by a negative margin,
/// so the word sits where Expo's does.
// SDK gap: the kit's `Notice` action (`design::refused` has its Retry
// alone); the SDK builds it later
pub(crate) fn notice_action(
    id: impl Into<ElementId>,
    label: &'static str,
    tone: Tone,
    (ladder, theme): (&Ladder, &Theme),
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .h(NOTICE_ACTION + NOTICE_SLOP * 2.)
        .flex()
        .items_center()
        .pl(design::space::SM + NOTICE_SLOP)
        .pr(NOTICE_SLOP)
        .m(-NOTICE_SLOP)
        .text_type(ladder.secondary)
        .text_color(tone.colours(theme).1)
        .font_weight(FontWeight::MEDIUM)
        .role(Role::Button)
        .aria_label(label)
        .focusable()
        .on_click(press)
        .child(label)
}

pub(crate) fn pending(
    forge: &Forge,
    scope: &Scope,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    let lines = pending_lines(forge, scope, cx, ladder, theme);
    let lines = div().flex().flex_col().children(lines);
    let over = crate::ui::pending_over(forge, scope, lines, theme)?;
    Some(over.into_any_element())
}

/// The writes of `scope` (`parts.tsx` `PendingRows`): each a quiet strip
/// saying what is on its way, or, once it did not land, a danger strip
/// saying why in every view's words (`design::ended`), with Dismiss.
pub(crate) fn pending_lines(
    forge: &Forge,
    scope: &Scope,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    forge
        .pending_in(scope)
        .into_iter()
        .map(|op| {
            let at = op.id;
            let line = |words: String, tone| {
                let key = id(format!("forge-pending-{at}"));
                notice(key, words, tone, ladder, theme)
            };
            let strip = |said: &str, tone| line(format!("{} · {said}", op.label), tone);
            let dismiss = cx.listener(move |forge, _: &ClickEvent, _, cx| forge.dismiss(at, cx));
            let dismissed = |tone| {
                notice_action(
                    id(format!("forge-pending-{at}-dismiss")),
                    say!(dismiss),
                    tone,
                    (ladder, theme),
                    dismiss,
                )
                .aria_label(words::dismiss(&op.label))
            };
            match &op.progress {
                Progress::Submitting => line(op.label.clone(), Tone::Quiet).child(design::spinner(
                    "waiting",
                    say!(submitting),
                    theme,
                )),
                Progress::Refused(why) => {
                    let goes = cx.listener(move |forge, _: &(), _, cx| forge.dismiss(at, cx));
                    let dismissed = dismissed(Tone::Danger);
                    let dismissed = design::goes_once_read(why.clone(), dismissed, goes);
                    strip(why, Tone::Danger).child(dismissed)
                }
                Progress::Unanswered => strip(say!(not_answered_yet_check_whether), Tone::Quiet)
                    .child(dismissed(Tone::Quiet)),
            }
            .into_any_element()
        })
        .collect()
}

/// Whether a write of the open change (a review among them) is on its
/// way: a second built from what is on screen could land twice.
pub(crate) fn sending(forge: &Forge) -> bool {
    forge.change_scope().is_some_and(|scope| forge.busy(&scope))
}

/// What every screen says over its body: that the session is unread, for as
/// long as it is, and the last refusal of what the view did on its own (a
/// followed link).
pub(crate) fn notices(
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let line = div()
        .py(design::space::MD)
        .px(design::space::BLOCK)
        .text_type(ladder.secondary);
    let unread = crate::ui::session_unread(forge, theme);
    let unread = unread.map(|line| line.text_type(ladder.secondary).into_any_element());
    let refusal = crate::ui::notice(forge, line, cx, theme, ladder);
    let refusal = refusal.map(IntoElement::into_any_element);
    unread.into_iter().chain(refusal).collect()
}

// ------------------------------------------------------------------ controls

/// A copy control: `text` to the clipboard, a check over its glyph for a
/// moment once it is there; off while there is nothing to copy (a link
/// with no chain known).
pub(crate) fn copy_button(
    key: &'static str,
    [glyph, name, said]: [&'static str; 3],
    text: Option<String>,
    forge: &Forge,
    cx: &mut Context<Forge>,
    (ladder, theme): (&Ladder, &Theme),
) -> impl IntoElement {
    let answer = forge.on_page.answers.of(key, cx);
    let enabled = text.is_some();
    let press = cx.listener(move |forge, _: &ClickEvent, _, cx| {
        let Some(text) = text.clone() else { return };
        forge.copy(text, key, cx);
    });
    design::icon_button(
        id(key),
        design::done_icon(glyph, said, answer, ladder.icon, theme),
        name,
        ladder,
        theme,
        press,
    )
    .enabled(enabled)
}

/// The kit's small outline button with its glyph (`Button.tsx` `small`
/// with `icon`): `design::button(..).small()`'s face, 36 tall, 12 in, the
/// glyph at 16 before the label in secondary medium; its press reaches
/// past its edges to a finger's box. A small button with no glyph is
/// `design::button(..).small()`.
// SDK gap: a button's glyph (`Button.tsx` `icon`); the SDK builds it later
pub(crate) struct SmallButton {
    id: ElementId,
    label: SharedString,
    icon: &'static str,
    enabled: bool,
    named: Option<String>,
    opens: bool,
    ladder: Ladder,
    theme: Theme,
    click: Press,
}

pub(crate) fn small_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    icon: &'static str,
    ladder: &Ladder,
    theme: &Theme,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> SmallButton {
    SmallButton {
        id: id.into(),
        label: label.into(),
        icon,
        enabled: true,
        named: None,
        opens: false,
        ladder: *ladder,
        theme: *theme,
        click: Box::new(click),
    }
}

impl SmallButton {
    pub(crate) fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub(crate) fn named(mut self, name: impl Into<String>) -> Self {
        self.named = Some(name.into());
        self
    }

    pub(crate) fn picks(mut self, what: &str) -> Self {
        self.opens = true;
        let name = format!("{what}: {}", self.label);
        self.named(name)
    }
}

impl IntoElement for SmallButton {
    type Element = Div;

    fn into_element(self) -> Div {
        let theme = self.theme;
        // the kit's outline; a disabled one faint on a quiet edge
        let (edge, words) = match self.enabled {
            true => (theme.border_strong, theme.foreground),
            false => (theme.border, theme.faint),
        };
        let name = self.named.map_or(self.label.clone(), SharedString::from);
        let press = design::hit(self.id, self.ladder.hit, SMALL, px(1.), &self.ladder)
            .role(Role::Button)
            .aria_label(name)
            .when(self.opens, |press| {
                press.aria_has_popup(view::accesskit::HasPopup::Menu)
            });
        let press = match self.enabled {
            true => press.focusable().on_click(self.click),
            false => press.aria_disabled(true),
        };
        let narrow = self.ladder.narrow;
        design::tall(div(), SMALL, &self.ladder)
            .relative()
            .when(narrow, |button| button.min_w_0().py(design::space::XXS))
            .px(design::space::LG)
            .flex()
            .when(!narrow, Styled::flex_none)
            .items_center()
            .justify_center()
            .gap(design::space::SM)
            .border_1()
            .border_color(edge)
            .text_color(words)
            .text_type(self.ladder.secondary)
            .font_weight(FontWeight::MEDIUM)
            .when(!narrow, Styled::whitespace_nowrap)
            .child(design::icon(self.icon, SMALL_ICON))
            .child(div().min_w_0().child(self.label))
            .child(press)
    }
}

/// A button taking `share` parts of its row (`Button` `wide` with
/// `flex: share`): it grows from nothing by its share of the room the
/// row has, its box stretched across it; in a narrow pane, whose row
/// [`design::wraps`], across a line of its own.
// SDK gap: the kit's `Button` `wide` with its `flex` share (`form_verbs`
// gives only cancel and the verb taking the rest); the SDK builds it later
pub(crate) fn share(share: f32, button: impl IntoElement, ladder: &Ladder) -> Div {
    let mut cell = div().min_w(px(0.)).flex().flex_col().child(button);
    if ladder.narrow {
        return cell.w_full();
    }
    let style = cell.style();
    style.flex_grow = Some(share);
    style.flex_basis = Some(px(0.).into());
    cell
}

/// One filter chip (`Choice.tsx` `Chips`): its label, and its count in
/// the data face.
// SDK gap: the kit's `Chips`; the SDK builds it later
pub(crate) struct Chip {
    pub(crate) id: ElementId,
    pub(crate) label: &'static str,
    pub(crate) count: Option<usize>,
}

/// Filter chips (`Choice.tsx` `Chips`): 32 tall outline boxes 8 apart,
/// the chosen one in ink, scrolling sideways, or in a narrow pane under
/// each other; each press reaches a finger's box.
pub(crate) fn chips(
    (row_id, label): (&str, &'static str),
    chips: Vec<Chip>,
    chosen: usize,
    ladder: &Ladder,
    theme: &Theme,
    pick: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let pick = std::rc::Rc::new(pick);
    let theme = *theme;
    let row = div()
        .id(id(row_id.to_owned()))
        .role(Role::Group)
        .aria_label(label)
        .flex()
        .flex_none()
        .gap(design::space::SM)
        .py(design::space::SM)
        .px(design::space::BLOCK)
        .map(|row| match ladder.narrow {
            true => row.flex_wrap(),
            false => row.overflow_x_scroll(),
        });
    row.children(chips.into_iter().enumerate().map(|(index, chip)| {
        let pick = pick.clone();
        let click =
            move |_: &ClickEvent, window: &mut Window, app: &mut App| pick(index, window, app);
        chip_box(chip, index == chosen, ladder, &theme, click)
    }))
}

fn chip_box(
    chip: Chip,
    chosen: bool,
    ladder: &Ladder,
    theme: &Theme,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let (ground, edge, words, count) = match chosen {
        true => (
            Some(theme.primary),
            theme.primary,
            theme.primary_foreground,
            theme.primary_foreground,
        ),
        false => (None, theme.border_strong, theme.foreground, theme.muted),
    };
    let counted = chip.count.map(|count| count.to_string());
    let name = design::heard([chip.label.to_owned(), counted.unwrap_or_default()]);
    design::tall(div(), CHIP, ladder)
        .relative()
        .flex()
        .when(!ladder.narrow, Styled::flex_none)
        .items_center()
        .gap(design::space::XS)
        .px(design::space::MD)
        .border_1()
        .border_color(edge)
        .when_some(ground, |chip, ground| chip.bg(ground))
        .text_type(ladder.secondary)
        .text_color(words)
        .when(!ladder.narrow, Styled::whitespace_nowrap)
        .child(chip.label)
        .children(chip.count.map(|count_| {
            div()
                .font_family(design::fonts::FAMILY_MONO)
                .text_size(ladder.tiny.size)
                .text_color(count)
                .child(count_.to_string())
        }))
        .child(
            design::hit(chip.id, ladder.hit, CHIP, px(1.), ladder)
                .role(Role::Button)
                .aria_label(name)
                .aria_toggled(chosen.into())
                .focusable()
                .on_click(click),
        )
}

/// One tab of a `design::strip` (`design::tab`), its count after its
/// label in the data face, faint (`Choice.tsx` `Strip`); `chosen` when it
/// is the open one.
pub(crate) fn strip_tab(
    element_id: ElementId,
    label: &str,
    count: Option<Count>,
    chosen: bool,
    ladder: &Ladder,
    theme: &Theme,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    design::tab(element_id, label.to_owned(), chosen, ladder, theme, click).children(count.map(
        |count| {
            (count.drawn())
                .ml(design::space::XXS)
                .font_family(design::fonts::FAMILY_MONO)
                .text_size(ladder.tiny.size)
                .font_weight(FontWeight::NORMAL)
                .text_color(theme.muted)
        },
    ))
}

/// The strip over a document or a folder (`repo.tsx` `FileBar`): at least
/// a control tall on `surface`, 16 in, 6 over and under, a hairline under
/// it; the title secondary in the data face at the left, `right` a caption
/// at the right.
pub(crate) fn file_bar(
    key: &str,
    title: impl Into<SharedString>,
    right: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let title = div()
        .font_family(design::fonts::FAMILY_MONO)
        .text_type(ladder.secondary)
        .child(title.into());
    let right: SharedString = right.into();
    bar(key, title, caption(right, ladder, theme), ladder, theme)
}

/// A [`file_bar`] holding `left` (truncating) and `right` as they are
/// drawn: a file's facts beside its Source and Wrap.
pub(crate) fn bar(
    key: &str,
    left: impl IntoElement,
    right: impl IntoElement,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id(id(key.to_owned()))
        .w_full()
        .min_h(ladder.control)
        .flex()
        .flex_none()
        .items_center()
        .gap(design::space::SM)
        .map(|bar| design::wraps(bar, ladder))
        .px(design::space::BLOCK)
        .py(design::space::XS)
        .bg(theme.surface)
        .border_b_1()
        .border_color(theme.border)
        .child(design::one_line(design::beside(div()), ladder).child(left))
        .child(
            div()
                .when(!ladder.narrow, Styled::flex_none)
                .min_w_0()
                .child(right),
        )
}

// ------------------------------------------------------------------ forge rows

/// A badge's tint (`Badge.tsx` `Tint`).
#[derive(Clone, Copy)]
// SDK gap: the kit's `Badge` tints (`design::badge` takes the colours);
// the SDK builds them later
pub(crate) enum Tint {
    /// on `surface_raised`, muted
    Plain,
    Ok,
    Warn,
    Danger,
    Highlight,
}

/// A state word on the kit's 20 tall tag (`Badge.tsx`), in its tint.
// SDK gap: the kit's `Badge` tints; the SDK builds them later
pub(crate) fn badge(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    tint: Tint,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let (words, ground) = match tint {
        Tint::Plain => (theme.muted, theme.surface_raised),
        Tint::Ok => (theme.success, theme.success_soft),
        Tint::Warn => (theme.warning, theme.warning_soft),
        Tint::Danger => (theme.danger, theme.danger_soft),
        Tint::Highlight => (theme.highlight, theme.highlight_soft),
    };
    design::badge(id, label, ladder, words, ground)
}

/// A change's state as a badge (`parts.tsx` `StateBadge`): open ok,
/// merged agent, closed plain.
pub(crate) fn state_badge(
    state: ChangeState,
    key: &str,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let tint = match state {
        ChangeState::Open => Tint::Ok,
        ChangeState::Merged => Tint::Highlight,
        ChangeState::Closed => Tint::Plain,
    };
    badge(
        id(key.to_owned()),
        design::capital(words::change_state(state)),
        tint,
        ladder,
        theme,
    )
}

/// The dot a change row leads with (`parts.tsx` `StateDot`).
fn state_dot(state: ChangeState, theme: &Theme) -> Div {
    let colour = match state {
        ChangeState::Open => theme.success,
        ChangeState::Merged => theme.highlight,
        ChangeState::Closed => theme.faint,
    };
    div().size(DOT).rounded_full().bg(colour)
}

/// Where a change row is listed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Listed {
    /// the root's, across every repository: a branch leads, its
    /// repository is named first, in the reading face
    Root,
    /// its repository's Changes tab: its state dot leads, its comments
    /// are counted, in the data face
    Repo,
}

/// One change (`parts.tsx` `ChangeRow`): `<title> #n`, whose number stands
/// whole beside a title that is cut, the caption
/// `<source> → <target> · <author> · N comments`; listed by judgment,
/// what it asks of me. Where it is listed ([`Listed`]) sets its lead and
/// its caption.
pub(crate) fn change_row(
    summary: &ChangeSummary,
    asked: bool,
    listed: Listed,
    forge: &Forge,
    ladder: &Ladder,
    theme: &Theme,
) -> Row {
    let across = listed == Listed::Root;
    let author = forge.principal_name(&summary.author);
    let asks = asked.then(|| say!(review_requested).to_owned());
    let comments = words::comments(summary.comment_count);
    let said = crate::ui::changes::change_said(summary, &author, asked);
    let said = match across {
        true => design::heard([said, summary.repo.clone()]),
        false => said,
    };
    let words: Vec<String> = across
        .then(|| summary.repo.clone())
        .into_iter()
        .chain(std::iter::once(words::wanted(summary, &author)))
        .chain((!across).then_some(comments))
        .chain(asks)
        .collect();
    let caption_line = caption(words.join(" · "), ladder, theme)
        .when(!across, |line| line.font_family(design::fonts::FAMILY_MONO));
    let number = div()
        .flex_none()
        .text_color(theme.muted)
        .child(format!("#{}", summary.n));
    let title = design::one_line(div().min_w(px(0.)), ladder).child(summary.title.clone());
    let title = design::wraps(div().flex().gap(design::space::XS), ladder)
        .text_type(ladder.body)
        .child(title)
        .child(number);
    let lead = match listed {
        Listed::Root => lead_icon("git-branch", ladder, theme),
        Listed::Repo => state_dot(summary.state, theme).into_any_element(),
    };
    Row::new(
        id(format!("forge-change-{}-{}", summary.repo, summary.n)),
        title,
    )
    .lead(lead)
    .caption(caption_line)
    .chevron()
    .says(said)
}

/// A git time as `3 Oct 2026, 4:00 AM` (`parts.tsx` `when`).
pub(crate) fn when(seconds: i64) -> String {
    // a time before 1970 reads as 1970
    let at = u64::try_from(seconds).unwrap_or_default() * 1000;
    format!("{}, {}", design::day(at), design::clock(at))
}

/// One commit (`parts.tsx` `CommitRow`): its title, `<short> · <author> ·
/// <date, time>`, and `· N parents` for a merge. The time goes to a line
/// of its own whole where the line is too short for it.
pub(crate) fn commit_row(commit: &CommitInfo, place: Place, ladder: &Ladder, theme: &Theme) -> Row {
    let short = design::short_hex(&commit.oid);
    let written = when(commit.author.time);
    let time = match commit.parents.len() {
        0 | 1 => written,
        parents => say!(written_and_parents, written, parents),
    };
    let title = match summary_of(commit) {
        summary if summary.is_empty() => short.clone(),
        summary => summary,
    };
    let author = String::from_utf8_lossy(&commit.author.name);
    let who = design::one_line(div().min_w(px(0.)), ladder).child(format!("{short} · {author} ·"));
    let time = div().when(!ladder.narrow, Styled::flex_none).child(time);
    let facts = div()
        .flex()
        .flex_wrap()
        .gap_x(design::space::XXS)
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(who)
        .child(time);
    Row::titled(id(format!("forge-commit-{}", commit.oid)), title)
        .on_the_logs_line(place)
        .caption(facts)
        .chevron()
        .says(crate::ui::commits::commit_said(commit))
}

// ------------------------------------------------------------------ the ref sheet

/// The ref sheet (`parts.tsx` `RefSheet`) for `menu`: Branches | Tags,
/// the filter, a row per ref with `default` on the default head and a
/// check on the picked one; a pick closes it.
pub(crate) fn ref_sheet(
    open: &Dropdown,
    title: &str,
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let menu = open.menu;
    let close =
        cx.listener(move |forge, _: &(), window, cx| forge.close_dropdown(menu, window, cx));
    let key = menu.key();
    let body = div()
        .id(id(format!("{key}-rows")))
        .size_full()
        .when(ladder.narrow, |body| body.overflow_y_scroll())
        .flex()
        .flex_col()
        .child(design::sheet_title(
            id(format!("{key}-head")),
            title.to_owned(),
            ladder,
            theme,
        ))
        .child(ref_sheet_controls(open, forge, cx, ladder, theme))
        .child(ref_sheet_list(open, forge, cx, ladder, theme));
    design::sheet(id(format!("{key}-sheet")), title.to_owned(), ladder, theme)
        .detents([0.6, 0.92])
        .on_dismiss(close)
        .child(body)
        .into_any_element()
}

/// The sheet's Branches | Tags and its filter.
fn ref_sheet_controls(
    open: &Dropdown,
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let menu = open.menu;
    let key = menu.key();
    let choices = [("branches", say!(branches)), ("tags", say!(tags))]
        .map(|(slug, word)| (id(format!("{key}-{slug}")), SharedString::from(word)));
    let pick = cx.processor(move |forge, index: usize, _, cx| {
        forge.menu_of(index == 1, cx);
    });
    let kinds = forge.menu_offers_tags(menu).then(|| {
        design::segmented(
            id(format!("{key}-kind")),
            say!(branches_or_tags),
            ladder,
            theme,
            Some(usize::from(open.tags)),
            choices,
            pick,
        )
    });
    let filter = Input::new(id(format!("{key}-filter")), &open.search, say!(filter))
        .virtual_keyboard(VirtualKeyboard::Search)
        .placeholder(say!(filter))
        .on_change(cx.listener(|forge, _: &view::wire::TextChange, _, cx| forge.menu_step(0, cx)));
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .p(design::space::BLOCK)
        .children(kinds)
        .child(design::field(filter, ladder, theme).lead("search"))
}

/// The refs the sheet lists, a row each, as one `Menu` composite the
/// arrows walk (`{key}-menu`); virtual, as a repository can hold many.
/// Where it lists none it says so.
fn ref_sheet_list(
    open: &Dropdown,
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let menu = open.menu;
    let none = |said: String| {
        let key = id(format!("{}-none", menu.key()));
        quiet(key, said, ladder, theme).into_any_element()
    };
    let Some(query) = forge.menu_query() else {
        return none(say!(default_head_is_always_branch).to_owned());
    };
    let reading = (menu.key(), words::READING_REFS);
    let read = landed(
        forge,
        |forge| &forge.refs,
        &query,
        reading,
        cx,
        (ladder, theme),
    );
    let goes_on = match read {
        Ok(listed) => listed.goes_on(),
        Err(state) => return state,
    };
    let names = Rc::new(forge.menu_list(menu));
    if names.is_empty() && !goes_on {
        return none(words::none_listed(open.tags, !open.search.is_blank()));
    }
    let count = names.len();
    let active = forge.menu_row().min(count.saturating_sub(1));
    let on = goes_on.then_some(query);
    let rows = count + usize::from(on.is_some());
    let pick = cx
        .processor(move |forge, name: Vec<u8>, window, cx| forge.menu_pick(menu, name, window, cx));
    let pressed = names.clone();
    let composite = design::composite(id(format!("{}-menu", menu.key())), Role::Menu, say!(refs))
        .active(active, count)
        .track_scroll(&open.scroll)
        .on_move(cx.processor(move |forge, index: usize, _, cx| {
            forge.on_page.tall.reveals(menu.key(), index);
            forge.menu_at(index, cx)
        }))
        .on_press(move |press, window, app| pick(pressed[press.index].clone(), window, app));
    let row = ref_rows(
        menu,
        names,
        (forge.default_head(), forge.menu_picked(menu)),
        composite.items().goes_on(on.is_some()),
        (*ladder, *theme),
    );
    let look = (*ladder, *theme);
    let paint = cx.processor(move |forge, range: Range<usize>, _, cx| {
        if let Some(query) = on.as_ref().filter(|_| range.end > count) {
            forge.read_on(query);
        }
        let drawn = |index: usize| match on.as_ref().filter(|_| index == count) {
            Some(query) => {
                let more = ("forge-refs-more", words::READING_REFS);
                let listed = forge.refs.get(query);
                rest_of(listed, query, more, cx, (&look.0, &look.1))
            }
            None => row(index),
        };
        range.map(drawn).collect::<Vec<AnyElement>>()
    });
    let key = format!("{}-items", menu.key());
    let rows = (rows, Holds::Titles);
    let list = window((menu.key(), &key), rows, &open.scroll, paint, forge, ladder);
    long(composite.build(), ladder, cx)
        .flex()
        .flex_col()
        .child(list)
        .into_any_element()
}

fn ref_rows(
    menu: Menu,
    names: Rc<Vec<Vec<u8>>>,
    (head, picked): (Vec<u8>, Vec<u8>),
    items: design::Items,
    (ladder, theme): (Ladder, Theme),
) -> impl Fn(usize) -> AnyElement + 'static {
    move |index| {
        let Some(name) = names.get(index) else {
            return div().into_any_element();
        };
        let mut row = Row::data(
            id(format!("forge-ref-{}", crate::words::path_text(name))),
            ref_label(name),
        );
        if *name == head {
            let badge = design::badge(
                id(format!("{}-default", menu.key())),
                say!(default),
                &ladder,
                theme.muted,
                theme.surface_raised,
            );
            row = row.tail(badge);
        }
        if *name == picked {
            row = row.tail(design::icon("check", ladder.icon_row).text_color(theme.foreground));
        }
        let row = row
            .press(&ladder, &theme)
            .aria_label(words::ref_said(&ref_label(name), *name == head))
            .aria_toggled((*name == picked).into());
        items
            .item(index, row, Role::MenuItemRadio)
            .into_any_element()
    }
}

// ------------------------------------------------------------------ the people sheet

/// What the people sheet is for: its id, title, the line under it, and
/// who it leaves out.
pub(crate) struct PeopleAsk<'a> {
    pub(crate) key: &'static str,
    pub(crate) title: &'static str,
    pub(crate) caption: Option<&'static str>,
    pub(crate) skip: &'a [forge_contract::Principal],
}

pub(crate) fn people_sheet(
    ask: PeopleAsk<'_>,
    pick: impl Fn(&mut Forge, forge_contract::Principal, &mut Context<Forge>) + Clone + 'static,
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let close = cx.listener(|forge, _: &(), _, cx| forge.close_sheet(cx));
    let filter = Input::new(
        id(format!("{}-filter", ask.key)),
        &forge.people_search,
        say!(search_members),
    )
    .virtual_keyboard(VirtualKeyboard::Search)
    .placeholder(say!(search_members));
    let head = design::sheet_title(id(format!("{}-head", ask.key)), ask.title, ladder, theme)
        .children(ask.caption.map(|said| caption(said, ladder, theme)));
    let body = div()
        .id(id(format!("{}-body", ask.key)))
        .size_full()
        .when(ladder.narrow, |body| body.overflow_y_scroll())
        .flex()
        .flex_col()
        .child(head)
        .child(
            div()
                .p(design::space::BLOCK)
                .child(design::field(filter, ladder, theme).lead("search")),
        )
        .child(people_rows(&ask, pick, forge, cx, ladder, theme));
    design::sheet(id(ask.key), ask.title, ladder, theme)
        .detents([0.6, 0.92])
        .on_dismiss(close)
        .child(body)
        .into_any_element()
}

fn people_rows(
    ask: &PeopleAsk<'_>,
    pick: impl Fn(&mut Forge, forge_contract::Principal, &mut Context<Forge>) + Clone + 'static,
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let offered = forge.offered().into_iter();
    let people: Vec<forge_contract::Principal> = offered
        .filter(|person| !ask.skip.contains(person))
        .collect();
    let reading = people.is_empty() && forge.people.is_loading();
    if reading {
        let key = format!("{}-reading", ask.key);
        let coming = words::READING_PEOPLE.drawn(id(key), ladder, theme);
        return coming.into_any_element();
    }
    let press = cx.listener(|forge, _: &ClickEvent, _, cx| forge.show_more_people(cx));
    let (key, further) = (format!("{}-more", ask.key), forge.people.further());
    let further = design::show_more(further, (&key, say!(people)), ladder, theme, press);
    let none = people.is_empty() && further.is_none();
    if none {
        return quiet(
            id(format!("{}-none", ask.key)),
            say!(no_member_has_this_name),
            ladder,
            theme,
        )
        .into_any_element();
    }
    let list =
        (!people.is_empty()).then(|| people_list(ask, people, pick, forge, cx, (ladder, theme)));
    rest(div().id(id(format!("{}-rows", ask.key))), ladder)
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .children(list)
        .children(further)
        .into_any_element()
}

fn people_list(
    ask: &PeopleAsk<'_>,
    people: Vec<forge_contract::Principal>,
    pick: impl Fn(&mut Forge, forge_contract::Principal, &mut Context<Forge>) + Clone + 'static,
    forge: &Forge,
    cx: &mut Context<Forge>,
    (ladder, theme): (&Ladder, &Theme),
) -> Stateful<Div> {
    let presses = people.iter().map(|person| {
        let (pick, picked) = (pick.clone(), person.clone());
        let press = cx.listener(move |forge, _: &ClickEvent, _, cx| {
            forge.close_sheet(cx);
            pick(forge, picked.clone(), cx);
        });
        design::Presses::of(person.account().unwrap_or_default().to_string()).press(press)
    });
    let presses = presses.collect();
    let moved = cx.processor(|forge, stand: design::Stand, _, cx| {
        forge.on_page.people = stand;
        cx.notify();
    });
    let list = id(format!("{}-list", ask.key));
    let list = design::options(list, ask.title, &forge.on_page.people, presses, moved);
    let (list, made) = design::partly(list, forge.people.goes_on());
    let rows = people.into_iter().enumerate().map(|(at, person)| {
        let name = forge.principal_name(&person);
        let number = say!(
            account_person,
            person = person.account().unwrap_or_default()
        );
        let said = design::heard([name.clone(), number.clone()]);
        let key = person.account().unwrap_or_default();
        let row = Row::titled(id(format!("{}-{key}", ask.key)), name)
            .lead(design::face(
                forge.faces().by(&person),
                ladder.avatar,
                theme,
            ))
            .caption(caption(number, ladder, theme))
            .press(ladder, theme);
        made.option(at, row, false).aria_label(said)
    });
    list.flex().flex_col().children(rows)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_size_reads_as_the_expo_app_says_it() {
        for (bytes, said) in [
            (38, "38 B"),
            (1023, "1023 B"),
            (6963, "6.8 KB"),
            (12 * 1024, "12 KB"),
            (1_468_006, "1.4 MB"),
        ] {
            assert_eq!(super::size_of(bytes), said);
        }
    }
}
