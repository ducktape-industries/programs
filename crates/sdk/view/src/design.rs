//! The shapes every view repeats, in one visual language: the design tokens
//! (re-exported whole), the type scale, heights and spacing as [`Pixels`]
//! (`text`, `size`, `space`), and the empty state, refused-with-retry
//! screen, quiet line, heading and mono run views used to copy between
//! them, and the controls: buttons, tabs, the segmented choice, the switch
//! and the row it sits in, the pane divider, the link and the menu at the
//! pointer ([`menu`]). The number and time formatters (`format.rs`) sit
//! beside them for the same reason. The phone's shapes sit here too: the
//! width class a view lays out by ([`width_class`]), the size ladder it
//! picks by the session's pointer ([`ladder`]), the page stack ([`Pages`])
//! and the page frame ([`page`]) a Compact layout is made of, and the sheet
//! ([`sheet`]). The words every view says of a refusal and of a write that
//! did not land ([`sentence`], [`failure`], [`ended`]), and of a network that is away ([`away`]), sit here too.
//!
//! The kit a phone page reaches for, each piece as the Expo app's kit
//! draws it under a finger and as the desktop always has under a pointer
//! (pick the ladder first: `window.ladder()`):
//! - a list: [`row`], its words ([`row_words`], [`row_title`],
//!   [`row_caption`]), [`lead`], [`chevron`], [`section_head`]
//! - a form: [`field`], [`button`] (`.small()`, `.busy(..)`), [`form_verbs`]
//! - a sheet: [`sheet`], [`sheet_head`], [`sheet_title`], [`sheet_row`], all at the page's own
//!   edge, `space::BLOCK`
//! - a choice: [`strip`] of [`tab`]s, [`segmented`], [`switch`]
//! - a state: [`empty_state`], [`refused`], [`quiet`], and work under way: [`spinner`], [`dots`],
//!   [`gleams`], [`bar`], [`top_bar`]
//! - a value a person takes elsewhere (a key, an address, a command): [`value_to_copy`]
//! - a letter as whoever gets it will see it: [`paper`], with what changed in it marked and a [`paper_legend`]
//! - a press answered for a moment: [`Button::result`], [`done_icon`], [`SheetRow::done`] and
//!   [`done_line`], with [`Answers`] for which control was pressed
//! - what moves: a row [`reorders`] or [`slides`], or comes in with [`appears_in_turn`] and
//!   [`Arrivals`]; a mark that turns, [`swapped_icon`], [`struck_icon`], [`tick`],
//!   [`closing_lock`]
//! - what changes by itself: a number, [`rolling`]; a line that gives way to the next, [`rolls`];
//!   a row's value, [`Moves`] and [`lit`]; a share done, [`done_ring`]
//! - what ends: a step of a job, [`step`], with [`Moves`] for what its row showed before; a line
//!   struck through or written, [`wipes_off`] and [`wipes_in`]
//! - a press: [`pressed`], [`hit`] for a control smaller than a finger,
//!   [`dense`] for a dense list's row
//! - words: [`sentence`], [`failure`], [`failure_as`], [`ended`], [`why_refused`], [`away`], [`fingerprint`], [`short_hex`]
pub use ::design::*;

pub use header_action::{HeaderAction, header_action, open_header_action};

mod afloat;
mod aged;
mod answers;
mod arrivals;
mod blocks;
mod bump;
mod carried;
mod cells;
mod chart;
mod copied;
mod counted;
mod covered;
mod curve;
mod disc;
mod faces;
mod format;
mod frame_to_come;
mod further;
#[cfg(test)]
mod gallery_tests;
mod grows;
mod header_action;
mod heard;
mod lines;
mod morphs;
mod motion;
#[cfg(test)]
mod motion_tests;
mod moves;
mod newer;
mod once;
mod opening;
mod over;
mod owed;
mod pages;
mod paper;
mod parts;
mod picker;
#[cfg(test)]
mod picker_tests;
pub mod placeholder;
mod play_line;
mod progress;
#[cfg(test)]
mod progress_tests;
mod qr;
#[cfg(test)]
mod reach_tests;
mod rim;
mod ring;
mod rolling;
mod rolls;
#[cfg(test)]
mod row_tests;
mod rows;
mod ruled;
mod side_pane;
mod slide_to;
mod slides;
mod spread;
mod stars;
mod steps;
mod stirring;
mod swaps;
mod timeline;
mod tip;
mod told;
mod under_hand;
mod unfold;
mod wakes;
#[cfg(test)]
mod web_tests;
mod wipes;
mod words;
mod written;
pub use afloat::Afloat;
pub use aged::{Worded, aged};
use answers::done_ground;
pub use answers::{
    AnswerWords, Answered, Answers, copies, done_icon, done_line, done_mark, done_words,
};
pub use arrivals::{Arrivals, Stood};
use blocks::paired;
pub use blocks::{
    Column, cell, fact, figures, legend, section, section_bar, share_part, share_row, share_track,
    status_line, table_head, table_row, title_bar, widths,
};
pub use bump::bumps;
pub use carried::{
    CarriedRows, Carries, Carrying, Lands, LetGo, Way, carried_by_keys, carried_said,
    carried_within, lands_by, moves_beside, moves_by_action, place_beside,
};
pub use cells::{table, table_cell};
pub use chart::{
    Chart, Line, Series, Span, Stacks, chart, chart_to_come, column_at, gaps_in, ink, nearest,
    plot, shade, stacked, time_at, trace,
};
pub use copied::{ValueToCopy, value_to_copy};
pub use counted::counted;
pub use covered::{Sent, covered};
pub use disc::disc_button;
pub use faces::{NAME_TAG_H, face, initialed, name_edge, name_tag};
pub(crate) use format::set_utc_offset;
pub use format::{
    ago, ago_in_words, chosen, clock, date, date_in_digits, day, day_and_month, day_of,
    days_since_1970, first_day_of_its_year, gigabytes, grouped, hour, initial, lasted, local,
    measured, moment, plural,
};
use frame_to_come::CardsFrame;
pub use further::{FURTHER, Further, show_earlier, show_more};
pub use grows::{
    Corner, MenuAt, MenuOrigin, comes_after, drawn_out, drawn_out_ground, grown_ground, shuts,
};
pub use heard::{Results, alerted, announced, read_as, spelled};
pub use lines::{DRAWS, Ink, bent, spark, sparks_in_turn, trail};
pub use morphs::said_in_turn;
use morphs::{morphed, stem, with_busy_mark};
pub use motion::{
    ARRIVE, CARRY, CHANGE, CROSS_IN, DRAWN_OUT, DROP, FOLD, GROW, KICK, LATCH, LEAVE, POP, PULSE,
    READ_UNSEEN_MS, SHUTS, SINK, STAGGER_MS, STROKE, TAP, TURN, WAKES, along, appears,
    appears_in_turn, arrives, arrives_from, carried, changes, comes_from, comes_once_open,
    comes_whole, drop_mark, eases, face_goes_on, fades_from, fades_in, fold_mark, folds, goes_on,
    grows_in_turn, joins, keeps_its_room, pops_in, pulses, reorders, ripples, rolled_line,
    rolled_words, rolls_from, shows_if_it_lasts, sinks, slides, slides_in, sprung, stands,
    stands_as_tall, swells, turns, unfolded,
};
use motion::{COMES_OUT, CROSS_OUT, LEADS, TRAILS, TURNS_OVER, faded, gives};
pub(crate) use motion::{covers_what_is_unseen, shows_over_what_stands};
pub use moves::{LIT, Moved, Moves, a_step_a_shade, clears_from, lit};
pub use newer::{Newer, show_new};
pub use once::Once;
pub use opening::Opening;
pub use over::{
    DISMISS, OPENS_NOTHING, PutAway, goes_line, goes_once_read, goes_over_content, nothing_opened,
    opens_nothing, passes_over_content, standing_line, stays_line, stays_over_content,
};
pub use owed::KeysOwed;
pub(crate) use pages::FLOATED_CONTROLS;
pub use pages::{
    BACK, Nav, Page, PageHeader, Pages, TitleRow, back_arrow, back_button, list_button, page,
    page_header, title_row,
};
pub use paper::{Inked, Inking, Paper, inked, labels_width, paper, paper_legend};
pub use parts::{Figure, Meter, Tone, bar, dot, figure, meter, status};
pub use picker::{
    Picker, PickerChoice, PickerList, picker, picker_choice, picker_list, picker_search,
    picker_with,
};
pub use placeholder::{Coming, Lead, coming};
pub use play_line::{PlayAct, PlayLine, PlayTold, Played, play_line, play_room};
pub use program::preview::byte_size;
pub use progress::{
    DONE, DOT_STEP_MS, FAILED, LOADING_CIRCLE, dots, dots_after, dots_toned, gleams, reading,
    spinner, spinner_after, spinner_sized, spinner_toned, top_bar, unconfirmed, under_way,
};
pub use qr::Qr;
pub use rim::{Rim, goes_round, rimmed};
pub use ring::{Arc, ROUND, Ring, arc, done_ring, shares};
pub use rolling::{COUNT, rolling, rolling_up};
pub use rolls::{ROLL, rolls};
pub use rows::{Kept, Presses, Rows, Stand, columns, options, partly, rows};
pub use ruled::{
    at_most_wide, column_shares, least_column, least_table, ruled, scrolled_table, shared_columns,
};
pub use side_pane::SidePane;
pub use slide_to::{Says, Slid, slide_to, slide_verbs};
pub use slides::slid_marks;
use slides::strip_of;
pub use spread::{Spread, Whole};
pub use stars::star;
pub use steps::{Step, step};
pub use stirring::{Stirs, nods_off_in_turn, snores, still, stirring};
pub use swaps::{closing_lock, radio, struck_icon, swapped_icon, tick};
pub use timeline::{UNDER_NAME, reply_box, timeline_body, timeline_event, timeline_head};
pub use tip::tip;
pub use told::{Said, Told};
pub use under_hand::{Hand, HandOver, UnderHand, rises, under_hand};
pub use wakes::{Woken, wakes};
pub use wipes::{STRIKE, wipes_in, wipes_off};
pub use words::{
    away, bytes, capital, clause, ended, failure, failure_as, heard, is_made_up, listed,
    network_called, program_called, sentence, unread, why_refused,
};
pub use written::{written_by, written_light};

use crate::element::Capitals;
use crate::prelude::*;
use crate::{AnyElement, Div, FontWeight, Hsla, Pixels, Rems, Stateful, StyleRefinement};
pub use gpui::Orientation;
use gpui::{BoxShadow, ScrollStrategy, relative};

pub const ROOT: f64 = ::design::ROOT;

pub const fn rem(px: f64) -> Rems {
    Rems((px / ROOT) as f32)
}

pub fn of_px(length: Pixels) -> Rems {
    Rems(f32::from(length) / ROOT as f32)
}

/// The pointer's steps of [`type_scale`], for what is drawn under a pointer alone; what a finger may
/// press too picks its role from the [`Ladder`].
pub mod text {
    use super::{Type, type_scale::Step};

    pub const LARGE: Type = Type::of(Step::Large.pointer());
    pub const TITLE: Type = Type::of(Step::Title.pointer());
    pub const BODY: Type = Type::of(Step::Body.pointer());
    pub const SECONDARY: Type = Type::of(Step::Secondary.pointer());
}

/// [`weight`](::design::weight) as weights an element takes.
pub mod weight {
    use crate::FontWeight;

    pub const REGULAR: FontWeight = FontWeight(::design::weight::REGULAR as f32);
    pub const MEDIUM: FontWeight = FontWeight(::design::weight::MEDIUM as f32);
    pub const STRONG: FontWeight = FontWeight(::design::weight::STRONG as f32);
}

/// [`height`] as sizes an element takes.
pub mod size {
    use super::rem;
    use crate::Rems;

    pub const ROW: Rems = rem(::design::height::ROW);
    pub const CONTROL: Rems = rem(::design::height::CONTROL);
    pub const AVATAR_SM: Rems = rem(::design::height::AVATAR_SM);
    pub const AVATAR: Rems = rem(::design::height::AVATAR);
    pub const AVATAR_LG: Rems = rem(::design::height::AVATAR_LG);
}

pub fn bar_room(touch: bool) -> Pixels {
    match touch {
        true => px(0.),
        false => px(16.),
    }
}

/// [`spacing`] as gaps and insets an element takes.
pub mod space {
    use super::rem;
    use crate::Rems;

    pub const HAIR: Rems = rem(::design::spacing::HAIR);
    pub const XXS: Rems = rem(::design::spacing::XXS);
    pub const XS: Rems = rem(::design::spacing::XS);
    pub const SM: Rems = rem(::design::spacing::SM);
    pub const MD: Rems = rem(::design::spacing::MD);
    pub const LG: Rems = rem(::design::spacing::LG);
    pub const BLOCK: Rems = rem(::design::spacing::BLOCK);
    pub const XL: Rems = rem(::design::spacing::XL);
}

/// How wide the body a view is laid out in is, for the one-pane question
/// ([`width::COMPACT_BELOW`], [`width::WIDE_FROM`]): a Compact body shows
/// one page of the view's [`Pages`] at a time; Medium and Wide dock panes,
/// by the view's own [`docks`] arithmetic. Measured where a render needs it
/// (`let rem = window.rem_size(); cx.measure(move |size| design::width_class(size.width, rem))`)
/// and matched visibly, never a view-private threshold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidthClass {
    Compact,
    Medium,
    Wide,
}

/// The [`WidthClass`] of a body `width` view pixels wide.
pub fn width_class(width: Pixels, rem_size: Pixels) -> WidthClass {
    let rems = width / rem_size;
    if rems < rem(width::COMPACT_BELOW).0 {
        WidthClass::Compact
    } else if rems < rem(width::WIDE_FROM).0 {
        WidthClass::Medium
    } else {
        WidthClass::Wide
    }
}

pub fn one_page(list: Rems, cx: &App) -> bool {
    let rem_size = f32::from(cx.rem_size());
    let holds_both = (list.0 + rem(width::PHONE).0) * rem_size;
    let is_narrow = cx.measure(move |size| f32::from(size.width) < holds_both);
    cx.touch() | is_narrow
}

/// A text role: a step of [`type_scale`], its size and the line height it is set on where the step
/// names one (the host's stands where it names none). Set on an element with
/// [`TextType::text_type`]. A view takes one from its [`Ladder`] and cannot make one of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Type {
    pub size: Rems,
    pub line: Option<Rems>,
}

const HOSTS_LINE_PER_SIZE: f32 = type_scale::HOSTS_LINE as f32;

impl Type {
    const fn of(set: type_scale::Set) -> Self {
        Self {
            size: rem(set.size),
            line: match set.line {
                Some(line) => Some(rem(line)),
                None => None,
            },
        }
    }
    /// For what is drawn with letters and is no word of a screen: an emoji shown as a picture, a
    /// letter that fills a face, the headings of a document somebody writes. A size of its own needs
    /// its reason where it is made: `clippy.toml` refuses the call without one.
    pub const fn off_the_scale(size: Rems, line: Option<Rems>) -> Self {
        Self { size, line }
    }
    /// How tall one line of it stands.
    pub fn line_h(self) -> Rems {
        self.line.unwrap_or(Rems(self.size.0 * HOSTS_LINE_PER_SIZE))
    }
    /// The same size on a line `line` tall, for words set to the lines of what they stand beside.
    pub const fn on_line(self, line: Rems) -> Self {
        Self {
            line: Some(line),
            ..self
        }
    }
}

/// [`Type`] on any styled element: `div().text_type(ladder.body)`.
pub trait TextType: Styled + Sized {
    #[expect(clippy::disallowed_methods, reason = "the one road a role takes")]
    fn text_type(self, role: Type) -> Self {
        let element = self.text_size(role.size);
        match role.line {
            Some(line) => element.line_height(line),
            None => element,
        }
    }
    /// Digits of one width, by which amounts under each other line up digit by digit.
    fn figures(mut self) -> Self {
        let of_one_width = vec![("tnum".to_owned(), 1)];
        let features = gpui::FontFeatures(std::sync::Arc::new(of_one_width));
        self.style().text.font_features = Some(features);
        self
    }
}

impl<E: Styled> TextType for E {}

const BASELINE_BELOW_CENTRE: f32 = (0.97 - 0.25) / 2.;

/// Smaller text centred beside larger text, dropped so both stand on one baseline: the UI face's
/// ascent and descent, which gpui lays a line out by and its flex does not align to.
pub fn on_baseline<E: Styled>(small: E, size: Rems, beside: Rems) -> E {
    small
        .relative()
        .top(gpui::rems((beside.0 - size.0) * BASELINE_BELOW_CENTRE))
}

/// A [`face`]'s size: its side, its letter's text role and weight, and how its corners round. A
/// side alone (`design::size::AVATAR`) sets its letter at 0.45 of it; a finger's rungs
/// ([`Ladder::avatar`] and the rest) are the Expo kit's `Avatar`, whose letter sizes are a
/// table, not one ratio, and medium.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    pub side: Rems,
    pub text: Type,
    pub weight: Option<FontWeight>,
    /// The radius of a square face's corners; `None` is a disc.
    pub corner: Option<Rems>,
}

/// The letter that stands for a name in a tile, which it fills.
#[expect(
    clippy::disallowed_methods,
    reason = "it is as large as its tile, and says nothing a reader reads"
)]
const fn letter(size: f64, line: Option<Rems>) -> Type {
    Type::off_the_scale(rem(size), line)
}

impl Face {
    /// A side of `side` px with its initial at 0.45 of it, in the face's
    /// own weight.
    pub const fn of(side: f32) -> Self {
        Self {
            side: rem(side as f64),
            text: letter(side as f64 * 0.45, None),
            weight: None,
            corner: None,
        }
    }
    /// The same face, square, its corners rounded by `radius`.
    pub const fn boxed(self, radius: Rems) -> Self {
        Self {
            corner: Some(radius),
            ..self
        }
    }
    const fn kit(side: f64, text: f64) -> Self {
        Self {
            side: rem(side),
            text: letter(text, Some(rem(text * 1.25))),
            weight: Some(FontWeight::MEDIUM),
            corner: None,
        }
    }
}

impl From<Pixels> for Face {
    fn from(side: Pixels) -> Self {
        Self::of(side.into())
    }
}

impl From<Rems> for Face {
    fn from(side: Rems) -> Self {
        Self::of(side.0 * ROOT as f32)
    }
}

/// The sizes a view draws its controls, rows and text at, from [`height`]
/// and [`type_scale`]: one set under a pointer, one under a finger (every
/// pressable thing at least [`Ladder::hit`] each way). Picked
/// once per render from the pane (`window.ladder()`) and
/// passed down to every helper that sizes something, so the choice is
/// visible where it is made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ladder {
    /// The session's pointer is a finger: the set this is.
    pub touch: bool,
    pub narrow: bool,
    /// a page's title row
    pub header: Rems,
    /// a list row
    pub row: Rems,
    /// a list row with a caption under its title; under a pointer, the row
    pub row_tall: Rems,
    /// a bar of [`tab`]s, its hairline included; under a pointer, a tab's
    /// least height
    pub strip: Rems,
    /// a row of a sheet
    pub sheet_row: Rems,
    /// a control on one line
    pub control: Rems,
    /// the smallest box a press lands in, each way
    pub hit: Rems,
    /// a person's initial in a row or beside a message
    pub avatar: Face,
    /// a person's initial inline: a title row, a mention
    pub avatar_inline: Face,
    /// a person's initial heading a sheet
    pub avatar_sheet: Face,
    /// a person's initial heading their own page
    pub avatar_detail: Face,
    /// an icon on an icon button or in a title row
    pub icon: Rems,
    /// an icon leading a list row
    pub icon_row: Rems,
    /// an icon leading a sheet row
    pub icon_sheet: Rems,
    /// the name a place opens with, and goes into its bar as the place scrolls; a figure or a code
    /// that stands alone
    pub large: Type,
    /// the name of the one thing a page is about
    pub heading: Type,
    /// a page's title in its title row, the title of a dialog
    pub title: Type,
    /// what is read and written, and the head of a section in it
    pub body: Type,
    /// a control's words: the body's size under a finger, the secondary one's under a pointer
    pub label: Type,
    /// what stands beside the body: a caption, a time, a count, a badge, code, which adds the data
    /// face, `.font_family(design::fonts::FAMILY_MONO)`
    pub secondary: Type,
}

/// The pointer's ladder.
pub const POINTER: Ladder = Ladder {
    touch: false,
    narrow: false,
    header: size::ROW,
    row: size::ROW,
    row_tall: size::ROW,
    strip: rem(::design::height::HIT),
    sheet_row: size::ROW,
    control: size::CONTROL,
    hit: rem(::design::height::HIT),
    avatar: Face::of(::design::height::AVATAR as f32),
    avatar_inline: Face::of(::design::height::AVATAR_SM as f32),
    avatar_sheet: Face::of(::design::height::AVATAR_LG as f32),
    avatar_detail: Face::of(::design::height::AVATAR_LG as f32),
    icon: rem(::design::height::ICON),
    icon_row: rem(::design::height::ICON),
    icon_sheet: rem(::design::height::ICON),
    large: text::LARGE,
    heading: Type::of(type_scale::Step::Heading.pointer()),
    title: text::TITLE,
    body: text::BODY,
    label: text::SECONDARY,
    secondary: text::SECONDARY,
};

/// The finger's ladder (each [`height`] names the line of the Expo app's theme it is from).
pub const TOUCH: Ladder = {
    use ::design::height::touch as h;
    use type_scale::Step;
    Ladder {
        touch: true,
        narrow: false,
        header: rem(h::HEADER),
        row: rem(h::ROW),
        row_tall: rem(h::ROW_TALL),
        strip: rem(h::STRIP),
        sheet_row: rem(h::SHEET_ROW),
        control: rem(h::CONTROL),
        hit: rem(h::HIT),
        avatar: Face::kit(h::AVATAR, h::AVATAR_TEXT),
        avatar_inline: Face::kit(h::AVATAR_INLINE, h::AVATAR_INLINE_TEXT),
        avatar_sheet: Face::kit(h::AVATAR_SHEET, h::AVATAR_SHEET_TEXT),
        avatar_detail: Face::kit(h::AVATAR_DETAIL, h::AVATAR_DETAIL_TEXT),
        icon: rem(h::ICON),
        icon_row: rem(h::ICON_ROW),
        icon_sheet: rem(h::ICON_SHEET),
        large: Type::of(Step::Large.touch()),
        heading: Type::of(Step::Heading.touch()),
        title: Type::of(Step::Title.touch()),
        body: Type::of(Step::Body.touch()),
        label: Type::of(Step::Body.touch()),
        secondary: Type::of(Step::Secondary.touch()),
    }
};

/// The [`Ladder`] for a device: [`TOUCH`] when its primary pointer is a
/// finger (`window.touch()`), else [`POINTER`]. A view asks its window for
/// it ([`Window::ladder`](crate::Window::ladder)), which knows its width.
pub const fn ladder(touch: bool) -> Ladder {
    if touch { TOUCH } else { POINTER }
}

pub fn one_line<E: Styled>(element: E, ladder: &Ladder) -> E {
    match ladder.narrow {
        true => element.min_w_0().whitespace_normal(),
        false => element.truncate(),
    }
}

const CAPTION_LINES: usize = 2;

pub fn caption_lines<E: Styled>(words: E, ladder: &Ladder) -> E {
    match ladder.touch & !ladder.narrow {
        true => words.whitespace_normal().line_clamp(CAPTION_LINES),
        false => one_line(words, ladder),
    }
}

pub fn wraps<E: Styled>(row: E, ladder: &Ladder) -> E {
    match ladder.narrow {
        true => row.flex_wrap().gap_y(space::XS),
        false => row,
    }
}

const WORDS_BESIDE: Rems = rem(128.);

pub(crate) const NARROW: Rems = rem(::design::width::PHONE);

pub(crate) const WORDS_YIELD: f32 = 1000.;

pub fn beside<E: Styled>(words: E) -> E {
    room(words, WORDS_BESIDE)
}

pub fn room<E: Styled>(element: E, wants: Rems) -> E {
    let mut element = element.flex_1().flex_basis(wants).min_w_0();
    element.style().flex_shrink = Some(WORDS_YIELD);
    element
}

pub fn tall<E: Styled>(element: E, height: Rems, ladder: &Ladder) -> E {
    match ladder.narrow {
        true => element.min_h(height),
        false => element.h(height),
    }
}

/// A [`Sheet`](crate::Sheet) in the view's colours. Under a finger it is
/// the Expo kit's `Sheet` (`Sheet.tsx`): its panel on the window's ground
/// under a `border_strong` hairline, edge to edge, so a row's ground and a
/// hairline reach both sides; what it holds pads itself ([`sheet_head`],
/// [`sheet_row`]). Under a pointer the same content stands in a card, a
/// little lower. `design::sheet("actions", "Message actions", ladder,
/// theme).on_dismiss(..).child(..)`; the host draws the scrim and the
/// handle, docks it or opens it in the middle by the body's width class, and
/// makes it as tall as what it holds unless `.detents(..)` gives it snap
/// points. One in the middle keeps its top as what it holds changes.
pub fn sheet(
    id: impl Into<ElementId>,
    label: impl Into<String>,
    ladder: &Ladder,
    theme: &Theme,
) -> crate::Sheet {
    let sheet = crate::sheet(id, label).bg(theme.background);
    if ladder.touch {
        sheet.border_t_1().border_color(theme.border_strong)
    } else {
        sheet.pt(space::LG).pb(space::XS)
    }
}

pub fn changing_sheet(
    id: impl Into<ElementId>,
    label: impl Into<String>,
    ladder: &Ladder,
    theme: &Theme,
) -> crate::Sheet {
    sheet(id, label, ladder, theme).detents([0.85])
}

const SHEET_ROW_GAP: Rems = rem(14.);

/// What a sheet is about, at its top (the Expo kit's `SheetHead`,
/// `Sheet.tsx:144-152`): 4 over, 12 under, the page's edge in from each side, a
/// hairline under it. The caller adds its lines (who and when in
/// `ladder.secondary`, then the subject in `ladder.body`); a form sheet's
/// head is [`sheet_title`].
pub fn sheet_head(id: impl Into<ElementId>, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_col()
        .pt(space::XXS)
        .pb(space::LG)
        .px(space::BLOCK)
        .border_b_1()
        .border_color(theme.border)
}

/// A form sheet's head (a `SheetHead` holding the form's title,
/// `Agents.tsx:189-193`, `programs.tsx:460-464`): [`sheet_head`] with
/// `title` in `ladder.title` medium, a level-2 heading (`{id}-title`).
pub fn sheet_title(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let id = id.into();
    let title_id = ElementId::Name(format!("{id}-title").into());
    sheet_head(id, theme).child(
        heading(title_id, title, 2, theme)
            .text_type(ladder.title)
            .font_weight(FontWeight::MEDIUM),
    )
}

/// A form sheet's foot (`Agents.tsx:224-232`, `programs.tsx:506-509`):
/// `cancel`, then `verb`, 8 apart: under a finger the verb takes the rest
/// of the row, under a pointer both sit at its right end. The buttons
/// are the caller's as built; Expo's are a quiet Cancel and the primary
/// verb: `design::form_verbs(design::button("add-cancel", "Cancel",
/// &ladder, &theme, cancel).kind(Kind::Quiet), design::button("add",
/// "Add", &ladder, &theme, add).kind(Kind::Primary).busy(adding))`.
pub fn form_verbs<C, V>(cancel: Button<C>, verb: Button<V>) -> Div
where
    C: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    V: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let foot = wraps(div().flex().gap(space::SM), &verb.ladder);
    match verb.ladder.touch {
        true => foot
            .child(cancel)
            .child(div().flex_1().flex().flex_col().child(verb)),
        false => foot.justify_end().child(cancel).child(verb),
    }
}

/// One action of a sheet (the Expo kit's `SheetRow`, `Sheet.tsx:154-175`):
/// [`Ladder::sheet_row`] tall, the whole row the press, `label` in body
/// text taking the slack; [`SheetRow::icon`] leads it, [`SheetRow::hint`]
/// trails it, [`SheetRow::danger`] marks a row that destroys, and
/// [`SheetRow::busy`] shows the in-progress mark while its work runs:
/// `design::sheet_row("delete", "Delete", &ladder, &theme, delete)
/// .icon("trash").danger()`.
pub fn sheet_row<F>(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
    click: F,
) -> SheetRow<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    SheetRow {
        id: id.into(),
        label: label.into(),
        icon: None,
        done: None,
        hint: None,
        about: None,
        picked: None,
        danger: false,
        busy: false,
        named: None,
        ladder: *ladder,
        theme: *theme,
        click,
    }
}

/// A [`sheet_row`] being built.
pub struct SheetRow<F> {
    id: ElementId,
    label: SharedString,
    icon: Option<SharedString>,
    done: Option<(AnswerWords, Option<Answered>)>,
    hint: Option<SharedString>,
    about: Option<SharedString>,
    picked: Option<bool>,
    danger: bool,
    busy: bool,
    named: Option<SharedString>,
    ladder: Ladder,
    theme: Theme,
    click: F,
}

impl<F> SheetRow<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    /// A Lucide glyph before the label (`icons/<name>.svg`), at
    /// [`Ladder::icon_sheet`], muted.
    pub fn icon(mut self, name: impl Into<SharedString>) -> Self {
        self.icon = Some(name.into());
        self
    }
    pub fn done(mut self, said: impl Into<AnswerWords>, answer: Option<Answered>) -> Self {
        self.done = Some((said.into(), answer));
        self
    }
    /// A value at the row's right (`Sheet.tsx:168-172`): caption, muted,
    /// on one line; the label gives way to it.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }
    /// What the label means, under it ([`row_caption`]): the row grows with its lines.
    pub fn about(mut self, about: impl Into<SharedString>) -> Self {
        self.about = Some(about.into());
        self
    }
    /// The row is one choice of a radio group: [`radio`] leads it, filled
    /// when `on`.
    pub fn picked(mut self, on: bool) -> Self {
        self.picked = Some(on);
        self
    }
    /// The row destroys something (Delete, Remove): its glyph and its
    /// label wear the danger tone.
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
    pub fn named(mut self, name: impl Into<SharedString>) -> Self {
        self.named = Some(name.into());
        self
    }
    /// The row's work is under way: the in-progress mark moves beside its
    /// label, it says it is busy and it takes no press until its state
    /// clears.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }
}

impl<F> gpui::prelude::FluentBuilder for SheetRow<F> where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static
{
}

impl<F> IntoElement for SheetRow<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    type Element = Stateful<Div>;
    fn into_element(self) -> Self::Element {
        let (ladder, theme) = (self.ladder, self.theme);
        let (glyph, words) = match self.danger {
            true => (theme.danger, theme.danger),
            false => (theme.muted, theme.foreground),
        };
        let row = div()
            .id(self.id)
            .when(ladder.touch, Stateful::detent)
            .w_full()
            .map(|row| match self.about.is_some() {
                true => row.min_h(ladder.sheet_row).py(space::SM),
                false => tall(row, ladder.sheet_row, &ladder),
            })
            .when(ladder.narrow, Styled::flex_none)
            .flex()
            .items_center()
            .gap(SHEET_ROW_GAP)
            .map(|row| wraps(row, &ladder))
            .px(space::BLOCK)
            .when_some(self.named, |row, name| row.aria_label(name))
            .map(|row| pressed(row, &ladder));
        let row = match self.picked {
            Some(on) => row
                .role(Role::RadioButton)
                .aria_toggled(on.into())
                .child(radio(on, &theme)),
            None => row.role(Role::Button),
        };
        let row = focus_shown(row, &theme, |style| style);
        let row = match self.busy {
            true => row.aria_busy(true).aria_disabled(true),
            false => row.focusable().on_click(self.click),
        };
        let side = ladder.icon_sheet;
        let mark = self.icon.map(|name| match self.done {
            Some((said, answer)) => done_icon(&name, said, answer, side, &theme)
                .text_color(glyph)
                .into_any_element(),
            None => icon(&name, side).text_color(glyph).into_any_element(),
        });
        let label = |words_of: Div| {
            one_line(words_of, &ladder)
                .text_type(ladder.body)
                .text_color(words)
                .child(self.label.clone())
        };
        let said = match self.about {
            None => label(beside(div())),
            Some(about) => row_words(label(div())).child(row_caption(about, &ladder, &theme)),
        };
        row.children(mark)
            .child(said)
            .when(self.busy, |row| {
                row.child(spinner_toned("busy", self.label, words))
            })
            .children(self.hint.map(|hint| {
                let hint_box = match ladder.narrow {
                    true => div().max_w_full(),
                    false => div().flex_none().max_w(relative(0.6)),
                };
                one_line(hint_box, &ladder)
                    .text_type(ladder.secondary)
                    .text_color(theme.muted)
                    .child(hint)
            }))
    }
}

/// A Lucide icon of the set the app bundles (`icons/<name>.svg`), `size`
/// each way, drawn in the text colour it is given or inherits: the caller
/// names the tone (`.text_color(theme.muted)`). It says nothing to a
/// screen reader; the control it sits in is named.
///
/// These are the glyphs the Expo kit's `Icon` draws (`Icon.tsx:7-11`),
/// but not at its line weight: Expo strokes them at 1.75 (`Icon.tsx:10`),
/// the bundled files at 2. The SDK cannot set a stroke (the wire's `Svg`
/// carries a path and a colour). The phone shell is to serve its own
/// files at 1.75 (fidelity F7); until then a touch screen draws 2, and the
/// desktop keeps 2.
///
/// `name` is the icon's Lucide 1.x file name (the app registers gpui-kit's
/// `AllAssets`, Lucide 1.43). An older name is an alias there and has no
/// file: the Expo app's `Trash2` is `trash`, its `AlertCircle` is
/// `circle-alert`.
pub fn icon(name: &str, size: Rems) -> crate::Svg {
    crate::svg()
        .path(format!("icons/{name}.svg"))
        .size(size)
        .flex_none()
}

/// A press target bigger than what it draws (React Native's `hitSlop`):
/// a transparent box over its parent, taking no layout space, that
/// carries the press and the Aria while the parent only draws. `width` x
/// `height` is the parent's box, its border included, and `edge` the
/// width of that border (`px(0.)` for none): an absolute box is placed
/// inside its parent's border, so it reaches past the border too. Under a
/// finger and a pointer alike the box reaches past each edge until it is
/// [`Ladder::hit`] each way; an axis already that long gets no reach. The
/// reach lies over what sits around the
/// parent, so rows keep their spacing, and the focus ring is drawn on the
/// whole box. Where the box reaches past its parent,
/// [`assert_fits`](crate::testing::assert_fits) measures it off the
/// parent's declared height less its border, so the parent declares one;
/// a box that reaches nowhere is measured as any press, off the nearest
/// declared row above it.
pub fn hit(
    id: impl Into<ElementId>,
    width: Rems,
    height: Rems,
    edge: Pixels,
    ladder: &Ladder,
) -> Stateful<Div> {
    let inset = |side: Rems| Rems(0.) - hit_reach(side, ladder) - of_px(edge);
    let (x, y) = (inset(width), inset(height));
    div().id(id).absolute().top(y).bottom(y).left(x).right(x)
}

pub fn hit_reach(side: Rems, ladder: &Ladder) -> Rems {
    Rems(((ladder.hit.0 - side.0) / 2.).max(0.))
}

/// A press in a dense list, which keeps its row's own box under a
/// finger's 44, as the Expo app's dense lists do: a chat message row, a
/// diff line at 20. Every other press is held to [`Ladder::hit`] by the
/// sweep ([`assert_fits`](crate::testing::assert_fits)); this one is let
/// through. It changes nothing drawn and nothing sent to the host, only
/// what the sweep accepts, and it is said where the row is built:
/// `design::dense(div().id(("line", n)).h(px(20.)).role(Role::Button)
/// .on_click(..))`.
pub fn dense(mut element: Stateful<Div>) -> Stateful<Div> {
    element.interactivity().interactions().dense = true;
    element
}

const PRESSED_OPACITY: f32 = 0.6;

pub(crate) fn held_down() -> StyleRefinement {
    StyleRefinement::default().opacity(PRESSED_OPACITY)
}

/// What a press shows: under a finger the control dims while it is held,
/// since a finger has no hover; under a pointer, nothing. A row one picks
/// from dims by itself where it presses (`README.md`, "What is felt"), and
/// most of the kit's own controls add it (not [`tab`] or a touch segment,
/// whose Expo pieces set no pressed look); a caller adds it to what else it
/// makes pressable itself, so only something that presses dims (Expo
/// `Row.tsx:39`):
/// `design::pressed(design::row("ada", &ladder, &theme), &ladder)
/// .role(Role::Button).focusable().on_click(..)`.
pub fn pressed<E: StatefulInteractiveElement>(element: E, ladder: &Ladder) -> E {
    match ladder.touch {
        true => element.active(|_| held_down()),
        false => element,
    }
}

/// [`pressed`], for a row a list holds that is not made of [`row`], [`sidebar_row`], [`sheet_row`] or
/// [`table_row`](blocks::table_row), which tick already: it clicks as it passes under a finger too.
pub fn pressed_row(row: Stateful<Div>, ladder: &Ladder) -> Stateful<Div> {
    pressed(row.when(ladder.touch, Stateful::detent), ladder)
}

/// What a [`field`] holds: a one-line [`Input`](crate::Input) or a
/// many-line [`Textarea`](crate::Textarea). Sealed: what the field does to
/// its control is the field's own.
pub trait FieldControl: control::Control {}

impl FieldControl for crate::Input {}

impl FieldControl for crate::Textarea {}

mod control {
    use super::{of_px, space};
    use crate::prelude::*;

    pub trait Control: Styled + IntoElement {
        /// The value will not do, and `problem` says why: the control is
        /// invalid and the problem its description, so a screen reader
        /// hears what the eye reads (rule 18).
        fn refused(self, problem: SharedString) -> Self;
        /// The words a screen reader reads after the control's name.
        fn described(self, caption: SharedString) -> Self;
        fn takes_nothing(self) -> Self;
        fn name(&self) -> ElementId;
        /// The text's inset inside an edge `thicker` than a hairline: 12
        /// in, less that (`Field.tsx:52`), and for many lines 10 over and
        /// under, less the same (`Field.tsx:79`), so the text stays put.
        fn text_inset(self, thicker: Pixels) -> Self;
    }

    impl Control for crate::Input {
        fn refused(self, problem: SharedString) -> Self {
            self.invalid(gpui::accesskit::Invalid::True)
                .description(problem)
        }
        fn described(self, caption: SharedString) -> Self {
            self.description(caption)
        }
        fn takes_nothing(self) -> Self {
            self.disabled(true)
        }
        fn name(&self) -> ElementId {
            crate::Input::name(self).clone()
        }
        fn text_inset(self, thicker: Pixels) -> Self {
            self.px(space::LG - of_px(thicker))
        }
    }

    impl Control for crate::Textarea {
        fn refused(self, problem: SharedString) -> Self {
            self.invalid(gpui::accesskit::Invalid::True)
                .description(problem)
        }
        fn described(self, caption: SharedString) -> Self {
            self.description(caption)
        }
        fn takes_nothing(self) -> Self {
            self.disabled(true)
        }
        fn name(&self) -> ElementId {
            self.0.name().clone()
        }
        fn text_inset(self, thicker: Pixels) -> Self {
            self.px(space::LG - of_px(thicker))
                .py(space::MD - of_px(thicker))
        }
    }
}

/// A text field in its box (the Expo kit's `Field`, `Field.tsx:22-97`):
/// `control` at least [`Ladder::control`] tall, a `faint` hairline
/// on the window's ground, body text 12 in; the host draws the edge the
/// focused field wears. [`Field::label`] goes over the box,
/// [`Field::caption`] or [`Field::problem`] under it:
/// `design::field(Input::new("name", &form.name, "Agent name"), &ladder,
/// &theme).label("Agent name").when_some(problem, Field::problem)`.
pub fn field<C: FieldControl>(control: C, ladder: &Ladder, theme: &Theme) -> Field<C> {
    Field {
        control,
        label: None,
        caption: None,
        problem: None,
        mono: false,
        small: false,
        shut: false,
        lead: None,
        clear: None,
        ladder: *ladder,
        theme: *theme,
    }
}

/// The box of a [`field`] alone, for a control that shares its row with
/// others (a search over a list, a draft beside its Send): the control
/// itself, to be sized where it stands.
pub fn field_box<C: FieldControl>(control: C, ladder: &Ladder, theme: &Theme) -> C {
    grounded(
        control.text_inset(px(0.)).border_1(),
        ladder.control,
        theme.faint,
        theme,
    )
    .text_type(ladder.body)
}

fn grounded<C: FieldControl>(control: C, height: Rems, edge: Hsla, theme: &Theme) -> C {
    control
        .border_color(edge)
        .min_h(height)
        .bg(theme.background)
        .text_color(theme.foreground)
}

/// A [`field`] being built.
pub struct Field<C> {
    control: C,
    label: Option<SharedString>,
    caption: Option<SharedString>,
    problem: Option<SharedString>,
    mono: bool,
    small: bool,
    shut: bool,
    lead: Option<SharedString>,
    clear: Option<AnyElement>,
    ladder: Ladder,
    theme: Theme,
}

impl Field<crate::Input> {
    pub fn with_clear<F>(mut self, clear: Option<IconButton<F>>) -> Self
    where
        F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    {
        let clear = clear.map(|mut button| {
            button.element = button.element.occlude();
            button
        });
        let place = div()
            .absolute()
            .right_0()
            .top_0()
            .bottom_0()
            .flex()
            .items_center()
            .children(clear);
        self.clear = Some(place.into_any_element());
        self
    }
}

impl<C: FieldControl> Field<C> {
    /// The words over the box, in caption muted, 6 over it
    /// (`Field.tsx:41-45`). They are for the eye: a screen reader reads
    /// the control's own name.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
    /// A rule or a hint under the box, in caption muted, 6 under it
    /// (`Field.tsx:90-93`), and the control's description. A problem
    /// takes its place.
    pub fn caption(mut self, caption: impl Into<SharedString>) -> Self {
        self.caption = Some(caption.into());
        self
    }
    /// What is wrong with the value (`Field.tsx:37-38`, `:86-89`): under
    /// the box in caption danger, and the box's edge 2 thick in danger,
    /// its text kept where it was; the control is invalid and the problem
    /// its description.
    pub fn problem(mut self, problem: impl Into<SharedString>) -> Self {
        self.problem = Some(problem.into());
        self
    }
    /// The text in the data face at `ladder.secondary`
    /// (`Field.tsx:76-77`): a key, an account number.
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }
    /// It takes nothing as the form stands, and keeps its place so that nothing under it moves: the
    /// box is grey and its caption says why. One whose words are out for a moment is
    /// [`Input::disabled`](crate::Input::disabled) instead, and looks as ever.
    pub fn shut(mut self) -> Self {
        self.shut = true;
        self
    }
    /// A Lucide glyph before the text, inside the box (`Field.tsx:58`, a
    /// search field's `Search`): at [`Ladder::icon_row`], muted, 12 in,
    /// the text 8 after it. It sits in the control's own box, so the edge
    /// the host draws on a focused field is the one edge round both.
    pub fn lead(mut self, name: impl Into<SharedString>) -> Self {
        self.lead = Some(name.into());
        self
    }
}

impl<C: FieldControl> gpui::prelude::FluentBuilder for Field<C> {}

impl<C: FieldControl> IntoElement for Field<C> {
    type Element = Div;
    fn into_element(self) -> Div {
        let (ladder, theme) = (self.ladder, self.theme);
        let (thicker, edge) = match (&self.problem, self.shut) {
            (Some(_), _) => (HAIRLINE, theme.danger),
            (None, true) => (px(0.), theme.border),
            (None, false) => (px(0.), theme.faint),
        };
        let ground = match self.shut {
            true => theme.surface_raised,
            false => theme.background,
        };
        let small_under_a_finger = self.small && ladder.touch && self.clear.is_none();
        let (height, words) = match small_under_a_finger {
            true => (rem(::design::height::touch::SMALL), ladder.secondary),
            false => (ladder.control, ladder.body),
        };
        let control = self.control.text_inset(thicker);
        let control = match self.problem {
            Some(_) => control.border_2(),
            None => control.border_1(),
        };
        let control = grounded(control, height, edge, &theme);
        let control = match self.shut {
            true => (control.takes_nothing().bg(ground)).text_color(theme.muted),
            false => control,
        };
        let control = match self.mono {
            true => control
                .font_family(fonts::FAMILY_MONO)
                .text_type(ladder.secondary),
            false => control.text_type(words),
        };
        let inset = space::LG - of_px(thicker);
        let control = match &self.lead {
            Some(_) => control.pl(inset + ladder.icon_row + space::SM),
            None => control,
        };
        let control = match &self.clear {
            Some(_) => control.pr(ladder.hit + space::XXS - of_px(thicker)),
            None => control,
        };
        let line = |words: SharedString, tone: Hsla| {
            div()
                .mt(space::XS)
                .text_type(ladder.secondary)
                .text_color(tone)
                .child(words)
        };
        let (control, under) = match (self.problem, self.caption) {
            (Some(problem), _) => {
                let said = line(problem.clone(), theme.danger)
                    .id(format!("{}-problem", control.name()))
                    .role(Role::Alert)
                    .aria_live(gpui::accesskit::Live::Assertive)
                    .aria_label(problem.clone())
                    .aria_value(problem.clone());
                (control.refused(problem), Some(said.into_any_element()))
            }
            (None, Some(caption)) => (
                control.described(caption.clone()),
                Some(line(caption, theme.muted).into_any_element()),
            ),
            (None, None) => (control, None),
        };
        let lead = self.lead.map(|name| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(space::LG + of_px(HAIRLINE))
                .flex()
                .items_center()
                .child(icon(&name, ladder.icon_row).text_color(theme.muted))
        });
        let boxed = match (lead, self.clear) {
            (None, None) => control.into_any_element(),
            (lead, clear) => div()
                .relative()
                .bg(ground)
                .child(control.bg(Hsla::transparent_black()))
                .children(lead)
                .children(clear)
                .into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .children(self.label.map(|label| {
                div()
                    .mb(space::XS)
                    .text_type(ladder.secondary)
                    .text_color(theme.muted)
                    .child(label)
            }))
            .child(boxed)
            .children(under)
    }
}

const LEAD: Rems = rem(24.);

/// The column a [`row`] leads with (the Expo kit's `Row` `lead`): 24 wide,
/// its child centred in it: an icon at [`Ladder::icon_row`], an avatar.
pub fn lead(child: impl IntoElement) -> Div {
    div()
        .w(LEAD)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .child(child)
}

/// A list row (the Expo kit's `Row`, `Row.tsx:32-56`): at least
/// [`Ladder::row`] tall, 16 in from each side, 12 between its parts, 6
/// over and under, a hairline under it. The caller adds a [`lead`], the
/// title in `ladder.body` (with a caption under it in `ladder.secondary`,
/// and the row then `.min_h(ladder.row_tall)`) and what trails it. A row
/// that presses is the press whole: the caller adds its role and click,
/// and it dims while held; a row that does not press does not dim
/// (`Row.tsx:39`).
pub fn row(id: impl Into<ElementId>, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    row_box(ladder)
        .border_color(theme.border)
        .id(id)
        .when(ladder.touch, Stateful::detent)
        .motion(ripples(theme.accent, changes()))
}

fn row_box(ladder: &Ladder) -> Div {
    div()
        .w_full()
        .min_h(ladder.row)
        .flex()
        .items_center()
        .gap(space::LG)
        .map(|row| wraps(row, ladder))
        .when(ladder.touch | ladder.narrow, Styled::flex_none)
        .py(space::XS)
        .px(space::BLOCK)
        .border_b_1()
}

const TITLE_GAP: Rems = rem(1.);

/// A [`row`]'s words (the Expo kit's `Row`, `Row.tsx:58-73`): a column
/// taking the row's slack, `title` on top (a [`row_title`]) and, 1 under
/// it, a caption the caller adds as a child (a [`row_caption`]). A row
/// with a caption is [`Ladder::row_tall`] (`Row.tsx:44`):
/// `design::row("ada", &ladder, &theme).min_h(ladder.row_tall)
/// .child(design::row_words(design::row_title("Ada", &ladder, &theme))
/// .child(design::row_caption("#42", &ladder, &theme)))
/// .child(design::chevron(&ladder, &theme))`.
pub fn row_words(title: impl IntoElement) -> Div {
    beside(div()).flex().flex_col().gap(TITLE_GAP).child(title)
}

/// A row's title (`Row.tsx:59-62`): [`one_line`] of `ladder.body` in the
/// foreground. A muted title (an archived room) recolours it; one in the
/// data face is `.font_family(fonts::FAMILY_MONO).text_type(ladder.secondary)`.
pub fn row_title(text: impl Into<SharedString>, ladder: &Ladder, theme: &Theme) -> Div {
    one_line(div(), ladder)
        .text_type(ladder.body)
        .text_color(theme.foreground)
        .child(text.into())
}

/// A row's caption under its title (`Row.tsx:66-69`): [`caption_lines`] of
/// `ladder.secondary`, muted.
pub fn row_caption(text: impl Into<SharedString>, ladder: &Ladder, theme: &Theme) -> Div {
    caption_lines(div(), ladder)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(text.into())
}

/// The chevron at a row's end, for a row that opens a page
/// (`Row.tsx:75`): Lucide `chevron-right` at [`Ladder::icon_row`], faint.
pub fn chevron(ladder: &Ladder, theme: &Theme) -> crate::Svg {
    icon("chevron-right", ladder.icon_row).text_color(theme.faint)
}

pub fn back_to(
    id: impl Into<ElementId>,
    place: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
    back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let theme = *theme;
    div()
        .id(id)
        .min_h(ladder.hit)
        .flex()
        .items_center()
        .gap(space::XXS)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .hover(move |style| style.text_color(theme.foreground))
        .role(Role::Button)
        .focusable()
        .on_click(back)
        .child(icon("chevron-left", ladder.icon_row))
        .child(place.into())
}

pub fn sidebar_row(
    id: impl Into<ElementId>,
    raised: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let fill = match raised {
        true => theme.sidebar_raised,
        false => theme.sidebar,
    };
    let hovered = theme.sidebar_raised;
    sidebar_line(id, ladder, theme)
        .when(ladder.touch, Stateful::detent)
        .bg(fill)
        .hover(move |style| style.bg(hovered))
}

/// A line of the sidebar that only says something: it takes no press, so no ground comes under a
/// pointer and a finger feels nothing as it passes.
pub fn sidebar_line(id: impl Into<ElementId>, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .w_full()
        .items_center()
        .gap(space::SM)
        .map(|row| wraps(row, ladder))
        .when(ladder.narrow, Styled::flex_none)
        .min_h(ladder.row)
        .px(space::SM)
        .bg(theme.sidebar)
}

pub fn sidebar_lead(icon: crate::Svg, strong: bool, theme: &Theme) -> Div {
    let tint = match strong {
        true => theme.sidebar_muted,
        false => theme.faint,
    };
    lead(icon.text_color(tint))
}

pub fn sidebar_title(
    words: impl Into<SharedString>,
    strong: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let tint = match strong {
        true => theme.sidebar_foreground,
        false => theme.sidebar_muted,
    };
    one_line(div(), ladder)
        .text_type(text::BODY)
        .text_color(tint)
        .when(strong, |title| title.font_weight(theme.strong))
        .child(words.into())
}

pub fn sidebar_caption(words: impl Into<SharedString>, ladder: &Ladder, theme: &Theme) -> Div {
    one_line(div(), ladder)
        .text_type(text::SECONDARY)
        .text_color(theme.sidebar_muted)
        .child(words.into())
}

pub fn sidebar_mark(
    id: impl Into<ElementId>,
    count: Option<String>,
    theme: &Theme,
) -> Stateful<Div> {
    let mark = div().id(id);
    match count {
        Some(count) => mark
            .text_type(text::SECONDARY)
            .text_color(theme.sidebar_muted)
            .child(count),
        None => mark.size(parts::DOT).rounded_full().bg(theme.accent),
    }
}

pub fn sidebar_folder(
    id: impl Into<ElementId>,
    raised: bool,
    depth: usize,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    sidebar_row(id, raised, ladder, theme).pl(sidebar_indent(depth))
}

pub fn sidebar_folder_name(
    name: impl Into<SharedString>,
    lit: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let tint = match lit {
        true => theme.sidebar_foreground,
        false => theme.sidebar_muted,
    };
    one_line(beside(div()), ladder)
        .text_type(text::SECONDARY)
        .font_weight(FontWeight::MEDIUM)
        .text_color(tint)
        .child(name.into())
}

pub fn sidebar_fold(
    id: impl Into<ElementId>,
    unfolded: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .min_w(ladder.hit)
        .min_h(ladder.hit)
        .flex()
        .items_center()
        .justify_center()
        .child(fold_mark(unfolded, ladder.icon_row).text_color(theme.faint))
}

pub fn sidebar_indent(depth: usize) -> Rems {
    space::SM * (depth + 1) as f32
}

pub fn sidebar_gaps(lines: impl IntoIterator<Item = (usize, bool)>) -> Vec<bool> {
    let mut after_a_group = false;
    lines
        .into_iter()
        .map(|(depth, opens_a_group)| {
            let nested = depth > 0;
            if nested {
                return false;
            }
            let gap = opens_a_group | after_a_group;
            after_a_group = opens_a_group;
            gap
        })
        .collect()
}

pub fn sidebar_gap<E: Styled>(row: E, gap: bool) -> E {
    match gap {
        true => row.mt(space::SM),
        false => row,
    }
}

const SECTION_HEAD: Rems = rem(40.);

/// A list's section head (the Expo kit's `SectionHead`, `Row.tsx:80-107`):
/// at least 40 tall, 12 over and 4 under, 16 in; `label` in caption
/// medium and muted. What the caller adds sits after it at the right, in
/// the head's caption muted, as Expo's one `right` does: a count, or
/// "3 · newest first". The heading is heard as `label` alone, and what the
/// caller adds after it:
/// `design::section_head("keys", "Keys", &ladder, &theme)
/// .child(count.to_string())`. Under a finger the label takes the slack
/// and what follows sits 8 after it, neither pressed narrower than its
/// longest word; under a pointer the two sit at the head's ends, as the
/// desktop has always drawn them.
pub fn section_head(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let head = div().id(id).min_h(SECTION_HEAD).flex().items_center();
    let head = head.when(ladder.narrow, Styled::flex_none);
    let name: SharedString = label.into();
    let label = div().font_weight(FontWeight::MEDIUM).child(name.clone());
    let (head, label) = match ladder.touch {
        true => (head.gap(space::SM), label.flex_auto()),
        false => (head.justify_between(), label),
    };
    wraps(head, ladder)
        .pt(space::LG)
        .pb(space::XXS)
        .px(space::BLOCK)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .role(Role::Heading)
        .aria_level(2)
        .aria_label(name)
        .child(label)
}

const EMPTY_Y: Rems = rem(40.);

const EMPTY_X: Rems = rem(32.);

const EMPTY_DETAIL: Rems = rem(280.);

/// Nothing to show yet: what is missing, then what would fill it. Under a
/// finger it is the Expo kit's `EmptyState` (`States.tsx:11-37`): centred,
/// 40 over and under, 32 in, 8 apart, the Lucide `glyph` at 28 in faint,
/// the title in `ladder.body` medium, the detail in `ladder.secondary`
/// muted at most 280 wide. Its one action, a small button, is the caller's
/// child, 8 further down (`States.tsx:34`):
/// `.child(div().mt(space::SM).child(design::button(..).small()))`.
/// Under a pointer it is the title and the detail alone, at the start.
pub fn empty_state(
    id: impl Into<ElementId>,
    glyph: &str,
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let picture = ladder.touch.then(|| {
        let side = rem(::design::height::touch::ICON_EMPTY);
        icon(glyph, side).text_color(theme.faint).into_any_element()
    });
    nothing_under(
        id.into(),
        picture,
        [title.into(), detail.into()],
        ladder,
        theme,
    )
}

/// `empty_state` with a small scene (`scene-view`'s) over its words, under a finger and a pointer
/// alike, for a screen a person meets empty.
pub fn empty_scene(
    id: impl Into<ElementId>,
    scene: Div,
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let words = [title.into(), detail.into()];
    let under = |scene: Div| {
        let scene = Some(scene.into_any_element());
        nothing_under(id.into(), scene, words, ladder, theme)
    };
    match ladder.touch {
        true => under(scene).flex_1(),
        false => under(scene.mb(space::XXS)),
    }
}

fn nothing_under(
    id: ElementId,
    picture: Option<AnyElement>,
    [title, detail]: [SharedString; 2],
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let screen = div()
        .id(id)
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .children(picture);
    let title = div()
        .font_weight(FontWeight::MEDIUM)
        .text_center()
        .child(title);
    let detail = div()
        .max_w(EMPTY_DETAIL)
        .text_color(theme.muted)
        .text_center()
        .child(detail);
    match ladder.touch {
        true => screen
            .gap(space::SM)
            .py(EMPTY_Y)
            .px(EMPTY_X)
            .child(title.text_type(ladder.body).text_color(theme.foreground))
            .child(detail.text_type(ladder.secondary)),
        false => screen
            .size_full()
            .gap(space::XXS)
            .p(space::XL)
            .child(title.text_type(text::BODY))
            .child(detail.text_type(text::SECONDARY)),
    }
}

/// A read that failed, said where its wait stood: the failed mark, the
/// sentence and the way to try again, on one line. It fades in as it
/// comes, so a read tried again and refused the same way is seen to have
/// been tried. While it is tried, a view whose refusal has other things
/// under it draws [`refused_again`] in its place, and nothing there moves.
/// The screen is `{name}-refused`, its control `{name}-retry`; under a finger
/// it is the Expo kit's danger `Notice` (`Notice.tsx:70-77`).
pub fn refused(
    name: &str,
    sentence: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
    retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let again = try_again(name, ladder, theme)
        .focusable()
        .on_click(retry)
        .consumes_click()
        .child(TRY_AGAIN);
    refusal(name, sentence.into(), again, ladder, theme)
}

/// What [`refused`] drew, while what was refused is read again because the
/// reader asked: the sentence stands as it stood, and the circle turns where
/// "Try again" was pressed. `Reread::unread` holds the refusal meanwhile.
pub fn refused_again(
    name: &str,
    sentence: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let side = rem(::design::height::ICON);
    let circle = div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(progress::turning("trying", side, theme.muted));
    let again = try_again(name, ladder, theme)
        .relative()
        .aria_label(TRY_AGAIN)
        .aria_busy(true)
        .aria_disabled(true)
        .child(div().invisible().child(TRY_AGAIN))
        .child(circle);
    refusal(name, sentence.into(), again, ladder, theme)
}

fn try_again(name: &str, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let again = div()
        .id(ElementId::Name(format!("{name}-retry").into()))
        .flex_none()
        .flex()
        .items_center()
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.foreground)
        .role(Role::Button);
    match ladder.touch {
        true => again
            .h(NOTICE_ACTION + NOTICE_SLOP * 2.)
            .pl(space::SM + NOTICE_SLOP)
            .pr(NOTICE_SLOP)
            .m(-NOTICE_SLOP),
        false => {
            let hover = theme.surface_raised;
            again
                .min_h(ladder.hit)
                .px(space::XS)
                .hover(move |style| style.bg(hover))
        }
    }
}

fn refusal(
    name: &str,
    sentence: SharedString,
    again: Stateful<Div>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let line = div()
        .id(ElementId::Name(format!("{name}-refused").into()))
        .motion(fades_in())
        .flex()
        .items_center()
        .gap(space::SM)
        .text_type(ladder.secondary)
        .text_color(theme.danger)
        .role(Role::Alert)
        .aria_live(gpui::accesskit::Live::Assertive)
        .child(icon(FAILED, rem(::design::height::ICON)).text_color(theme.danger));
    match ladder.touch {
        true => line
            .py(space::MD)
            .px(space::BLOCK)
            .bg(theme.danger_soft)
            .child(div().flex_1().min_w_0().child(sentence)),
        false => line.p(space::MD).child(div().min_w_0().child(sentence)),
    }
    .child(again)
}

pub const TRY_AGAIN: Words = crate::sentences::try_again;

const NOTICE_ACTION: Rems = rem(30.);
const NOTICE_SLOP: Rems = rem(8.);

/// One muted line of status text.
pub fn quiet(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .text_type(text::SECONDARY)
        .text_color(theme.muted)
        .child(text.into())
}

/// A heading: the title size at level 1, the section size under it.
pub fn heading(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    level: usize,
    theme: &Theme,
) -> Stateful<Div> {
    heading_holding(id, text.into(), level, theme)
}

fn heading_holding(
    id: impl Into<ElementId>,
    held: impl IntoElement,
    level: usize,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .text_type(match level {
            1 => text::TITLE,
            _ => text::BODY,
        })
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.foreground)
        .role(Role::Heading)
        .aria_level(level)
        .child(held)
}

/// A run of monospaced text on one line: hashes, keys, code.
pub fn mono(text: impl Into<SharedString>) -> Div {
    div()
        .font_family(fonts::FAMILY_MONO)
        .text_type(text::SECONDARY)
        .whitespace_nowrap()
        .child(text.into())
}

/// A fact's key, a code box's label (the Expo kit's `<Text role="eyebrow"
/// mono tone="muted">`): `words` at [`Ladder::eyebrow`], in the data face,
/// muted, drawn in capitals. Pass the words as written: the host draws
/// them in capitals (Expo's `textTransform: 'uppercase'`) and a screen
/// reader hears them as written, not spelled out. Add
/// `.font_weight(FontWeight::MEDIUM)` where Expo sets it (`Facts.tsx:28`).
pub fn eyebrow(words: impl Into<SharedString>, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .text_type(ladder.secondary)
        .font_family(fonts::FAMILY_MONO)
        .text_color(theme.muted)
        .child(Capitals(words.into()))
}

const INNER_RING: f32 = ::design::focus_mark::CONTROL_RING as f32;

pub(crate) fn focus_ring(color: Hsla) -> StyleRefinement {
    edge_lit(color, INNER_RING)
}

fn field_mark(color: Hsla) -> StyleRefinement {
    edge_lit(color, ::design::focus_mark::FIELD as f32)
}

fn edge_lit(color: Hsla, inside_the_edge: f32) -> StyleRefinement {
    StyleRefinement::default()
        .shadow(vec![ring_shadow(color, inside_the_edge, true)])
        .border_color(color)
}

fn ring_shadow(color: Hsla, spread: f32, inset: bool) -> BoxShadow {
    BoxShadow {
        color,
        offset: gpui::point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(spread),
        inset,
    }
}

/// The focus ring in ink, for an element whose own `focus_visible` would
/// otherwise replace it: `style` is what the element adds to it.
pub fn focus_shown<E: InteractiveElement>(
    element: E,
    theme: &Theme,
    style: impl FnOnce(StyleRefinement) -> StyleRefinement,
) -> E {
    let ring = focus_ring(theme.accent);
    element.focus_visible(|_| {
        use gpui::Refineable;
        let mut shown = style(StyleRefinement::default());
        let mut shadows = ring.box_shadow.clone().unwrap_or_default();
        shadows.extend(shown.box_shadow.take().unwrap_or_default());
        shown.refine(&ring);
        shown.box_shadow = Some(shadows);
        shown
    })
}

/// The focus ring on an ink-filled control (a primary button): the ink's
/// foreground, since ink on ink shows nothing.
pub fn focus_shown_on_ink<E: InteractiveElement>(element: E, theme: &Theme) -> E {
    element.focus_visible(|_| focus_ring(theme.primary_foreground))
}

pub fn field_focus_within<E: InteractiveElement>(
    element: E,
    theme: &Theme,
    style: impl FnOnce(StyleRefinement) -> StyleRefinement,
) -> E {
    let mark = field_mark(theme.accent);
    element.tab_stop(false).focus_within(move |_| style(mark))
}

/// What a [`Button`] is among its neighbours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// what a screen offers: the window's ground in a hairline box
    #[default]
    Outline,
    /// the one action a screen leads with: the primary fill
    Primary,
    /// a choice among many: no fill, muted text
    Quiet,
    /// an action that destroys: the danger tone on its soft fill
    Danger,
}

/// A button. Disabled keeps it visible, drops the click and says so.
/// Busy is an op in flight: the click is dropped and a screen reader hears
/// it is busy. Selected is the chosen one: fg text on the window and an fg
/// edge. A button told whether it is selected or checked is a toggle, pressed
/// or not; one never told is a plain button.
#[derive(IntoElement)]
pub struct Button<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    id: ElementId,
    label: SharedString,
    named: Option<SharedString>,
    icon: Option<SharedString>,
    ladder: Ladder,
    theme: Theme,
    enabled: bool,
    kind: Kind,
    selected: Option<bool>,
    checked: Option<bool>,
    item: Option<bool>,
    lit: bool,
    small: bool,
    flush: bool,
    wraps: bool,
    busy: bool,
    result: Option<(AnswerWords, Option<Answered>)>,
    turns: Vec<&'static str>,
    opens: Option<Opens>,
    leads: Option<SharedString>,
    click: F,
}

/// Whether what a [`Button`] opens is open, and the mark that says it, where its label does not.
type Opens = (bool, Option<fn(bool, Rems) -> Stateful<Div>>);

pub fn button<F>(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
    click: F,
) -> Button<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    Button {
        id: id.into(),
        label: label.into(),
        named: None,
        icon: None,
        ladder: *ladder,
        theme: *theme,
        enabled: true,
        kind: Kind::Outline,
        selected: None,
        checked: None,
        item: None,
        lit: false,
        small: false,
        flush: false,
        wraps: false,
        busy: false,
        result: None,
        turns: Vec::new(),
        opens: None,
        leads: None,
        click,
    }
}

type OpenClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A button that opens what stands at `link` in the app.
pub fn open_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    link: String,
    ladder: &Ladder,
    theme: &Theme,
) -> Button<OpenClick> {
    let address = link.clone();
    let open: OpenClick = Box::new(move |_, _, cx| cx.host().open_link(&link));
    button(id, label, ladder, theme, open).leads_to(Some(address))
}

impl<F> Button<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }
    pub fn checked(mut self, on: bool) -> Self {
        self.checked = Some(on);
        self
    }
    /// The button as an [`item`] of a composite: it leaves the Tab order
    /// and claims the active descendant when `active`.
    pub fn item(mut self, active: bool) -> Self {
        self.item = Some(active);
        self
    }
    pub fn lit(mut self, lit: bool) -> Self {
        self.lit = lit;
        self
    }
    /// The small button (`Button.tsx:16`): under a finger 36 tall
    /// (`theme.ts:76`), 12 in, the label in [`Ladder::secondary`], and at
    /// least [`Ladder::hit`] wide. It still presses at [`Ladder::hit`]
    /// tall, which is our rule: Expo's small button sets no `hitSlop`, so
    /// its press is the 36. A pointer has one button size, so under a
    /// pointer it changes nothing.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }
    /// A mark before the label, as a [`SheetRow::icon`] leads its row.
    pub fn icon(mut self, name: impl Into<SharedString>) -> Self {
        self.icon = Some(name.into());
        self
    }
    /// A quiet button under a column of text: its label starts where the
    /// text does, its press still as wide as its box.
    pub fn flush(mut self) -> Self {
        self.flush = true;
        self
    }
    /// A label that is a sentence: it stands on as many lines as the button's room gives it.
    pub fn wraps(mut self) -> Self {
        self.wraps = true;
        self
    }
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }
    pub fn turns(mut self, words: impl Into<Vec<&'static str>>) -> Self {
        self.turns = words.into();
        self
    }
    pub fn named(mut self, name: impl Into<SharedString>) -> Self {
        self.named = Some(name.into());
        self
    }
    /// The button shows and puts away what stands under it: after its label the chevron that
    /// turns, and `aria_expanded`.
    pub fn folds(mut self, open: bool) -> Self {
        self.opens = Some((open, Some(fold_mark)));
        self
    }
    /// The button shows more of what it stands under, and less again, and its label says which:
    /// `aria_expanded` alone, by which the app shows what comes to its foot, also where the line read
    /// last goes out of sight for it.
    pub fn shows_more(mut self, open: bool) -> Self {
        self.opens = Some((open, None));
        self
    }
    /// The button drops a panel or a menu over the page: [`Self::folds`]'s sign, pointing down.
    pub fn drops(mut self, open: bool) -> Self {
        self.opens = Some((open, Some(drop_mark)));
        self
    }
    /// What a press opens, by its `duck://` address, for a person to carry it from the button as well.
    pub fn leads_to(mut self, address: Option<String>) -> Self {
        self.leads = address.map(SharedString::from);
        self
    }
    pub fn result(mut self, said: impl Into<AnswerWords>, answer: Option<Answered>) -> Self {
        self.result = Some((said.into(), answer));
        self
    }

    fn words(&self) -> AnyElement {
        if let Some((said, answer)) = &self.result {
            return done_words(&self.label, said.clone(), *answer, &self.theme).into_any_element();
        }
        match self.turn() {
            Some(at) => {
                let stem = stem(self.turns.iter().copied());
                morphed(&self.turns, at, stem, self.label_type().size).into_any_element()
            }
            None if self.wraps => div()
                .min_w_0()
                .when(!self.flush, Styled::text_center)
                .child(self.label.clone())
                .into_any_element(),
            None => self.label.clone().into_any_element(),
        }
    }

    fn toggled(&self) -> Option<bool> {
        self.selected.or(self.checked)
    }

    fn check_and_as_much_room_after_the_label(&self) -> [Option<Div>; 2] {
        let side = self.ladder.icon_row;
        let place = |on: bool| {
            let check = on.then(|| icon("check", side));
            div().flex_none().size(side).children(check)
        };
        [self.checked, self.checked.and(Some(false))].map(|on| on.map(place))
    }

    fn leading(&self) -> Option<crate::Svg> {
        let side = self.ladder.icon_row;
        self.icon.as_ref().map(|name| icon(name, side))
    }

    fn label_type(&self) -> Type {
        match self.ladder.touch && self.small {
            true => self.ladder.secondary,
            false => self.ladder.label,
        }
    }

    fn turn(&self) -> Option<usize> {
        let label = self.label.as_ref();
        self.turns.iter().position(|word| *word == label)
    }

    fn answered(&self, bordered: bool) -> Option<Stateful<Div>> {
        let (_, answer) = self.result.as_ref()?;
        let over = match bordered {
            true => -HAIRLINE,
            false => px(0.),
        };
        Some(done_ground((*answer)?, &self.theme).inset(over))
    }

    fn name(&self) -> Option<SharedString> {
        let drawn_in_parts = self.result.is_some() || self.turn().is_some();
        let under_the_mark = self.busy;
        let label = (drawn_in_parts | under_the_mark).then(|| self.label.clone());
        self.named.clone().or(label)
    }
}

impl<F> RenderOnce for Button<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let root = window.rem_size();
        match self.ladder.touch {
            true => self.touched(root),
            false => self.pointed(root).into_any_element(),
        }
    }
}

const GIVES: Pixels = px(2.5);

const GIVES_TO_A_FINGER: Pixels = px(4.);

const RING: Pixels = px(::design::focus_mark::CONTROL_RING as f32);

/// The box a [`Button`] is drawn on, which gives under a press while the button's bounds stay.
#[derive(Clone, Copy, Default)]
struct Plate {
    ground: Option<Hsla>,
    edge: Option<Hsla>,
    hovered: Option<Hsla>,
    held: Option<Hsla>,
}

impl Plate {
    fn drawn(self, bordered: bool, live: bool, ladder: &Ladder) -> Option<Stateful<Div>> {
        let bare = self.ground.is_none() && self.edge.is_none();
        if bare {
            return None;
        }
        let over = match bordered {
            true => -HAIRLINE,
            false => px(0.),
        };
        let by = match ladder.touch {
            true => GIVES_TO_A_FINGER,
            false => GIVES,
        };
        let plate = div()
            .id("plate")
            .absolute()
            .inset(over)
            .motion(gives())
            .when_some(self.ground, |plate, ground| plate.bg(ground))
            .when_some(self.edge, |plate, edge| plate.border_1().border_color(edge));
        if !live {
            return Some(plate);
        }
        let plate = plate.when_some(self.hovered, |plate, hovered| {
            plate.hover(move |style| style.bg(hovered))
        });
        Some(plate.active(move |style| {
            let style = style.inset(over + by);
            match self.held {
                Some(held) => style.bg(held),
                None => style,
            }
        }))
    }
}

impl<F> Button<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    fn pointed(self, root: Pixels) -> Stateful<Div> {
        let theme = self.theme;
        let selected = self.selected == Some(true);
        let toggled = self.toggled();
        let enabled = self.enabled && !self.busy;
        let named = self.name();
        let leading = self.leading();
        let [check, as_much_room] = self.check_and_as_much_room_after_the_label();
        let turns = self.turn().is_some();
        let mark = match self.kind {
            Kind::Primary => theme.primary_foreground,
            _ => theme.muted,
        };
        let (words, waits) = with_busy_mark(self.words(), self.busy, turns, &self.label, mark);
        let clear = Hsla::transparent_black();
        let bordered = self.kind != Kind::Primary;
        let answered = self.answered(bordered);
        let (plate, tone) = match (self.kind, selected) {
            (Kind::Primary, _) if !enabled => (
                Plate {
                    ground: Some(theme.faint),
                    ..Default::default()
                },
                theme.primary_foreground,
            ),
            (Kind::Primary, _) => (
                Plate {
                    ground: Some(theme.primary),
                    ..Default::default()
                },
                theme.primary_foreground,
            ),
            (_, true) => (
                Plate {
                    ground: Some(theme.background),
                    edge: Some(theme.foreground),
                    ..Default::default()
                },
                theme.foreground,
            ),
            (Kind::Quiet, false) => (Plate::default(), theme.muted),
            (Kind::Outline, false) => (
                Plate {
                    ground: Some(theme.background),
                    edge: Some(theme.border_strong),
                    hovered: Some(theme.surface),
                    held: Some(theme.surface_raised),
                },
                theme.foreground,
            ),
            (Kind::Danger, false) => (
                Plate {
                    ground: Some(theme.danger_soft),
                    ..Default::default()
                },
                theme.danger,
            ),
        };
        let ringed = (plate.ground.is_some()).then(|| match (self.kind, bordered) {
            (_, false) => (theme.primary_foreground, RING),
            (_, true) => (theme.accent, RING - HAIRLINE),
        });
        let (across, over) = (space::SM, space::XXS);
        let mut element = div()
            .id(self.id)
            .when_some(self.leads, |element, address| element.resource(address))
            .when_some(named, |element, named| element.aria_label(named))
            .relative()
            .px(across)
            .when(self.flush, |element| {
                element.ml(-(across + of_px(HAIRLINE)))
            })
            .py(over)
            .min_h(self.ladder.hit)
            .flex()
            .items_center()
            .when(!self.flush, Styled::justify_center)
            .gap(space::SM)
            .text_type(self.ladder.label)
            .text_color(tone)
            .when(bordered, |element| element.border_1().border_color(clear))
            .role(Role::Button)
            .children(plate.drawn(bordered, enabled, &self.ladder))
            .children(answered)
            .children(check)
            .children(leading)
            .child(words)
            .children(as_much_room)
            .when_some(self.opens, |element, (open, mark)| {
                element
                    .aria_expanded(open)
                    .children(mark.map(|mark| mark(open, self.ladder.icon_row)))
            })
            .children(waits);
        if let Some(on) = toggled {
            element = element.aria_toggled(on.into());
        }
        if selected {
            element = element.font_weight(FontWeight::MEDIUM);
        }
        element = match ringed {
            Some((color, more)) => element.focus_visible(move |style| {
                ring_edge(style, color)
                    .px(across.to_pixels(root) - more)
                    .py(over.to_pixels(root) - more)
            }),
            None => focus_shown(element, &theme, |style| style),
        };
        if self.lit {
            element = match ringed {
                Some((color, more)) => ring_edge(element, color)
                    .px(across.to_pixels(root) - more)
                    .py(over.to_pixels(root) - more),
                None => element
                    .shadow(vec![ring_shadow(theme.accent, INNER_RING, true)])
                    .border_color(theme.accent),
            };
        }
        if !enabled {
            let element = match self.kind {
                Kind::Primary => element,
                _ => element.text_color(theme.muted),
            };
            return takes_no_press(element, self.item).aria_busy(self.busy);
        }
        let quiet = self.kind == Kind::Quiet && !selected;
        let element = element.when(quiet, |element| {
            element.hover(move |style| style.text_color(theme.foreground))
        });
        takes_press(element, self.item, self.click)
    }
}

fn ring_edge<S: Styled>(styled: S, color: Hsla) -> S {
    styled.border(RING).border_color(color)
}

impl<F> Button<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    fn touched(self, root: Pixels) -> AnyElement {
        let named = self.name();
        let leading = self.leading();
        let morphs = self.turn().is_some();
        let toggled = self.toggled();
        let (says, answered) = (self.words(), self.answered(true));
        let [check, as_much_room] = self.check_and_as_much_room_after_the_label();
        let Self {
            id,
            label,
            ladder,
            theme,
            enabled,
            kind,
            selected,
            item,
            lit,
            small,
            flush,
            busy,
            opens,
            click,
            ..
        } = self;
        let chosen = selected == Some(true);
        let clear = Hsla::transparent_black();
        let (ground, edge, tone) = match (kind, enabled, chosen) {
            (Kind::Primary, false, _) => (Some(theme.surface_raised), None, theme.faint),
            (Kind::Quiet, false, false) => (None, None, theme.faint),
            (_, false, _) => (None, Some(theme.border), theme.faint),
            (Kind::Primary, true, _) => (Some(theme.primary), None, theme.primary_foreground),
            (_, true, true) => (None, Some(theme.foreground), theme.foreground),
            (Kind::Quiet, true, false) => (None, None, theme.muted),
            (Kind::Danger, true, false) => (Some(theme.danger_soft), None, theme.danger),
            (Kind::Outline, true, false) => (None, Some(theme.border_strong), theme.foreground),
        };
        let (says, waits) = with_busy_mark(says, busy, morphs, &label, tone);
        let plate = Plate {
            ground,
            edge,
            ..Default::default()
        };
        let (height, inset, words) = match small {
            true => (
                rem(::design::height::touch::SMALL),
                space::LG,
                ladder.secondary,
            ),
            false => (ladder.control, space::BLOCK, ladder.label),
        };
        let live = enabled && !busy;
        let ring = match kind {
            Kind::Primary => theme.primary_foreground,
            _ => theme.accent,
        };
        let ringed = inset.to_pixels(root) - (RING - HAIRLINE);
        let face = div()
            .relative()
            .map(|face| match small {
                true => tall(face, height, &ladder),
                false => face.min_h(height),
            })
            .px(inset)
            .flex()
            .items_center()
            .when(!flush, Styled::justify_center)
            .gap(space::SM)
            .border_1()
            .border_color(clear)
            .text_color(tone)
            .text_type(words)
            .when(kind != Kind::Quiet || chosen, |button| {
                button.font_weight(FontWeight::MEDIUM)
            })
            .children(plate.drawn(true, live, &ladder))
            .children(answered)
            .children(check)
            .children(leading)
            .child(says)
            .children(as_much_room)
            .children(opens.and_then(|(open, mark)| Some(mark?(open, ladder.icon_row))))
            .children(waits)
            .when(lit, |face| ring_edge(face, ring).px(ringed));
        let press = ButtonPress {
            toggled,
            enabled,
            busy,
            item,
            open: opens.map(|(open, _)| open),
            named,
        };
        if !small {
            let face = face
                .id(id)
                .when(flush, |face| face.ml(-(inset + of_px(HAIRLINE))));
            let plated = ground.is_some() || edge.is_some();
            let face = match plated {
                true => face.focus_visible(move |style| ring_edge(style, ring).px(ringed)),
                false => focus_shown(face, &theme, |style| style),
            };
            let face = match live {
                true => pressed(face, &ladder),
                false => face,
            };
            return press.takes(face, click).into_any_element();
        }
        let reach = (ladder.hit - height) / 2.;
        let press_box = div()
            .id(id)
            .map(|press| tall(press, ladder.hit, &ladder))
            .when(flush, |press| press.ml(-(inset + of_px(HAIRLINE))))
            .my(-reach)
            .flex()
            .flex_col()
            .justify_center();
        let press_box = focus_shown(press_box, &theme, |style| style);
        let press_box = match live {
            true => pressed(press_box, &ladder),
            false => press_box,
        };
        press
            .takes(press_box, click)
            .child(face.min_w(ladder.hit))
            .into_any_element()
    }
}

struct ButtonPress {
    named: Option<SharedString>,
    toggled: Option<bool>,
    enabled: bool,
    busy: bool,
    item: Option<bool>,
    open: Option<bool>,
}

impl ButtonPress {
    fn takes(
        self,
        element: Stateful<Div>,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        let element = element
            .role(Role::Button)
            .when_some(self.named, |element, named| element.aria_label(named))
            .when_some(self.open, |element, open| element.aria_expanded(open))
            .when_some(self.toggled, |element, on| element.aria_toggled(on.into()));
        match (self.enabled, self.busy) {
            (true, false) => takes_press(element, self.item, click),
            (_, busy) => {
                takes_no_press(element, self.item).when(busy, |element| element.aria_busy(true))
            }
        }
    }
}

fn takes_no_press(element: Stateful<Div>, item_of: Option<bool>) -> Stateful<Div> {
    let element = element.aria_disabled(true);
    match item_of {
        Some(active) => item(element, Role::Button, active),
        None => element,
    }
}

fn takes_press(
    element: Stateful<Div>,
    item_of: Option<bool>,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let element = element.on_click(click).consumes_click();
    match item_of {
        Some(active) => item(element, Role::Button, active),
        None => element.focusable(),
    }
}

/// A control drawn as a glyph alone (the Expo kit's `Hit`,
/// `Button.tsx:83-128`): an [`icon`] at [`Ladder::icon`], a cross, a plus.
/// `name` is what it does, in words, since the glyph says nothing to a
/// screen reader. Under a pointer the box is no smaller than
/// [`Ladder::hit`] each way and the glyph is muted until the pointer is on
/// it; under a finger the box is [`Ladder::hit`] each way exactly
/// (`Button.tsx:116-117`), the glyph in the foreground (`Button.tsx:89`),
/// and a press dims it. A caller may recolour the glyph (`.text_color(..)`).
pub fn icon_button<F>(
    id: impl Into<ElementId>,
    glyph: impl IntoElement,
    name: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
    click: F,
) -> IconButton<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let theme = *theme;
    let element = div().id(id).flex().items_center().justify_center();
    let element = match ladder.touch {
        true => element.size(ladder.hit).flex_none(),
        false => element.min_w(ladder.hit).min_h(ladder.hit).px(space::XXS),
    };
    let tone = resting_tone(ladder, &theme);
    let element = element.text_color(tone);
    let name = name.into();
    IconButton {
        element: element.role(Role::Button).aria_label(name.clone()),
        name,
        glyph: glyph.into_any_element(),
        ladder: *ladder,
        theme,
        filled: None,
        enabled: true,
        busy: None,
        busy_and_pressable: false,
        toggled: None,
        opened: None,
        item: None,
        click,
    }
}

fn resting_tone(ladder: &Ladder, theme: &Theme) -> Hsla {
    match ladder.touch {
        true => theme.foreground,
        false => theme.muted,
    }
}

pub const SENDS: &str = "arrow-up";

/// An [`icon_button`] being built.
#[derive(IntoElement)]
pub struct IconButton<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    element: Stateful<Div>,
    name: SharedString,
    glyph: AnyElement,
    ladder: Ladder,
    theme: Theme,
    filled: Option<Woken>,
    enabled: bool,
    busy: Option<bool>,
    busy_and_pressable: bool,
    toggled: Option<bool>,
    opened: Option<bool>,
    item: Option<bool>,
    click: F,
}

impl<F> IconButton<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    pub fn filled(mut self, filled: Woken) -> Self {
        self.filled = Some(filled);
        self
    }
    pub fn told_on_hover(mut self) -> Self {
        let tip = tip(self.name.clone(), self.theme);
        self.element = self.element.tooltip(tip);
        self
    }
    /// `false` keeps it visible and unpressable, and says so: the glyph's
    /// colour goes faint, the Expo `Hit`'s disabled icon (`Button.tsx:125`).
    /// A glyph drawn in its own colours (a colour emoji) does not change,
    /// as the `Hit` draws such children as they are.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    /// What a press began is under way: the in-progress mark stands over the glyph, which waits
    /// unseen, and the button says it is busy and takes no press, as [`Button::busy`].
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = Some(busy);
        self
    }
    pub(super) fn busy_and_pressable(mut self, busy: bool) -> Self {
        self.busy_and_pressable = busy;
        self
    }
    /// Says it is on or off and draws nothing for it: a toggle to a
    /// screen reader (`aria_toggled`, as chat's reaction chip says
    /// `accessibilityState.selected`, `MessageRow.tsx:173`). The look of
    /// on is the caller's: a chosen reaction's accent edge and ground,
    /// which ease in as the toggle turns.
    pub fn toggled(mut self, on: bool) -> Self {
        self.toggled = Some(on);
        self
    }
    /// Says whether what it opens is open (`aria_expanded`): a pane it shows and puts away. Getting
    /// around is not felt, where a [`toggled`](Self::toggled) button is.
    pub fn opened(mut self, open: bool) -> Self {
        self.opened = Some(open);
        self
    }
    /// The menu's mark stays lit until the menu closes.
    pub fn drops(mut self, open: bool) -> Self {
        self.element = self
            .element
            .aria_has_popup(crate::accesskit::HasPopup::Menu)
            .when(open, |button| {
                button
                    .bg(self.theme.hover)
                    .text_color(self.theme.foreground)
            });
        self.opened(open)
    }
    /// Makes the button an [`item`] of a composite, `active` or not: it
    /// leaves the Tab order and claims the active descendant when
    /// `active`.
    pub fn item(mut self, active: bool) -> Self {
        self.item = Some(active);
        self
    }
}

impl<F> Styled for IconButton<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    fn style(&mut self) -> &mut StyleRefinement {
        self.element.style()
    }
}

impl<F> RenderOnce for IconButton<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let theme = self.theme;
        let is_busy = self.busy == Some(true);
        let mut element = self.element.aria_busy(is_busy | self.busy_and_pressable);
        let glyph = |tone| match self.busy {
            Some(busy) => turns_over(self.glyph, busy, self.ladder.icon, tone),
            None => self.glyph,
        };
        element = match self.filled {
            None => element.child(glyph(theme.muted)),
            Some(woken) => {
                let tone = match (woken, self.enabled) {
                    (Woken::Asleep, false) => theme.faint,
                    (Woken::Asleep, true) => resting_tone(&self.ladder, &theme),
                    (Woken::Dim | Woken::Awake, _) => theme.primary_foreground,
                };
                element
                    .relative()
                    .children(wakes(woken, tone, glyph(tone), &theme))
            }
        };
        if let Some(on) = self.toggled {
            element = element.aria_toggled(on.into()).motion(eases(CHANGE));
        }
        if let Some(open) = self.opened {
            element = element.aria_expanded(open).motion(eases(CHANGE));
        }
        element = match self.filled {
            Some(Woken::Dim | Woken::Awake) => focus_shown_on_ink(element, &theme),
            Some(Woken::Asleep) | None => focus_shown(element, &theme, |style| style),
        };
        if !self.enabled {
            return takes_no_press(element.text_color(theme.faint), self.item);
        }
        if is_busy {
            return takes_no_press(element, self.item);
        }
        if !self.ladder.touch {
            let lit = move |style: StyleRefinement| style.text_color(theme.foreground);
            element = element.hover(lit);
        }
        element = pressed(element, &self.ladder);
        takes_press(element, self.item, self.click)
    }
}

/// `held` stays in the tree while the mark turns over it: the check that answers the press plays only
/// in a [`done_icon`] that stood before it.
fn turns_over(held: AnyElement, busy: bool, side: Rems, tone: Hsla) -> AnyElement {
    let turning = busy.then(|| progress::turning("busy", side, tone).absolute().inset_0());
    let held = div().when(busy, |place| place.invisible()).child(held);
    let over = div().relative().flex_none().child(held).children(turning);
    over.into_any_element()
}

const UNDERLINE: Pixels = px(2.);

const HAIRLINE: Pixels = px(1.);

/// A tab: quiet text, the chosen one fg, medium and underlined, no fill. It
/// may label a glyph. It is an [`item`] of a `TabList` [`composite`], which
/// holds the focus and the arrows: the caller makes it one with
/// [`Items::placed`].
///
/// Under a finger a tab bar is `.h(ladder.strip)` tall, its hairline
/// included ([`strip`] declares it). Under a pointer a tab is at least
/// [`Ladder::hit`] tall, and the caller sizes it to its bar (`h_full`,
/// `flex_1`).
///
/// Under a finger it is an item of the Expo kit's `Strip`
/// (`Choice.tsx:113-145`): drawn in the bar less its hairline
/// (`Choice.tsx:127`), 10 in, `ladder.body` on one line, the chosen one's
/// underline 10 in from each side just above the hairline; no hover, and a
/// press does not dim (`Strip` sets no pressed look). Its own box is the
/// strip's whole [`Ladder::strip`], reaching over the bar's hairline, so
/// the press is a finger tall where Expo's is 43.
///
/// The underline slides from the tab chosen before to the one chosen now.
/// The tabs of one strip say they are one by their ids, which end in each
/// tab's own key after the last `-` or `/` and are alike up to there.
/// A size or text style the caller sets after it replaces the strip's.
pub fn tab(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    ladder: &Ladder,
    theme: &Theme,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let theme = *theme;
    let id = id.into();
    let marks = selected.then(|| {
        slid_marks(&strip_of(&id), move |mark| {
            let mark = mark.h(UNDERLINE).bg(theme.foreground);
            match ladder.touch {
                true => mark.left(space::MD).right(space::MD).bottom(HAIRLINE),
                false => mark.left_0().right_0().bottom(-UNDERLINE),
            }
        })
    });
    let tab = div()
        .id(id)
        .motion(changes())
        .relative()
        .flex()
        .items_center()
        .text_color(if selected {
            theme.foreground
        } else {
            theme.muted
        })
        .when(selected, |tab| tab.font_weight(FontWeight::MEDIUM))
        .role(Role::Tab)
        .aria_selected(selected)
        .on_click(click)
        .consumes_click()
        .children(marks.into_iter().flatten())
        .child(label.into());
    match ladder.touch {
        true => tab
            .h(ladder.strip)
            .pb(HAIRLINE)
            .px(space::MD)
            .text_type(ladder.body)
            .whitespace_nowrap(),
        false => tab
            .px(space::SM)
            .py(space::XXS)
            .min_h(ladder.hit)
            .text_type(ladder.label)
            .border_b_2()
            .border_color(Hsla::transparent_black())
            .hover(move |style| style.text_color(theme.foreground)),
    }
}

/// A bar of [`tab`]s (the Expo kit's `Strip`, `Choice.tsx:113-145`):
/// `bar` is the built `TabList` [`composite`], which holds the focus and
/// the arrows and says whether a move opens a tab or only a press does;
/// each tab is `items.placed(index, tab(..), Role::Tab)`, whose click is
/// `items.click(index)` of the bar's [`Composite::items`]. It is 8 in, a hairline
/// under it, and scrolls sideways. Under a finger it is [`Ladder::strip`]
/// tall, its hairline included, and its tabs span it; under a pointer it
/// grows to hold its tabs above the hairline, since a pointer tab's own
/// bottom edge would cover it:
/// `design::strip(design::composite("pages", Role::TabList, "Pages")
/// .orientation(Orientation::Horizontal).wrap().active(at, count)
/// .on_move(..).build(), &ladder, &theme).children(tabs)`.
pub fn strip(bar: Stateful<Div>, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let bar = match ladder.touch {
        true => bar.h(ladder.strip),
        false => bar.min_h(ladder.strip),
    };
    bar.flex_none()
        .flex()
        .px(space::SM)
        .overflow_x_scroll()
        .border_b_1()
        .border_color(theme.border)
}

/// One Tab stop whose items the arrows pick: a tab list, a radio group, a
/// menu, a list box, a tree, a grid. The composite takes the focus and the
/// keys; the picked item is its active descendant ([`item`]) and is never
/// focusable. [`Composite::build`] gives the element; the caller styles it
/// and adds the items.
pub fn composite(
    id: impl Into<ElementId>,
    role: Role,
    label: impl Into<SharedString>,
) -> Composite {
    Composite {
        element: div().id(id).role(role).aria_label(label),
        items: Vec::new(),
        orientation: Orientation::Vertical,
        columns: None,
        cells: None,
        active: 0,
        count: 0,
        wrap: false,
        scroll: None,
        on_move: None,
        on_hand: None,
        on_move_cell: None,
        on_press: None,
        first: None,
    }
}

type First = Box<dyn Fn(KeyDownEvent, &mut Window, &mut App) -> bool>;
type Picked = std::rc::Rc<dyn Fn(usize, &mut Window, &mut App)>;
type Stepped = std::rc::Rc<dyn Fn(CellStep, &mut Window, &mut App)>;
type Pressing = std::rc::Rc<dyn Fn(&Press, &mut Window, &mut App)>;

/// A key that steps the active row's cell in a grid whose rows have cells
/// ([`Composite::cells`]): ← back, → forward, Home to the first, End to the
/// last. The view keeps the cell, so it lands the step from its own cell
/// within its row ([`CellStep::land`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellStep {
    Back,
    Forward,
    First,
    Last,
}

impl CellStep {
    /// The cell this step lands on from `cell` in a row whose last cell is
    /// `last`.
    pub fn land(self, cell: usize, last: usize) -> usize {
        match self {
            Self::Back => cell.saturating_sub(1).min(last),
            Self::Forward => (cell + 1).min(last),
            Self::First => 0,
            Self::Last => last,
        }
    }
}

/// A press on a [`composite`]'s item: which item; in a grid whose rows
/// have cells, the cell a click landed on (none for Enter and Space, which
/// press the active cell the view keeps, [`Composite::cells`]); and the
/// click that pressed it, a pointer's or, for Enter and Space, a keyboard
/// click whose `bounds` are zero (the view lays nothing out).
pub struct Press {
    pub index: usize,
    pub cell: Option<usize>,
    pub click: ClickEvent,
}

/// A [`composite`] being built: its role, name, axis, active item and the
/// callbacks its keys reach; [`Composite::build`] is the element.
pub struct Composite {
    element: Stateful<Div>,
    items: Vec<AnyElement>,
    orientation: Orientation,
    columns: Option<usize>,
    cells: Option<usize>,
    active: usize,
    count: usize,
    wrap: bool,
    scroll: Option<crate::UniformListScrollHandle>,
    on_move: Option<Picked>,
    on_hand: Option<Picked>,
    on_move_cell: Option<Stepped>,
    on_press: Option<Pressing>,
    first: Option<First>,
}

impl Composite {
    /// Which arrows step: `Horizontal` ← →, `Vertical` ↑ ↓ (the default).
    /// Sent as `aria_orientation` too.
    pub fn orientation(mut self, orientation: Orientation) -> Self {
        self.orientation = orientation;
        self
    }
    /// A grid of `columns` cells a row: ← → step by one, ↑ ↓ by a row;
    /// Home/End go to the row's ends, Ctrl+Home/End to the grid's.
    pub fn grid(mut self, columns: usize) -> Self {
        self.columns = Some(columns.max(1));
        self
    }
    /// The active item among `count`. The view keeps the index; a live list
    /// keeps the item's id and maps it to an index each render.
    pub fn active(mut self, index: usize, count: usize) -> Self {
        self.active = index;
        self.count = count;
        self
    }
    /// A grid whose rows have cells of their own (a message and its
    /// controls): `active` is the active row's active cell, which the view
    /// alone keeps, since how many cells a row has and where a row move
    /// lands are the view's. ← → and Home/End step it
    /// ([`Self::on_move_cell`]), ↑ ↓ step the rows, Ctrl+Home/End reach the
    /// first and last row; Enter and Space press the active row at the cell
    /// the view keeps.
    pub fn cells(mut self, active: usize) -> Self {
        self.cells = Some(active);
        self
    }
    /// ← →, Home or End stepped the active row's cell ([`CellStep`]): the
    /// view lands it from its own cell and stores it.
    pub fn on_move_cell(mut self, f: impl Fn(CellStep, &mut Window, &mut App) + 'static) -> Self {
        self.on_move_cell = Some(std::rc::Rc::new(f));
        self
    }
    /// The arrows wrap at the ends (a tab list, a radio group); the default
    /// stops there (a list box, a tree, a menu, a grid).
    pub fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }
    /// An arrow, Home or End picked item `index`, or, in a composite that
    /// does not press (a tab list, a radio group), a click on an item
    /// [`Self::items`] made: the view stores it and renders that item
    /// active.
    pub fn on_move(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_move = Some(std::rc::Rc::new(f));
        self
    }
    /// The pointer went onto item `index`: the view stores it as it does a
    /// move, and scrolls nothing under the pointer. For a menu, whose lit
    /// item is the one Enter presses: the items draw no hover ground of their
    /// own, so one is lit at a time.
    pub fn on_hand(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_hand = Some(std::rc::Rc::new(f));
        self
    }
    /// The items are the rows of a `uniform_list` tracking `handle`: a move
    /// scrolls the list to the row moved to (`Nearest`) before the view
    /// hears of it, so the frame that answers the key lowers that row and
    /// its claim, and a row off screen is scrolled to, not skipped.
    pub fn track_scroll(mut self, handle: &crate::UniformListScrollHandle) -> Self {
        self.scroll = Some(handle.clone());
        self
    }
    /// An item was pressed ([`Press`]): Enter or Space on the active item,
    /// or a click on an item [`Self::items`] made. A composite that presses
    /// makes every item with [`Self::items`], so the keys and the pointer
    /// reach this one press.
    pub fn on_press(mut self, f: impl Fn(&Press, &mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(std::rc::Rc::new(f));
        self
    }
    pub fn first(
        mut self,
        f: impl Fn(KeyDownEvent, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.first = Some(Box::new(f));
        self
    }
    /// The maker of this composite's items ([`Items`]), holding its press
    /// and its move as they are set so far: set them first.
    pub fn items(&self) -> Items {
        Items {
            active: self.active,
            active_cell: self.cells,
            count: self.columns.is_none().then_some(self.count),
            goes_on: false,
            on_press: self.on_press.clone(),
            on_move: self.moves(),
            on_hand: self.on_hand.clone(),
        }
    }
    fn moves(&self) -> Option<Picked> {
        let moved = self.on_move.clone()?;
        let Some(scroll) = self.scroll.clone() else {
            return Some(moved);
        };
        Some(std::rc::Rc::new(move |index, window, app| {
            scroll.scroll_to_item(index, ScrollStrategy::Nearest);
            moved(index, window, app)
        }))
    }
    /// The items, each an [`item`] (or a row holding them); a caller may
    /// add more on the built element.
    pub fn children(mut self, items: impl IntoIterator<Item = impl IntoElement>) -> Self {
        self.items
            .extend(items.into_iter().map(IntoElement::into_any_element));
        self
    }
    /// The element: roled, named, oriented, focusable (so a Tab stop) and
    /// hearing the keys of §3 — the orientation's arrows, Home/End, Enter
    /// and Space, unmodified; a grid's ↑ ↓ by a row and Ctrl+Home/End. A
    /// move the view answers by re-rendering is remembered until then, so
    /// a press in the same frame lands on the item just moved to.
    pub fn build(self) -> Stateful<Div> {
        let on_move = self.moves();
        let Self {
            element,
            items,
            orientation,
            columns,
            cells,
            active,
            count,
            wrap,
            on_move_cell,
            on_press,
            first,
            ..
        } = self;
        let at = std::cell::Cell::new(active);
        let keys = move |event: &KeyDownEvent, window: &mut Window, app: &mut App| {
            if window.key_from_inside() {
                return;
            }
            let taken = first
                .as_ref()
                .is_some_and(|first| first(event.clone(), window, app));
            if taken {
                return;
            }
            let keystroke = &event.keystroke;
            let modifiers = keystroke.modifiers;
            let plain = !modifiers.modified();
            let ctrl = modifiers.control
                && !(modifiers.alt || modifiers.shift || modifiers.platform || modifiers.function);
            let key = keystroke.key.as_str();
            if count == 0 {
                return;
            }
            let last = count - 1;
            let active = at.get();
            let button = match key {
                "enter" => Some(gpui::KeyboardButton::Enter),
                "space" => Some(gpui::KeyboardButton::Space),
                _ => None,
            };
            if let Some(button) = button.filter(|_| plain) {
                let click = ClickEvent::Keyboard(gpui::KeyboardClickEvent {
                    button,
                    bounds: Bounds::default(),
                });
                if let Some(press) = &on_press {
                    press(
                        &Press {
                            index: active,
                            cell: None,
                            click,
                        },
                        window,
                        app,
                    );
                }
                return;
            }
            let step = |by: isize| -> Option<usize> {
                let to = active as isize + by;
                match (wrap, columns) {
                    (true, None) => Some(to.rem_euclid(count as isize) as usize),
                    _ => usize::try_from(to).ok().filter(|to| *to <= last),
                }
            };
            if cells.is_some() {
                let (to_row, stepped) = match (key, plain, ctrl) {
                    ("up", true, _) => (step(-1), None),
                    ("down", true, _) => (step(1), None),
                    ("left", true, _) => (None, Some(CellStep::Back)),
                    ("right", true, _) => (None, Some(CellStep::Forward)),
                    ("home", true, _) => (None, Some(CellStep::First)),
                    ("end", true, _) => (None, Some(CellStep::Last)),
                    ("home", _, true) => (Some(0), None),
                    ("end", _, true) => (Some(last), None),
                    _ => (None, None),
                };
                if let (Some(to), Some(moved)) = (to_row.filter(|to| *to != active), &on_move) {
                    at.set(to);
                    moved(to, window, app);
                }
                if let (Some(stepped), Some(moved)) = (stepped, &on_move_cell) {
                    moved(stepped, window, app);
                }
                return;
            }
            let row_start = |columns: usize| active - active % columns;
            let next = match (key, plain, ctrl, orientation, columns) {
                ("left", true, _, Orientation::Horizontal, None)
                | ("up", true, _, Orientation::Vertical, None)
                | ("left", true, _, _, Some(_)) => step(-1),
                ("right", true, _, Orientation::Horizontal, None)
                | ("down", true, _, Orientation::Vertical, None)
                | ("right", true, _, _, Some(_)) => step(1),
                ("up", true, _, _, Some(columns)) => step(-(columns as isize)),
                ("down", true, _, _, Some(columns)) => step(columns as isize),
                ("home", true, _, _, None) | ("home", _, true, _, Some(_)) => Some(0),
                ("end", true, _, _, None) | ("end", _, true, _, Some(_)) => Some(last),
                ("home", true, _, _, Some(columns)) => Some(row_start(columns)),
                ("end", true, _, _, Some(columns)) => {
                    Some((row_start(columns) + columns - 1).min(last))
                }
                _ => None,
            };
            if let (Some(next), Some(moved)) = (next.filter(|next| *next != active), &on_move) {
                at.set(next);
                moved(next, window, app);
            }
        };
        element
            .aria_orientation(orientation)
            .focusable()
            .on_key_down(keys)
            .children(items)
    }
}

const PLACED: [Role; 6] = [
    Role::ListBoxOption,
    Role::MenuItem,
    Role::MenuItemCheckBox,
    Role::MenuItemRadio,
    Role::RadioButton,
    Role::Tab,
];

/// The maker of a [`composite`]'s items ([`Composite::items`]). An item it
/// makes is an [`item`] whose click is the composite's own: in one that
/// presses, a click presses it as Enter and Space press the active one; in
/// one that only moves (a tab list, a radio group), a click picks it as an
/// arrow onto it does. So a click and a key reach one callback. Whether a
/// press also moves the view's own cursor is the press's to say, as it is
/// for a key. The item takes no `on_click` of its own; a control inside it
/// that does something else consumes its click.
#[derive(Clone)]
pub struct Items {
    active: usize,
    active_cell: Option<usize>,
    count: Option<usize>,
    goes_on: bool,
    on_press: Option<Pressing>,
    on_move: Option<Picked>,
    on_hand: Option<Picked>,
}

impl Items {
    pub fn goes_on(self, goes_on: bool) -> Self {
        Self { goes_on, ..self }
    }
    pub fn kept(&self, index: usize) -> Kept {
        let met = (index == self.active).then_some(self.active_cell.unwrap_or(0));
        Kept {
            at: index,
            of: self.count.filter(|_| !self.goes_on),
            met,
            is_lit: false,
        }
    }
    /// Item `index` of the composite, as `role`.
    pub fn item(&self, index: usize, element: Stateful<Div>, role: Role) -> Stateful<Div> {
        self.placed(index, element, role)
            .on_click(self.click(index))
    }
    pub fn placed(&self, index: usize, element: Stateful<Div>, role: Role) -> Stateful<Div> {
        let is_counted = PLACED.contains(&role);
        let count = self.count.filter(|count| is_counted & (index < *count));
        let place = count.map(|_| index + 1);
        let of = count.filter(|_| !self.goes_on);
        item(element, role, index == self.active)
            .when_some(place, |element, place| element.aria_position_in_set(place))
            .when_some(of, |element, of| element.aria_size_of_set(of))
            .when_some(self.on_hand.clone(), |element, hand| {
                element.on_hover(move |over, window, app| {
                    if *over {
                        hand(index, window, app)
                    }
                })
            })
    }
    /// The click of item `index`, for a maker that takes its click (a
    /// [`tab`]), whose element is then [`Items::placed`].
    pub fn click(&self, index: usize) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let items = self.clone();
        move |click, window, app| items.press(index, None, click, window, app)
    }
    /// Cell `cell` of row `index` in a grid whose rows have cells
    /// ([`Composite::cells`]), as `role`: a click presses the row at this
    /// cell ([`Press::cell`]).
    pub fn cell(
        &self,
        index: usize,
        cell: usize,
        element: Stateful<Div>,
        role: Role,
    ) -> Stateful<Div> {
        let items = self.clone();
        let active = index == self.active && Some(cell) == self.active_cell;
        item(element, role, active)
            .on_click(move |click, window, app| items.press(index, Some(cell), click, window, app))
    }
    fn press(
        &self,
        index: usize,
        cell: Option<usize>,
        click: &ClickEvent,
        window: &mut Window,
        app: &mut App,
    ) {
        match (&self.on_press, &self.on_move) {
            (Some(press), _) => {
                let click = click.clone();
                press(&Press { index, cell, click }, window, app);
            }
            (None, Some(moved)) => moved(index, window, app),
            (None, None) => {}
        }
    }
}

/// An item of a [`composite`]: its role, and the claim when it is the
/// active one. An item a click picks or presses is made by
/// [`Composite::items`], whose click is the composite's own; this one
/// takes none, save a row kept as a memo, whose own click acts on what the
/// row stands for, since an index into the list goes stale in it. It keeps
/// the role's state
/// (`aria_selected`, `aria_toggled`) and is never focusable: the composite
/// holds the focus, so a control built focusable (a [`button`], a
/// [`link`]) leaves the Tab order here. A grid row is never an item:
/// the claim goes on a cell, or on the one control inside it.
pub fn item(mut element: Stateful<Div>, role: Role, active: bool) -> Stateful<Div> {
    let interactions = element.interactivity().interactions();
    interactions.focusable = false;
    interactions.tab_stop = None;
    element
        .role(role)
        .when(active, |item| item.aria_active_descendant())
}

const MENU_W: Rems = rem(200.);

/// A menu over the page: at the point a right press, the Menu key or
/// Shift+F10 asked for it (a row's actions, a folder's writes), or beside
/// the button that drops it, which it never covers ([`MenuAt`]).
/// One Tab stop ([`composite`], [`Role::Menu`]) whose ↑ ↓ and pointer walk
/// its [`menu_item`]s and whose Enter or Space presses the active one, in a
/// raised frame at `at` (in the view's pixels: a mouse event's
/// `position`, or the bounds [`lies`] tells of the button) that the host
/// keeps inside the pane, on the other side of `at` where it does not fit.
/// The frame takes the press: nothing under it hears one.
///
/// The view keeps whether it is open, where, and which item is active. It
/// draws the menu as the modal of a [`modal_overlay`](crate::modal_overlay)
/// over the page, whose `on_dismiss` (a press anywhere in the window
/// outside the menu, Escape) closes it,
/// and hands it the keyboard as it opens (`window.focus(id)`). Each item's
/// `click` is all it does: the menu's one press runs it, for a pointer's
/// press on the item and for Enter or Space while it is active alike
/// ([`Composite::items`]), with the click that pressed it ([`Press`]).
/// `modal_overlay("menu-overlay", "Actions", page, Some(design::menu("menu",
/// "Actions", at, &theme).active(view.active).on_move(..)
/// .item(design::menu_item("menu/open", "Open", &ladder, &theme, open)
/// .icon("folder-open"))))`.
pub fn menu(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    at: impl Into<MenuAt>,
    theme: &Theme,
) -> Menu {
    Menu {
        composite: composite(id, Role::Menu, label),
        at: at.into(),
        theme: *theme,
        items: Vec::new(),
        active: 0,
        goes_past_its_pane: false,
    }
}

/// Tells by `on_bounds` where the `relative` element lies that it is put in: a button whose [`menu`] is
/// open and waits to be told where it stands ([`MenuAt::Beside`]). Put in for that long alone, it tells
/// nothing while the page scrolls.
pub fn lies(id: impl Into<ElementId>) -> crate::Sensor {
    crate::sensor(id, div().size_full()).absolute().inset_0()
}

pub fn under_its_menu(row: Stateful<Div>, is_open: bool, ground: Hsla) -> Stateful<Div> {
    row.when(is_open, |row| row.bg(ground))
}

/// A [`menu`] being built.
#[derive(IntoElement)]
pub struct Menu {
    composite: Composite,
    at: MenuAt,
    theme: Theme,
    items: Vec<MenuItem>,
    active: usize,
    goes_past_its_pane: bool,
}

impl Menu {
    /// Whether popups go on past the pane's right edge where the view stands, as in the app's sidebar:
    /// the menu then opens to the right of `at` though the pane is narrower.
    pub fn goes_past_its_pane(mut self, goes_past: bool) -> Self {
        self.goes_past_its_pane = goes_past;
        self
    }

    /// The item the arrows are on, among those given; past the last, the
    /// last.
    pub fn active(mut self, index: usize) -> Self {
        self.active = index;
        self
    }
    /// An arrow, Home, End or the pointer went to item `index`: the view
    /// stores it and renders it active, the one item that is lit.
    pub fn on_move(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.composite = self.composite.on_move(f);
        self.composite.on_hand = self.composite.on_move.clone();
        self
    }
    /// An item, under those given before it.
    pub fn item(mut self, item: MenuItem) -> Self {
        self.items.push(item);
        self
    }
}

impl RenderOnce for Menu {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let Self {
            composite,
            at,
            theme,
            items,
            active,
            goes_past_its_pane,
        } = self;
        let count = items.len();
        let active = active.min(count.saturating_sub(1));
        let clicks: Vec<_> = items.iter().map(|item| item.click.clone()).collect();
        let press = move |press: &Press, window: &mut Window, app: &mut App| {
            clicks[press.index](&press.click, window, app)
        };
        let root = window.rem_size();
        let tall = items.iter().map(|item| item.ladder.control.to_pixels(root));
        let tall = tall.fold(px(0.), |tall, row| tall + row);
        let room = window.viewport_size().height - space::BLOCK.to_pixels(root) * 2.;
        let scrolls = items
            .first()
            .is_some_and(|MenuItem { ladder, .. }| ladder.narrow || (ladder.touch && tall > room));
        let across = match goes_past_its_pane {
            true => Pixels::MAX,
            false => window.viewport_size().width,
        };
        let (at, corner) = at.grows(
            gpui::size(MENU_W.to_pixels(root), tall),
            gpui::size(across, window.viewport_size().height),
        );
        let composite = composite.active(active, count).on_press(press);
        let made = composite.items();
        let items = items.into_iter().enumerate().map(|(index, item)| {
            let turn = corner.turn(index, count);
            (item.drawn(index, index == active, &made)).motion(comes_after(turn))
        });
        let ground = grown_ground(corner)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .shadow_lg();
        let frame = composite.build().child(ground);
        let frame = match scrolls {
            true => {
                let rows = div().id("rows").max_h(room).overflow_y_scroll();
                let rows = rows.flex().flex_col().gap(space::HAIR);
                frame.child(rows.children(items.map(Styled::flex_none)))
            }
            false => frame.children(items),
        };
        let frame = frame
            .relative()
            .min_w(MENU_W)
            .flex()
            .flex_col()
            .gap(space::HAIR)
            .p(space::XXS)
            .motion(shuts())
            .occlude();
        crate::anchored()
            .anchor(corner.anchor())
            .position(at)
            .snap_to_window_with_margin(gpui::Edges::all(space::SM))
            .child(focus_shown(frame, &theme, |style| style))
    }
}

/// One item of a [`menu`]: `label` in body text on one line, the whole row
/// the press (`click`), [`Ladder::control`] tall; [`MenuItem::icon`] leads
/// it with a glyph, and [`MenuItem::danger`] marks one that destroys:
/// `design::menu_item("menu/remove", "Remove", &ladder, &theme, remove)
/// .icon("trash").danger()`.
pub fn menu_item(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> MenuItem {
    MenuItem {
        id: id.into(),
        label: label.into(),
        icon: None,
        picked: None,
        danger: false,
        ladder: *ladder,
        theme: *theme,
        click: std::rc::Rc::new(click),
    }
}

type MenuClick = std::rc::Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A [`menu_item`] being built.
pub struct MenuItem {
    id: ElementId,
    label: SharedString,
    icon: Option<SharedString>,
    picked: Option<bool>,
    danger: bool,
    ladder: Ladder,
    theme: Theme,
    click: MenuClick,
}

impl gpui::prelude::FluentBuilder for MenuItem {}

impl MenuItem {
    /// A Lucide glyph before the label (`icons/<name>.svg`), at
    /// [`Ladder::icon`], muted.
    pub fn icon(mut self, name: impl Into<SharedString>) -> Self {
        self.icon = Some(name.into());
        self
    }
    pub fn picked(mut self, on: bool) -> Self {
        self.picked = Some(on);
        self
    }
    /// The item destroys something (Remove, Delete): its glyph and its
    /// label wear the danger tone.
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
    fn drawn(self, index: usize, active: bool, items: &Items) -> Stateful<Div> {
        let (ladder, theme) = (self.ladder, self.theme);
        let (glyph, words) = match self.danger {
            true => (theme.danger, theme.danger),
            false => (theme.muted, theme.foreground),
        };
        let row = div()
            .id(self.id)
            .w_full()
            .map(|row| tall(row, ladder.control, &ladder))
            .flex()
            .items_center()
            .gap(space::SM)
            .px(space::SM)
            .text_type(ladder.body)
            .text_color(words)
            .when(!ladder.narrow, Styled::whitespace_nowrap)
            .active(move |style| style.bg(theme.accent_soft))
            .when(active, |row| row.bg(theme.surface_raised))
            .when_some(self.picked, |row, on| {
                let check = on.then(|| icon("check", ladder.icon).text_color(glyph));
                row.child(div().size(ladder.icon).flex_none().children(check))
            })
            .children(
                self.icon
                    .map(|name| icon(&name, ladder.icon).text_color(glyph)),
            )
            .child(self.label);
        match self.picked {
            Some(on) => items.item(index, row.aria_toggled(on.into()), Role::MenuItemRadio),
            None => items.item(index, row, Role::MenuItem),
        }
    }
}

// Whether `keystroke` asks for the menu of what holds the keys, as a
// right press asks for the one under the pointer: the Menu key, or
// Shift+F10.
pub fn asks_for_menu(keystroke: &gpui::Keystroke) -> bool {
    let held = keystroke.modifiers;
    match keystroke.key.as_str() {
        "menu" => !held.modified(),
        "f10" => held.shift && !(held.control || held.alt || held.platform || held.function),
        _ => false,
    }
}

/// A few choices side by side in one box, the picked one ink-filled: a
/// state filter, an object format, an invite's lifetime. `label` names the
/// choice, `choices` are each segment's id and label, `picked` the one
/// that is, or none (the arrows then start at the first); the box draws
/// the edge they share, and the fill slides to the one picked next, under the
/// words of every choice it passes. A radio group: one Tab stop, and ← →
/// pick the next choice (`on_pick`), wrapping at the ends. Under a finger it
/// is the Expo kit's `Segmented` (`Choice.tsx:12-43`): 36 tall, the choices
/// sharing its width.
pub fn segmented(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
    picked: Option<usize>,
    choices: impl IntoIterator<Item = (ElementId, SharedString)>,
    on_pick: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let id = id.into();
    let name = id.to_string();
    let choices: Vec<_> = choices.into_iter().collect();
    let count = choices.len();
    let active = picked.unwrap_or(0);
    let group = composite(id, Role::RadioGroup, label)
        .orientation(Orientation::Horizontal)
        .wrap()
        .active(active, count)
        .on_move(on_pick);
    let items = group.items();
    let grounds = choices.iter().enumerate().map(|(index, (_, label))| {
        let selected = picked == Some(index);
        let ink = theme.primary;
        let marks = selected.then(|| slid_marks(&name, move |mark| mark.inset_0().bg(ink)));
        seat(selected, ladder)
            .id(("ground", index))
            .children(marks.into_iter().flatten())
            .child(said(label.clone(), ladder).invisible())
    });
    let ground = side_by_side(div().absolute().inset_0(), ladder).children(grounds);
    let segments = choices.iter().enumerate().map(|(index, (id, label))| {
        let (id, label) = (id.clone(), label.clone());
        let click = items.click(index);
        let selected = picked == Some(index);
        match ladder.touch {
            true => {
                let press = hit(id, ladder.hit, SEGMENT_HEIGHT, px(0.), ladder)
                    .aria_label(label.clone())
                    .aria_toggled(selected.into())
                    .on_click(click)
                    .consumes_click();
                touch_segment(index, selected, ladder, theme)
                    .child(said(label, ladder))
                    .child(items.placed(index, press, Role::RadioButton))
            }
            false => {
                let segment = segment(id, selected, ladder, theme, click);
                items.placed(index, segment.child(said(label, ladder)), Role::RadioButton)
            }
        }
    });
    side_by_side(group.build().relative().flex_none(), ladder)
        .border_t_1()
        .border_b_1()
        .border_r_1()
        .border_color(theme.border_strong)
        .child(ground)
        .children(segments)
}

const SEGMENT_HEIGHT: Rems = rem(::design::height::touch::SEGMENTED - 2.);

/// So wide that a finger on one choice, however short its word, is on no other.
const SEGMENT_LEAST: Rems = rem(::design::height::touch::ROW);

fn side_by_side<E: Styled>(choices: E, ladder: &Ladder) -> E {
    match ladder.narrow {
        true => choices.flex().flex_wrap().items_stretch(),
        false => choices.flex().items_center(),
    }
}

/// The box one choice of a [`segmented`] stands in, and the ground under it: both take their size
/// from the same words, so the mark on the ground is as wide as the choice over it.
fn seat(selected: bool, ladder: &Ladder) -> Div {
    let seat = div()
        .relative()
        .flex()
        .flex_auto()
        .items_center()
        .justify_center()
        .px(space::MD)
        .border_l_1();
    match ladder.touch {
        true => tall(seat.min_w(SEGMENT_LEAST), SEGMENT_HEIGHT, ladder)
            .text_type(ladder.secondary)
            .when(selected, |seat| seat.font_weight(FontWeight::MEDIUM)),
        false => tall(seat, ladder.row, ladder)
            .text_type(ladder.label)
            .when(!ladder.narrow, Styled::whitespace_nowrap),
    }
}

fn said(label: SharedString, ladder: &Ladder) -> Div {
    match ladder.touch {
        true => one_line(div().min_w_0(), ladder).child(label),
        false => div().child(label),
    }
}

fn segment(
    id: ElementId,
    selected: bool,
    ladder: &Ladder,
    theme: &Theme,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let theme = *theme;
    seat(selected, ladder)
        .id(id)
        .border_color(theme.border_strong)
        .motion(eases(LEADS))
        .map(|segment| match selected {
            true => segment.text_color(theme.primary_foreground),
            false => segment
                .text_color(theme.muted)
                .hover(move |style| style.text_color(theme.foreground)),
        })
        .role(Role::RadioButton)
        .aria_toggled(selected.into())
        .on_click(click)
        .consumes_click()
}

fn touch_segment(index: usize, selected: bool, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let tone = match selected {
        true => theme.primary_foreground,
        false => theme.muted,
    };
    seat(selected, ladder)
        .id(("segment", index))
        .border_color(theme.border_strong)
        .text_color(tone)
        .motion(eases(LEADS))
}

pub fn switch(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    enabled: bool,
    ladder: &Ladder,
    theme: &Theme,
    toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (ground, stands) = match on {
        true => (theme.primary, rem(14.)),
        false => (theme.faint, rem(2.)),
    };
    let knob = div()
        .id("knob")
        .absolute()
        .top(rem(2.))
        .left(stands)
        .size(rem(12.))
        .rounded_full()
        .bg(theme.background)
        .motion(eases(TURNS_OVER));
    let pill = div()
        .id("pill")
        .relative()
        .w(rem(28.))
        .h(rem(16.))
        .flex_none()
        .rounded_full()
        .bg(ground)
        .motion(eases(TURNS_OVER))
        .child(knob);
    let element = div()
        .id(id)
        .min_w(ladder.hit)
        .min_h(ladder.hit)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .role(Role::Switch)
        .aria_label(label.into())
        .aria_toggled(on.into())
        .child(pill);
    let element = focus_shown(element, theme, |style| style);
    match enabled {
        true => element.focusable().on_click(toggle).consumes_click(),
        false => element.opacity(0.5).aria_disabled(true),
    }
}

pub fn checkbox(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    enabled: bool,
    ladder: &Ladder,
    theme: &Theme,
    toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let label = label.into();
    let element = check_target(id, label.clone(), on, ladder, theme)
        .gap(space::SM)
        .text_type(ladder.label)
        .child(one_line(div().min_w_0(), ladder).child(label));
    pressed_check(element, enabled, theme, toggle)
}

/// A [`checkbox`] whose label is only spoken: the box alone, centred in its hit.
pub fn tick_box(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    enabled: bool,
    ladder: &Ladder,
    theme: &Theme,
    toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let element = check_target(id, label.into(), on, ladder, theme)
        .min_w(ladder.hit)
        .justify_center();
    pressed_check(element, enabled, theme, toggle)
}

fn check_target(
    id: impl Into<ElementId>,
    label: SharedString,
    on: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .min_h(ladder.hit)
        .flex()
        .items_center()
        .role(Role::CheckBox)
        .aria_label(label)
        .aria_toggled(on.into())
        .child(tick(on, theme))
}

fn pressed_check(
    element: Stateful<Div>,
    enabled: bool,
    theme: &Theme,
    toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let element = focus_shown(element, theme, |style| style);
    match enabled {
        true => element.focusable().on_click(toggle).consumes_click(),
        false => element.opacity(0.5).aria_disabled(true),
    }
}

/// One setting: its title and a line about it on the left, its control on
/// the right, a hairline under it.
pub fn setting_row(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    control: impl IntoElement,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .w_full()
        .min_h(ladder.row)
        .flex_none()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::LG)
        .py(space::MD)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .flex_1()
                .flex_basis(rem(200.))
                .min_w_0()
                .flex()
                .flex_col()
                .gap(space::HAIR)
                .child(
                    div()
                        .text_type(ladder.body)
                        .font_weight(FontWeight::MEDIUM)
                        .child(title.into()),
                )
                .child(
                    div()
                        .text_type(text::SECONDARY)
                        .text_color(theme.muted)
                        .child(description.into()),
                ),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(space::SM)
                .child(control),
        )
}

pub fn network_tile(network: Network<'_>, side: Rems, theme: &Theme) -> Div {
    let Some(logo) = network.logo else {
        return initial_tile(network.name, side, theme);
    };
    let (name, theme) = (network.name.to_owned(), *theme);
    let initial = move || initial_tile(&name, side, &theme).into_any_element();
    let picture = crate::blob_img(vec![logo.to_owned()])
        .size_full()
        .object_fit(crate::ObjectFit::Contain)
        .with_loading(initial.clone())
        .with_fallback(initial);
    div()
        .size(side)
        .flex_none()
        .bg(theme.background)
        .child(picture)
}

fn initial_tile(network: &str, side: Rems, theme: &Theme) -> Div {
    div()
        .size(side)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.foreground)
        .text_color(theme.background)
        .text_type(letter(side.0 as f64 * ROOT * 0.6, None))
        .font_weight(FontWeight::SEMIBOLD)
        .child(initial(network))
}

pub fn network_badge(
    face: impl IntoElement,
    network: Option<Network<'_>>,
    side: Rems,
    theme: &Theme,
) -> Div {
    let tile = network.map(|network| {
        network_tile(network, Rems(side.0 / 2.), theme)
            .absolute()
            .right_0()
            .bottom_0()
    });
    div()
        .relative()
        .flex_none()
        .size(side)
        .child(face)
        .children(tile)
}

const STEP: f32 = 8.;

/// The line between two panes, dragged to move it: `drag` takes the width
/// the pane is let go at, within its least and its most. `label` names it
/// ("Resize the room list"); focused, left and right move it by [`STEP`].
/// `held` is the pane it sizes, for a view laid out at that size: the host
/// draws it at the drag while the line is held, and a resize that moves it
/// alone draws nothing else.
pub fn divider<V: 'static>(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    held: impl Fn(&V, gpui::Size<Pixels>) -> Held + 'static,
    theme: &Theme,
    cx: &mut crate::Context<V>,
    drag: impl Fn(&mut V, f32) + 'static,
) -> crate::ResizeHandle {
    let line = div().w(crate::px(1.)).h_full().bg(theme.border);
    let held = std::rc::Rc::new(held);
    let holds = held.clone();
    splitter(
        id,
        label,
        line,
        Across::Columns,
        move |view, size| Some(holds(view, size)),
        theme,
        cx,
        move |view, moved, size| {
            let width = held(view, size).wire(Across::Columns).moved(moved);
            drag(view, width);
        },
    )
}

/// The line under a pane, dragged to make the pane shorter or taller:
/// `drag` takes the vertical delta and the size the view is laid out in.
/// `label` names it; focused, up and down move it by [`STEP`]. `held`, when
/// the pane is the box beside the line, lets the host draw it at the drag as
/// [`divider`]'s does.
pub fn edge<V: 'static>(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    held: impl Fn(&V, gpui::Size<Pixels>) -> Option<Held> + 'static,
    theme: &Theme,
    cx: &mut crate::Context<V>,
    drag: impl Fn(&mut V, f32, gpui::Size<Pixels>) + 'static,
) -> crate::ResizeHandle {
    let line = div().w_full().h(crate::px(1.)).bg(theme.border);
    splitter(id, label, line, Across::Rows, held, theme, cx, drag)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Held {
    side: crate::wire::HoldSide,
    size: f32,
    min: f32,
    max: f32,
}

impl Held {
    pub fn before(size: f32, min: f32, max: f32) -> Self {
        let side = crate::wire::HoldSide::Before;
        Self {
            side,
            size,
            min,
            max,
        }
    }

    pub fn after(size: f32, min: f32, max: f32) -> Self {
        let side = crate::wire::HoldSide::After;
        Self {
            side,
            size,
            min,
            max,
        }
    }

    fn wire(self, across: Across) -> crate::wire::ResizeHold {
        let axis = match across {
            Across::Columns => crate::wire::HoldAxis::Width,
            Across::Rows => crate::wire::HoldAxis::Height,
        };
        crate::wire::ResizeHold {
            side: self.side,
            axis,
            size: self.size,
            min: self.min,
            max: self.max,
        }
    }
}

#[derive(Clone, Copy)]
enum Across {
    Columns,
    Rows,
}

#[allow(clippy::too_many_arguments)]
fn splitter<V: 'static>(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    line: Div,
    across: Across,
    held: impl Fn(&V, gpui::Size<Pixels>) -> Option<Held> + 'static,
    theme: &Theme,
    cx: &mut crate::Context<V>,
    drag: impl Fn(&mut V, f32, gpui::Size<Pixels>) + 'static,
) -> crate::ResizeHandle {
    let (back, forth, orientation, cursor) = match across {
        Across::Columns => (
            "left",
            "right",
            Orientation::Vertical,
            gpui::CursorStyle::ResizeLeftRight,
        ),
        Across::Rows => (
            "up",
            "down",
            Orientation::Horizontal,
            gpui::CursorStyle::ResizeUpDown,
        ),
    };
    let drag = std::rc::Rc::new(drag);
    let dragged = cx.listener({
        let drag = drag.clone();
        move |view, delta: &(Pixels, Pixels), _window, cx| {
            let moved = match across {
                Across::Columns => delta.0,
                Across::Rows => delta.1,
            };
            drag(view, moved.into(), cx.inner.viewport.get());
            cx.notify();
        }
    });
    let stepped = cx.listener(move |view, event: &KeyDownEvent, _window, cx| {
        let step = match event.keystroke.modifiers.shift {
            true => STEP * 4.,
            false => STEP,
        };
        let delta = match event.keystroke.key.as_str() {
            key if key == back => -step,
            key if key == forth => step,
            _ => return,
        };
        drag(view, delta, cx.inner.viewport.get());
        cx.notify();
    });
    let view = cx.weak_entity();
    crate::resize_handle(id, line)
        .holds(move |size| {
            let view = view.upgrade()?;
            let view = view.held.value.borrow();
            held(view.as_ref()?, size).map(|held| held.wire(across))
        })
        .on_drag(dragged)
        .cursor(cursor)
        .role(Role::Splitter)
        .aria_label(label)
        .aria_orientation(orientation)
        .focusable()
        .tab_stop(true)
        .focus_visible(|style| style.shadow(vec![ring_shadow(theme.accent, 2., false)]))
        .on_key_down(stepped)
}

/// Whether a side pane `side` wide fits in `width` beside what the screen
/// `keeps` (its list and its body's narrowest). When it does not, the pane
/// floats over the body ([`over`]) and the body keeps its whole width.
pub fn docks(width: f32, keeps: f32, side: f32) -> bool {
    width >= keeps + side
}

pub fn over(
    id: impl Into<ElementId>,
    label: impl Into<String>,
    body: impl IntoElement,
    pane: Option<impl IntoElement + Styled>,
    theme: &Theme,
) -> crate::ModalOverlay {
    let ground = theme.background;
    let pane = pane.map(|pane| {
        div()
            .size_full()
            .flex()
            .bg(ground)
            .child(pane.w_full().h_full())
    });
    crate::modal_overlay(id, label, body, pane)
}

/// A small tag: a state, a role, a count, in its own colours.
pub fn badge(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    ladder: &Ladder,
    foreground: Hsla,
    background: Hsla,
) -> Stateful<Div> {
    let tag = div().id(id).bg(background).text_color(foreground);
    match ladder.touch {
        true => tag
            .map(|tag| tall(tag, rem(::design::height::touch::BADGE), ladder))
            .flex()
            .when(!ladder.narrow, Styled::flex_none)
            .items_center()
            .px(space::XS)
            .text_type(ladder.secondary)
            .font_weight(FontWeight::MEDIUM),
        false => tag
            .px(space::XXS)
            .py(space::HAIR)
            .text_type(ladder.secondary),
    }
    .child(label.into())
}

pub fn count(
    id: impl Into<ElementId>,
    count: u64,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let (height, text) = match ladder.touch {
        true => (::design::height::touch::BADGE, ladder.secondary),
        false => (::design::height::AVATAR_SM, ladder.secondary),
    };
    div()
        .id(id)
        .h(rem(height))
        .min_w(rem(height))
        .px(space::XS)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(theme.accent_soft)
        .text_color(theme.foreground)
        .text_type(text)
        .font_weight(FontWeight::MEDIUM)
        .child(count.to_string())
}

/// A link: subdued text that underlines under the pointer and opens `href` through `link.visit`
/// (one that shows an address sets the data face itself, and takes the lines it needs with
/// `.whitespace_normal()`), in a box no smaller than [`Ladder::hit`]
/// with the text centred down it. Its text is its name; a caller that
/// says more adds `.aria_label(..)`. Its click consumes the press: a
/// clickable card under it does not hear it.
pub fn link(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    href: impl Into<String>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let theme = *theme;
    let href = href.into();
    div()
        .min_w(ladder.hit)
        .min_h(ladder.hit)
        .flex()
        .items_center()
        .text_type(ladder.secondary)
        .whitespace_nowrap()
        .child(div().min_w_0().child(label.into()))
        .id(id)
        .text_color(theme.muted)
        .hover(move |style| style.text_color(theme.foreground).text_decoration_1())
        .role(Role::Link)
        .resource(href.clone())
        .focusable()
        .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| cx.host().open_link(&href))
        .consumes_click()
        .consumes_keys(["enter", "space"])
}

/// A link as a card: what it links, its label, the line under it (how what it links stands, else
/// its caption, or none where what it shows says it), what it shows of it and whether that is
/// unfolded in place: its label is written out then, however long, and a view it frames is told so
/// where the card says how the thing stands too (`Given::titled`), so it says neither again. With
/// no label, which is while its program has not said
/// (`Labels::title`), both lines stand empty, so that their words come at once. Its chevron
/// unfolds what it shows; pressing its words opens the link. A folded one under a message that is
/// `arriving` unfolds itself once the message stands. A `slim` one stands among words that take
/// the whole width: its title a label and what is under it a caption, so neither is as loud as the
/// words, and its chevron after them, in the last of its width.
pub struct LinkCard<'a> {
    pub link: &'a str,
    pub label: Option<&'a str>,
    pub caption: Option<&'a str>,
    pub standing: Option<LinkStanding>,
    pub unfolded: bool,
    pub shows: LinkShows,
    pub arriving: bool,
    pub slim: bool,
}

const NOT_SAID: &str = "\u{a0}";
const EDGE: Rems = space::MD;

/// What an unfolded card shows of what it links, set in from the card's sides by the card.
pub enum LinkShows {
    /// The view of what it links, at most this tall in a view of a size. The app frames no link in a view
    /// of the very program that opens it, so such a link's card is `Drawn(None)`.
    Framed(fn(gpui::Size<Pixels>) -> Pixels),
    /// That view as tall as what it holds.
    Whole,
    /// Either of the two, once it is known which. Until then the card says that it is on its way.
    ToBeKnown,
    /// What the card's own view drew of it, under its words and pressed with them, so it takes no
    /// press of its own. With nothing drawn there is nothing to unfold, and the card has no chevron.
    Drawn(Option<AnyElement>),
}

/// How what a card links stands: its line, the same in words, and the line before where it changed.
pub struct LinkStanding {
    pub line: AnyElement,
    pub words: String,
    pub moved: Option<LinkMoved>,
}

/// The line a card's standing took the place of, how often it moved ([`Moves`]) and the new tone.
pub struct LinkMoved {
    pub from: AnyElement,
    pub times: u64,
    pub tone: Hsla,
}

type LaysTheFrame = Box<dyn FnOnce(crate::Embed) -> AnyElement>;

pub fn link_card(
    id: &str,
    card: LinkCard,
    ladder: &Ladder,
    theme: &Theme,
    toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    link_card_hearing(id, card, ladder, theme, toggle, open, |link| link)
}

/// A [`link_card`] whose link hears what `hears` adds to it, such as the press that asks for its menu.
pub fn link_card_hearing(
    id: &str,
    card: LinkCard,
    ladder: &Ladder,
    theme: &Theme,
    toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    hears: impl FnOnce(Stateful<Div>) -> Stateful<Div>,
) -> Stateful<Div> {
    let said = match card.unfolded {
        true => say!(hide_it),
        false => say!(show_it_here),
    };
    let nothing_to_unfold = matches!(card.shows, LinkShows::Drawn(None));
    let opens_it = match card.label.or(card.caption) {
        Some(called) => say!(open_called_separately, called),
        None => say!(open_it_separately).to_owned(),
    };
    let is_named = card.label.is_some();
    let standing = card.standing.filter(|_| is_named);
    let washed = (standing.as_ref())
        .and_then(|standing| standing.moved.as_ref())
        .map(|moved| moves::wash_under_its_words(moved.times, moved.tone));
    let says_how_it_stands = standing.is_some();
    let (under, name) = match standing {
        Some(standing) => {
            let line = match standing.moved {
                Some(moved) => moves::turned_over(moved.from, standing.line, moved.times),
                None => standing.line,
            };
            (Some(line), format!("{opens_it}, {}", standing.words))
        }
        None => {
            let is_said = is_named && card.label != card.caption;
            let caption = card.caption.map(|caption| {
                let caption = match is_said {
                    true => caption,
                    false => NOT_SAID,
                };
                one_line(div(), ladder)
                    .text_type(ladder.secondary)
                    .text_color(theme.muted)
                    .child(caption.to_owned())
                    .into_any_element()
            });
            (caption, opens_it)
        }
    };
    let title = card.label.unwrap_or(NOT_SAID).to_owned();
    let heads_what_is_drawn = card.unfolded & matches!(card.shows, LinkShows::Drawn(_));
    let title = match card.unfolded {
        true => div()
            .text_type(ladder.body)
            .text_color(theme.foreground)
            .font_weight(FontWeight::MEDIUM)
            .when(heads_what_is_drawn, |title| title.line_clamp(2))
            .child(title),
        false => row_title(title, ladder, theme),
    };
    let title = title.when(card.slim & !heads_what_is_drawn, |title| {
        title.text_type(ladder.body).font_weight(FontWeight::MEDIUM)
    });
    let stands_whole = matches!(card.shows, LinkShows::Whole);
    let is_to_be_known = card.unfolded & matches!(card.shows, LinkShows::ToBeKnown);
    let (is_slim, ladder, theme) = (card.slim, *ladder, *theme);
    let (drawn, lays_the_frame): (_, Option<LaysTheFrame>) = match (card.unfolded, card.shows) {
        (false, _) | (true, LinkShows::ToBeKnown) => (None, None),
        (true, LinkShows::Drawn(drawn)) => (drawn, None),
        (true, LinkShows::Framed(tallest)) => {
            let lays = move |frame| {
                let frame = fitted(frame, move |size, style| style.max_h(tallest(size)));
                frame.into_any_element()
            };
            (None, Some(Box::new(lays)))
        }
        (true, LinkShows::Whole) => {
            let lays = move |frame: crate::Embed| {
                let under_the_words = (!is_slim & !ladder.touch).then(|| {
                    let past_the_chevron = ladder.hit - (EDGE - space::XS);
                    div().w(past_the_chevron).flex_none()
                });
                div()
                    .flex()
                    .gap(space::SM)
                    .children(under_the_words)
                    .child(div().flex_1().min_w_0().child(frame.flows()))
                    .into_any_element()
            };
            (None, Some(Box::new(lays)))
        }
    };
    let named_by_what_it_says = drawn.is_some();
    let arriving = card.arriving && !card.unfolded;
    let words = match arriving {
        true => row_words(unfold::words_in_turn(0, title))
            .children(under.map(|under| unfold::words_in_turn(1, under))),
        false => row_words(title).children(under),
    };
    let words = words.children(drawn.map(|drawn| div().pt(space::XS).child(drawn)));
    let raised = theme.surface_raised;
    let words = match is_named {
        true => words,
        false => {
            let line = |width| {
                let bar = placeholder::bar(raised).h(ladder.secondary.size).w(width);
                bar.max_w_full()
            };
            let shapes = div()
                .size_full()
                .flex()
                .flex_col()
                .justify_around()
                .child(line(placeholder::TITLE))
                .child(line(placeholder::CAPTION));
            let reading = say!(reading_its_name);
            let naming = placeholder::region(format!("{id}-naming"), reading, shapes);
            words.relative().child(naming.absolute().inset_0())
        }
    };
    let opens = div()
        .id(format!("{id}-open"))
        .flex_1()
        .min_w_0()
        .min_h(ladder.hit)
        .flex()
        .items_center()
        .hover(move |style| style.bg(raised))
        .when(ladder.narrow, beside)
        .child(words);
    let opens = pressed(opens, &ladder)
        .role(Role::Link)
        .when(!named_by_what_it_says, |opens| opens.aria_label(name))
        .resource(card.link.to_owned())
        .focusable()
        .on_click(open)
        .consumes_click();
    let opens = hears(opens);
    let (id, link, unfolded) = (id.to_owned(), card.link.to_owned(), card.unfolded);
    let card_id = id.clone();
    let drawn = move |cx: &mut App| {
        let frame = lays_the_frame.map(|lays| (lays, CardsFrame::kept(&link, cx)));
        let is_to_come =
            is_to_be_known || (frame.as_ref()).is_some_and(|(_, frame)| frame.is_to_come());
        let unfold = (!nothing_to_unfold).then(|| {
            let arrow = match is_to_come {
                true => {
                    frame_to_come::arrow_then_circle(ladder.icon, theme.muted).into_any_element()
                }
                false => fold_mark(unfolded, ladder.icon).into_any_element(),
            };
            let id = format!("{id}-unfold");
            icon_button(id, arrow, said, &ladder, &theme, toggle)
                .opened(unfolded)
                .busy_and_pressable(is_to_come)
        });
        let head = div()
            .relative()
            .flex()
            .items_center()
            .when(unfolded, |head| head.items_start())
            .gap(space::SM)
            .py(space::XS)
            .map(|head| wraps(head, &ladder))
            .children(washed);
        let head = match is_slim {
            false => {
                let edge = match nothing_to_unfold {
                    true => EDGE,
                    false => space::XS,
                };
                head.px(edge).children(unfold).child(opens)
            }
            true => {
                let chevron = unfold.map(|unfold| {
                    let unfold = unfold.justify_end().text_color(theme.muted);
                    let over_the_words = div().absolute().top_0().right_0().child(unfold);
                    (div().relative().flex_none())
                        .w(ladder.icon)
                        .h(ladder.hit)
                        .child(over_the_words)
                });
                head.px(space::LG)
                    .when(named_by_what_it_says, |head| head.pb(space::LG))
                    .child(opens)
                    .children(chevron)
            }
        };
        let frame = frame.map(|(lays, frame)| {
            let given = crate::Given {
                inline: true,
                titled: says_how_it_stands | stands_whole,
                ..crate::Given::default()
            };
            let shown = crate::embed(id.clone(), link)
                .given(given.to_bytes())
                .on_stopped(frame.on_stopped())
                .w_full();
            let edge = match is_slim {
                true => space::LG,
                false => EDGE,
            };
            let set_in = div().id(format!("{id}-set-in")).flex().flex_col().px(edge);
            (set_in.when(!is_to_come, |set_in| set_in.pb(edge)))
                .child(frame.heard(&id, lays(shown)))
        });
        div()
            .id(format!("{id}-card"))
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .border_1()
            .border_color(match is_slim {
                true => theme.border_strong,
                false => theme.border,
            })
            .child(head)
            .children(frame)
    };
    let unfolds = unfold::Unfolds {
        card: drawn,
        opens_to: arriving.then(|| unfold::head_tallest(&ladder)),
        line: theme.accent,
    };
    div().id(format!("{card_id}-link")).w_full().child(unfolds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::drawn_px;
    use crate::wire;
    use gpui::Toggled;

    fn tls(logo: Option<&str>) -> Network<'_> {
        Network { name: "tls", logo }
    }

    fn drawn(tile: Div) -> String {
        format!("{:?}", lower(tile))
    }

    #[test]
    fn figures_ask_for_digits_of_one_width_and_leave_other_text_alone() {
        let features = |mut words: Div| words.style().text.font_features.clone();
        assert_eq!(features(div()), None);
        let of_one_width = features(div().figures()).expect("features");
        assert_eq!(of_one_width.0[..], [("tnum".to_owned(), 1)]);
    }

    #[test]
    fn a_network_wears_its_logo_and_its_initial_while_it_shows_none_or_the_picture_is_not_here() {
        let theme = Theme::light();
        let logo = format!("sha256:{}", "07".repeat(32));
        let pictured = lower(network_tile(tls(Some(&logo)), rem(14.), &theme));
        let [wire::Node::Image { .. }] = pictured.children() else {
            panic!("no picture: {pictured:?}");
        };
        let shown = format!("{pictured:?}");
        assert!(
            shown.contains("\"T\""),
            "no initial to fall back to: {shown}"
        );
        let bare = drawn(network_tile(tls(None), rem(14.), &theme));
        assert!(bare.contains("\"T\""), "{bare}");
        assert!(!bare.contains("Image"), "{bare}");
    }

    #[test]
    fn a_network_badge_is_its_face_s_size_with_the_tile_on_its_corner() {
        let theme = Theme::light();
        let side = rem(28.);
        let face = div().size(side);
        let (badge, styles) = lower_styled(network_badge(face, Some(tls(None)), side, &theme));
        let style = |node: &wire::Node| styles[node.style().expect("a styled node")].clone();
        let look = style(&badge);
        assert_eq!(
            (look.size.width, look.size.height),
            (Some(side.into()), Some(side.into()))
        );
        let tile = style(badge.children().last().expect("the tile"));
        assert_eq!(tile.position, Some(gpui::Position::Absolute));
        assert_eq!(
            (tile.inset.right, tile.inset.bottom),
            (Some(px(0.).into()), Some(px(0.).into()))
        );
        assert_eq!(tile.size.height, Some(rem(14.).into()));
    }

    #[test]
    fn only_the_top_level_is_spaced_a_gap_opening_and_closing_each_folders_group() {
        let lines = [
            (0, true),
            (1, false),
            (1, true),
            (2, false),
            (0, false),
            (0, false),
            (0, true),
            (0, true),
            (0, false),
        ];
        assert_eq!(
            sidebar_gaps(lines),
            [true, false, false, false, true, false, true, true, true]
        );
    }

    fn lower(element: impl IntoElement) -> wire::Node {
        lower_styled(element).0
    }

    fn lower_styled(element: impl IntoElement) -> (wire::Node, wire::Styles) {
        let (node, styles, _) = crate::testing::lower(|_: &mut Context<()>| element);
        (node, styles)
    }

    fn interactivity(node: &wire::Node) -> &wire::Interactivity {
        node.interactivity()
            .unwrap_or_else(|| panic!("no interactivity: {node:?}"))
    }

    fn faults(node: &wire::Node) -> Vec<wire::FaultKind> {
        wire::audit(node)
            .into_iter()
            .map(|fault| fault.kind)
            .collect()
    }

    #[test]
    fn an_icon_button_is_a_focusable_button_named_in_words_and_a_press_target() {
        let theme = Theme::light();
        let (node, styles) = lower_styled(icon_button(
            "close",
            icon("x", POINTER.icon),
            "Close",
            &POINTER,
            &theme,
            |_, _, _| {},
        ));
        let control = interactivity(&node);
        assert_eq!(control.role, Some(Role::Button));
        assert_eq!(control.aria.label.as_deref(), Some("Close"));
        assert!(control.focusable && control.on_click.is_some());
        assert_eq!(faults(&node), []);
        let style = &styles[node.style().expect("a styled container")];
        let floor = Some(POINTER.hit.into());
        assert_eq!(
            (style.min_size.width, style.min_size.height),
            (floor, floor)
        );
    }

    #[test]
    fn an_icon_button_shows_the_hand_only_while_it_takes_a_press() {
        let theme = Theme::light();
        let hand = |enabled: bool| {
            let glyph = icon("arrow-left", POINTER.icon);
            let back = icon_button("back", glyph, "Back", &POINTER, &theme, |_, _, _| {});
            let (node, styles) = lower_styled(back.enabled(enabled));
            let style = &styles[node.style().expect("a styled container")];
            (style.mouse_cursor, interactivity(&node).hover.is_some())
        };
        assert_eq!(hand(true), (Some(gpui::CursorStyle::PointingHand), true));
        assert_eq!(hand(false), (None, false));
    }

    #[test]
    fn a_menu_is_one_tab_stop_at_its_point_whose_active_item_claims_it() {
        let theme = Theme::light();
        let item = |id: &'static str, label: &'static str| {
            menu_item(id, label, &POINTER, &theme, |_, _, _| {})
        };
        let node = lower(
            menu("menu", "Actions", gpui::point(px(40.), px(60.)), &theme)
                .active(1)
                .on_move(|_, _, _| {})
                .item(item("open", "Open").icon("folder-open"))
                .item(item("remove", "Remove").icon("trash").danger()),
        );
        let wire::Node::Anchored {
            position, children, ..
        } = &node
        else {
            panic!("a popup at a point: {node:?}");
        };
        assert_eq!(*position, Some([40., 60.]));
        let [frame] = children.as_slice() else {
            panic!("one frame: {children:?}");
        };
        let held = interactivity(frame);
        assert_eq!(held.role, Some(Role::Menu));
        assert!(held.focusable && held.on_key_down.is_some());
        let [_ground, items @ ..] = frame.children() else {
            panic!("a ground under its items: {frame:?}");
        };
        let claims: Vec<bool> = items
            .iter()
            .map(|item| {
                let item = interactivity(item);
                assert_eq!(item.role, Some(Role::MenuItem));
                assert!(!item.focusable && item.on_click.is_some());
                item.aria.active_descendant
            })
            .collect();
        assert_eq!(claims, [false, true]);
        assert_eq!(faults(&node), []);
    }

    #[test]
    fn the_words_of_a_menus_choices_line_up_whichever_is_picked() {
        let theme = Theme::light();
        let choice = |id: &'static str, on: bool| {
            menu_item(id, id, &POINTER, &theme, |_, _, _| {}).picked(on)
        };
        let (node, styles) = lower_styled(
            menu("menu", "Order", gpui::point(px(0.), px(0.)), &theme)
                .on_move(|_, _, _| {})
                .item(choice("Newest first", true))
                .item(choice("Oldest first", false)),
        );
        let wire::Node::Anchored { children, .. } = &node else {
            panic!("a popup at a point: {node:?}");
        };
        let [_ground, picked, other] = children[0].children() else {
            panic!("a ground under two choices: {children:?}");
        };
        for (item, on) in [(picked, true), (other, false)] {
            assert_eq!(interactivity(item).aria.toggled, Some(on.into()));
            let [place, label] = item.children() else {
                panic!("a place and the label: {item:?}");
            };
            assert!(format!("{label:?}").contains("first"));
            assert_eq!(look(place, &styles).size.width, Some(POINTER.icon.into()));
            assert_eq!(format!("{place:?}").contains("icons/check.svg"), on);
        }
    }

    #[test]
    fn the_menu_key_or_shift_f10_asks_for_the_menu() {
        let asks = |key: &'static str| asks_for_menu(&gpui::Keystroke::parse(key).unwrap());
        assert!(asks("menu") && asks("shift-f10"));
        for key in ["f10", "ctrl-shift-f10", "shift-menu", "m"] {
            assert!(!asks(key), "{key}");
        }
    }

    #[test]
    fn an_eyebrow_is_drawn_in_capitals_and_named_as_written() {
        let theme = Theme::light();
        let (node, styles) = lower_styled(eyebrow("This phone's code", &TOUCH, &theme));
        let [wire::Node::Text(words)] = node.children() else {
            panic!("one text: {node:?}");
        };
        assert_eq!(words.content, "This phone's code");
        assert_eq!(words.transform, Some(wire::TextTransform::Uppercase));
        let text = &styles[node.style().expect("a styled box")].text;
        assert_eq!(text.font_size, Some(TOUCH.secondary.size.into()));
        assert_eq!(text.font_family.as_deref(), Some(fonts::FAMILY_MONO));
        assert_eq!(text.color, Some(theme.muted));
    }

    #[test]
    fn a_ladders_roles_are_the_steps_of_the_scale() {
        let roles = |l: Ladder| [l.large, l.heading, l.title, l.body, l.secondary];
        let steps = type_scale::Step::ALL;
        assert_eq!(roles(TOUCH), steps.map(|step| Type::of(step.touch())));
        assert_eq!(roles(POINTER), steps.map(|step| Type::of(step.pointer())));
        assert_eq!(
            [TOUCH.label, POINTER.label],
            [TOUCH.body, POINTER.secondary]
        );
    }

    #[test]
    fn a_finger_has_the_expo_themes_heights_and_faces() {
        let t = TOUCH;
        assert_eq!(
            [
                t.header,
                t.row,
                t.row_tall,
                t.strip,
                t.sheet_row,
                t.control,
                t.hit,
                t.icon,
                t.icon_row,
                t.icon_sheet
            ],
            [56., 48., 56., 44., 52., 44., 44., 22., 18., 20.].map(rem)
        );
        let faces = [t.avatar_inline, t.avatar, t.avatar_sheet, t.avatar_detail];
        assert_eq!(
            faces.map(|face| (face.side, face.text.size, face.weight)),
            [(24., 11.), (32., 13.), (40., 16.), (56., 22.)].map(|(side, text)| (
                rem(side),
                rem(text),
                Some(FontWeight::MEDIUM)
            ))
        );
    }

    #[test]
    fn a_button_that_answers_its_press_keeps_its_name_and_room_for_both_words() {
        let theme = Theme::light();
        for ladder in [&POINTER, &TOUCH] {
            let copy = |answer: Option<Answered>| {
                lower_styled(
                    button("copy", "Copy link", ladder, &theme, |_, _, _| {})
                        .result("Copied", answer),
                )
            };
            let done = |is_refused| Answered {
                times: 1,
                is_refused,
            };
            for (node, _) in [None, Some(done(false)), Some(done(true))].map(copy) {
                let named = interactivity(&node).aria.label.as_deref();
                assert_eq!(named, Some("Copy link"));
                assert_eq!(faults(&node), []);
                let words = node.children().last().expect("its words");
                let room = format!("{:?}", &words.children()[..2]);
                assert!(room.contains("Copy link"), "{room}");
                assert!(room.contains("Copied"), "{room}");
            }
        }
    }

    #[test]
    fn small_text_beside_large_text_drops_to_its_baseline() {
        let small = on_baseline(div(), rem(12.), rem(15.));
        let (node, styles) = lower_styled(small);
        let style = &styles[node.style().expect("a styled container")];
        assert_eq!(
            style.inset.top,
            Some(gpui::rems((rem(15.).0 - rem(12.).0) * BASELINE_BELOW_CENTRE).into())
        );
    }

    #[test]
    fn under_touch_an_icon_button_is_the_kits_hit() {
        let theme = Theme::light();
        let send = |filled: Woken, enabled: bool| {
            lower_styled(
                icon_button(
                    "send",
                    icon(SENDS, TOUCH.icon),
                    "Send",
                    &TOUCH,
                    &theme,
                    |_, _, _| {},
                )
                .filled(filled)
                .enabled(enabled),
            )
        };
        let (node, styles) = send(Woken::Awake, true);
        let style = &styles[node.style().expect("a styled container")];
        assert_eq!(
            (style.size.width, style.size.height),
            (Some(rem(44.).into()), Some(rem(44.).into()))
        );
        let [ground, held] = [0, 1].map(|nth| look(&node.children()[nth], &styles));
        assert_eq!(ground.background, Some(theme.primary.into()));
        assert_eq!(ground.inset.top, Some(relative(0.).into()));
        assert_eq!(held.text.color, Some(theme.primary_foreground));
        assert!(interactivity(&node).on_click.is_some());
        let (node, styles) = send(Woken::Dim, true);
        let [ground, held] = [0, 1].map(|nth| look(&node.children()[nth], &styles));
        assert_ne!(ground.background, Some(theme.primary.into()), "dimmer");
        assert_eq!(ground.inset.top, Some(relative(0.).into()), "as large");
        assert_eq!(held.text.color, Some(theme.primary_foreground));
        assert!(interactivity(&node).on_click.is_some());
        let (node, styles) = send(Woken::Asleep, false);
        let [ground, held] = [0, 1].map(|nth| look(&node.children()[nth], &styles));
        assert_eq!(ground.background, Some(theme.surface_raised.into()));
        assert_ne!(ground.inset.top, Some(relative(0.).into()), "smaller");
        assert_eq!(held.text.color, Some(theme.faint));
        let control = interactivity(&node);
        assert!(control.on_click.is_none() && control.aria.disabled == Some(true));
        assert_eq!(faults(&node), []);
    }

    #[test]
    fn a_glyph_that_is_off_has_no_hand_over_it_and_does_not_light() {
        let theme = Theme::light();
        let (on, off) = [true, false]
            .map(|enabled| {
                let grow = icon_button("grow", "+", "Zoom in", &POINTER, &theme, |_, _, _| {});
                let (node, styles) = lower_styled(grow.enabled(enabled));
                let style = styles[node.style().expect("a styled container")].clone();
                (style.mouse_cursor, interactivity(&node).hover.is_some())
            })
            .into();
        assert_eq!(on, (Some(crate::CursorStyle::PointingHand), true));
        assert_eq!(off, (None, false));
    }

    #[test]
    fn under_touch_a_button_is_the_kits_button() {
        let theme = Theme::light();
        let looks = |kind: Kind| {
            let (node, styles) =
                lower_styled(button("save", "Save", &TOUCH, &theme, |_, _, _| {}).kind(kind));
            (look(&node, &styles), look(&node.children()[0], &styles))
        };
        let (outline, plate) = looks(Kind::Outline);
        assert_eq!(outline.min_size.height, Some(rem(44.).into()));
        assert_eq!(plate.border_color, Some(theme.border_strong));
        assert_eq!(plate.background, None);
        let (primary, plate) = looks(Kind::Primary);
        assert_eq!(primary.min_size.height, outline.min_size.height);
        assert_eq!(plate.background, Some(theme.primary.into()));
    }

    fn look(node: &wire::Node, styles: &wire::Styles) -> StyleRefinement {
        styles[node.style().expect("a styled node")].clone()
    }

    #[test]
    fn under_touch_a_small_buttons_press_is_44_round_its_36_face_and_dims_it() {
        let theme = Theme::light();
        let retry = button("retry", "Retry", &TOUCH, &theme, |_, _, _| {}).small();
        let (row, styles) = lower_styled(div().w(px(360.)).child(retry));
        assert_eq!(faults(&row), []);
        crate::testing::assert_fits(&row, &styles, &[], 360., &TOUCH);
        let press = &row.children()[0];
        let reach = look(press, &styles);
        assert_eq!(drawn_px(reach.size.height), Some(44.));
        assert_eq!(
            (drawn_px(reach.margin.top), drawn_px(reach.margin.bottom)),
            (Some(-4.), Some(-4.))
        );
        let control = interactivity(press);
        assert_eq!(control.role, Some(Role::Button));
        assert!(control.focusable && control.on_click.is_some());
        assert_eq!(
            control.active.and_then(|active| styles[active].opacity),
            Some(0.6)
        );
        let face = look(&press.children()[0], &styles);
        assert_eq!(face.size.height, Some(rem(36.).into()));
        assert_eq!(face.min_size.width, Some(rem(44.).into()));
        assert_eq!(face.padding.left, Some(rem(12.).into()));
        assert_eq!(face.text.font_size, Some(TOUCH.secondary.size.into()));
    }

    #[test]
    fn under_a_pointer_a_small_button_is_the_same_button() {
        let theme = Theme::light();
        let save = || button("save", "Save", &POINTER, &theme, |_, _, _| {});
        assert_eq!(
            format!("{:?}", lower_styled(save().small())),
            format!("{:?}", lower_styled(save()))
        );
    }

    #[test]
    fn a_busy_button_drops_its_click_and_says_it_is_busy() {
        let theme = Theme::light();
        let busy = |ladder: &Ladder| {
            let save = button("save", "Save", ladder, &theme, |_, _, _| {});
            lower_styled(save.kind(Kind::Primary).busy(true))
        };
        let (node, styles) = busy(&TOUCH);
        assert_eq!(faults(&node), []);
        let control = interactivity(&node);
        assert!(control.on_click.is_none() && !control.focusable);
        assert_eq!(control.aria.disabled, Some(true));
        assert!(control.aria.busy);
        let circle = turning_glyph(&node).expect("the circle turns beside the label");
        assert_eq!(
            look(circle, &styles).text.color,
            Some(theme.primary_foreground)
        );
        let ground = |node: &wire::Node, styles| look(&node.children()[0], styles).background;
        assert_eq!(ground(&node, &styles), Some(theme.primary.into()));
        let (node, styles) = busy(&POINTER);
        let control = interactivity(&node);
        assert!(control.on_click.is_none() && control.aria.busy);
        let circle = turning_glyph(&node).expect("the circle turns beside the label");
        assert_eq!(
            look(circle, &styles).text.color,
            Some(theme.primary_foreground)
        );
        assert_eq!(ground(&node, &styles), Some(theme.faint.into()));
    }

    #[test]
    fn a_busy_sheet_row_shows_the_mark_and_takes_no_press() {
        let theme = Theme::light();
        let row = |busy: bool| {
            let remove = sheet_row("remove", "Removing", &TOUCH, &theme, |_, _, _| {});
            lower_styled(remove.danger().busy(busy))
        };
        let (idle, _) = row(false);
        assert!(interactivity(&idle).on_click.is_some());
        assert!(turning_glyph(&idle).is_none());
        let (busy, styles) = row(true);
        let control = interactivity(&busy);
        assert!(control.on_click.is_none() && !control.focusable && control.aria.busy);
        let circle = turning_glyph(&busy).expect("the circle turns beside the words");
        assert_eq!(look(circle, &styles).text.color, Some(theme.danger));
    }

    fn turning_glyph(node: &wire::Node) -> Option<&wire::Node> {
        let repeats = node
            .interactivity()
            .and_then(|interactivity| interactivity.motion.as_ref())
            .is_some_and(|motion| motion.repeat.is_some());
        match repeats {
            true => node.children().first(),
            false => node.children().iter().find_map(turning_glyph),
        }
    }

    fn field_node(node: &wire::Node) -> Option<&wire::Node> {
        match node {
            wire::Node::Field { .. } => Some(node),
            _ => node.children().iter().find_map(field_node),
        }
    }

    #[test]
    fn a_fields_problem_makes_its_control_invalid_and_says_why() {
        let theme = Theme::light();
        let text = crate::TextField::new("ada");
        let said = |node: wire::Node| {
            assert_eq!(faults(&node), []);
            let Some(wire::Node::Field { options, .. }) = field_node(&node) else {
                panic!("a field: {node:?}")
            };
            (options.invalid, options.description.clone())
        };
        let refused = (Some(wire::Invalid::True), Some("Too long.".to_owned()));
        let line = || {
            field(crate::Input::new("name", &text, "Name"), &TOUCH, &theme)
                .label("Name")
                .caption("Up to 32 letters.")
        };
        assert_eq!(
            said(lower(line())),
            (None, Some("Up to 32 letters.".to_owned()))
        );
        assert_eq!(said(lower(line().problem("Too long."))), refused);
        let lines = || {
            field(
                crate::Textarea::new("about", &text, "About"),
                &TOUCH,
                &theme,
            )
        };
        assert_eq!(said(lower(lines())), (None, None));
        assert_eq!(said(lower(lines().problem("Too long."))), refused);
    }

    #[test]
    fn clear_stands_inside_the_field_and_takes_no_width_from_it() {
        let theme = Theme::light();
        for ladder in [&TOUCH, &POINTER] {
            for value in ["", "주", "주문"] {
                let text = crate::TextField::new(value);
                let input = crate::Input::new("search", &text, "Search");
                let clear = (!value.is_empty()).then(|| {
                    icon_button(
                        "clear",
                        icon("x", ladder.icon),
                        "Clear",
                        ladder,
                        &theme,
                        |_, _, _| {},
                    )
                });
                let built = field(input, ladder, &theme)
                    .lead("search")
                    .with_clear(clear);
                let (node, styles) = lower_styled(built);
                assert_eq!(faults(&node), []);
                let [control, _, place] = node.children()[0].children() else {
                    panic!("the field, magnifier and room for Clear: {node:?}");
                };
                let room = ladder.hit + space::XXS;
                assert_eq!(look(control, &styles).padding.right, Some(room.into()));
                let side = look(place, &styles);
                assert_eq!(side.position, Some(gpui::Position::Absolute));
                assert_eq!(side.inset.right, Some(px(0.).into()));
                if value.is_empty() {
                    assert!(place.children().is_empty());
                    continue;
                }
                let button = &place.children()[0];
                let action = interactivity(button);
                assert!(action.occlude && action.focusable && action.on_click.is_some());
                let style = look(button, &styles);
                let size = if ladder.touch {
                    style.size
                } else {
                    style.min_size
                };
                assert_eq!(size.width, Some(ladder.hit.into()));
                assert_eq!(size.height, Some(ladder.hit.into()));
            }
        }
    }

    #[test]
    fn a_fields_problem_thickens_its_edge_and_keeps_its_text_in_place() {
        let theme = Theme::light();
        let text = crate::TextField::new("ada");
        let control = |built: Field<crate::Input>| {
            let (node, styles) = lower_styled(built);
            look(field_node(&node).expect("a field"), &styles)
        };
        let key = || field(crate::Input::new("key", &text, "Key"), &TOUCH, &theme);
        let calm = control(key());
        assert_eq!(calm.border_widths.left, Some(px(1.).into()));
        assert_eq!(calm.padding.left, Some(rem(12.).into()));
        let refused = control(key().problem("Too long."));
        assert_eq!(refused.border_widths.left, Some(px(2.).into()));
        assert_eq!(refused.border_color, Some(theme.danger));
        assert_eq!(refused.padding.left, Some(rem(11.).into()));
        assert_eq!(
            control(key().lead("search")).padding.left,
            Some(rem(38.).into())
        );
        let mono = control(key().mono());
        assert_eq!(mono.text.font_family, Some(fonts::FAMILY_MONO.into()));
        assert_eq!(mono.text.font_size, Some(TOUCH.secondary.size.into()));
    }

    #[test]
    fn a_field_that_takes_nothing_is_grey_and_one_that_waits_for_its_words_looks_as_ever() {
        let theme = Theme::light();
        let text = crate::TextField::new("");
        let input = || crate::Input::new("params", &text, "Params");
        let drawn = |built: Field<crate::Input>| {
            let (node, styles) = lower_styled(built);
            let control = field_node(&node).expect("a field");
            let wire::Node::Field { options, .. } = control else {
                panic!("a field: {control:?}")
            };
            let look = look(control, &styles);
            let ink = look.text.color;
            (options.disabled, look.background, look.border_color, ink)
        };
        let (_, ground, edge, ink) = drawn(field(input(), &TOUCH, &theme));
        let waits = drawn(field(input().disabled(true), &TOUCH, &theme));
        assert_eq!(waits, (true, ground, edge, ink));
        let grey = Some(theme.surface_raised.into());
        let shut = drawn(field(input(), &TOUCH, &theme).shut());
        assert_eq!(shut, (true, grey, Some(theme.border), Some(theme.muted)));
    }

    #[test]
    fn a_field_with_a_glyph_has_no_ground_of_its_own_to_hide_it() {
        let theme = Theme::light();
        let text = crate::TextField::new("");
        let key = || field(crate::Input::new("key", &text, "Key"), &POINTER, &theme);
        let ground = |node: &wire::Node, styles: &wire::Styles| look(node, styles).background;
        let (plain, styles) = lower_styled(key());
        let control = field_node(&plain).expect("a field");
        assert_eq!(ground(control, &styles), Some(theme.background.into()));
        let (led, styles) = lower_styled(key().lead("search"));
        let control = field_node(&led).expect("a field");
        let clear = Hsla::transparent_black();
        assert_eq!(ground(control, &styles), Some(clear.into()));
        let boxed = &led.children()[0];
        assert_eq!(ground(boxed, &styles), Some(theme.background.into()));
    }

    #[test]
    fn under_a_pointer_a_field_is_the_desktops_control() {
        let theme = Theme::light();
        let text = crate::TextField::new("");
        let built = field(crate::Input::new("name", &text, "Name"), &POINTER, &theme);
        let (node, styles) = lower_styled(built.label("Name"));
        assert_eq!(faults(&node), []);
        let control = look(field_node(&node).expect("a field"), &styles);
        assert_eq!(control.min_size.height, Some(POINTER.control.into()));
        assert_eq!(control.text.font_size, Some(POINTER.body.size.into()));
    }

    #[test]
    fn a_rows_words_are_its_title_over_its_caption_one_apart() {
        let theme = Theme::light();
        for ladder in [&TOUCH, &POINTER] {
            let words = row_words(row_title("Ada", ladder, &theme))
                .child(row_caption("#42", ladder, &theme));
            let (words, styles) = lower_styled(words);
            assert_eq!(look(&words, &styles).gap.height, Some(rem(1.).into()));
            let [title, caption] = words.children() else {
                panic!("a title and a caption: {words:?}")
            };
            let (title, caption) = (look(title, &styles), look(caption, &styles));
            assert_eq!(title.text.font_size, Some(ladder.body.size.into()));
            assert_eq!(title.text.color, Some(theme.foreground));
            assert_eq!(caption.text.font_size, Some(ladder.secondary.size.into()));
            assert_eq!(caption.text.color, Some(theme.muted));
            let (glyph, styles) = lower_styled(chevron(ladder, &theme));
            let glyph = look(&glyph, &styles);
            assert_eq!(glyph.size.height, Some(ladder.icon_row.into()));
            assert_eq!(glyph.text.color, Some(theme.faint));
        }
    }

    #[test]
    fn a_sheet_title_is_a_level_2_heading_in_title_medium() {
        let theme = Theme::light();
        let (head, styles) = lower_styled(sheet_title("add", "Add an agent", &TOUCH, &theme));
        assert_eq!(faults(&head), []);
        let title = &head.children()[0];
        let heading = interactivity(title);
        assert_eq!(heading.role, Some(Role::Heading));
        assert_eq!(heading.aria.level, Some(2));
        let look = look(title, &styles);
        assert_eq!(look.text.font_size, Some(TOUCH.title.size.into()));
        assert_eq!(look.text.font_weight, Some(FontWeight::MEDIUM));
    }

    #[test]
    fn form_verbs_keep_the_kinds_their_caller_built() {
        let theme = Theme::light();
        let verbs = |cancel_kind: Kind, verb_kind: Kind| {
            let (row, styles) = lower_styled(form_verbs(
                button("cancel", "Cancel", &TOUCH, &theme, |_, _, _| {}).kind(cancel_kind),
                button("add", "Add", &TOUCH, &theme, |_, _, _| {}).kind(verb_kind),
            ));
            let [cancel, rest] = row.children() else {
                panic!("Cancel, then the verb's column: {row:?}")
            };
            assert_eq!(look(rest, &styles).flex_grow, Some(1.));
            let plate = |button: &wire::Node| {
                let gives = |part: &&wire::Node| {
                    part.interactivity()
                        .is_some_and(|part| part.motion.is_some())
                };
                let plate = button.children().iter().find(gives);
                plate.map(|plate| look(plate, &styles))
            };
            (
                plate(cancel).and_then(|plate| plate.border_color),
                plate(&rest.children()[0]).and_then(|plate| plate.background),
            )
        };
        assert_eq!(
            verbs(Kind::Quiet, Kind::Primary),
            (None, Some(theme.primary.into()))
        );
        assert_eq!(
            verbs(Kind::Outline, Kind::Outline),
            (Some(theme.border_strong), None)
        );
    }

    #[test]
    fn under_touch_a_sheet_rows_hint_trails_and_its_danger_shows() {
        let theme = Theme::light();
        let destroys = true;
        let (row, styles) = lower_styled(
            sheet_row("delete", "Delete", &TOUCH, &theme, |_, _, _| {})
                .icon("trash")
                .hint("3 files")
                .when(destroys, SheetRow::danger),
        );
        let control = interactivity(&row);
        assert_eq!(control.role, Some(Role::Button));
        assert!(control.focusable && control.on_click.is_some());
        assert_eq!(faults(&row), []);
        assert_eq!(
            look(&row, &styles).size.height,
            Some(TOUCH.sheet_row.into())
        );
        let [glyph, label, hint] = row.children() else {
            panic!("a glyph, a label and a hint: {row:?}")
        };
        assert_eq!(look(glyph, &styles).text.color, Some(theme.danger));
        assert_eq!(look(label, &styles).text.color, Some(theme.danger));
        let hint = look(hint, &styles);
        assert_eq!(hint.text.color, Some(theme.muted));
        assert_eq!(hint.text.font_size, Some(TOUCH.secondary.size.into()));
    }

    #[test]
    fn a_sheet_row_says_what_its_label_means_under_it_and_grows_with_it() {
        let theme = Theme::light();
        let about = "Every new message, in every thread too";
        let all = sheet_row("all", "All", &TOUCH, &theme, |_, _, _| {}).about(about);
        let (row, styles) = lower_styled(all);
        assert_eq!(faults(&row), []);
        let size = look(&row, &styles);
        assert_eq!(
            (size.size.height, size.min_size.height),
            (None, Some(TOUCH.sheet_row.into()))
        );
        let [words] = row.children() else {
            panic!("the words alone: {row:?}")
        };
        let [label, about] = words.children() else {
            panic!("a label over what it means: {words:?}")
        };
        assert_eq!(
            look(label, &styles).text.font_size,
            Some(TOUCH.body.size.into())
        );
        let about = look(about, &styles);
        assert_eq!(about.text.color, Some(theme.muted));
        assert_eq!(about.text.line_clamp, Some(2));
    }

    #[test]
    fn under_a_pointer_a_sheet_row_is_a_row_tall_and_does_not_dim() {
        let theme = Theme::light();
        let copy = sheet_row("copy", "Copy", &POINTER, &theme, |_, _, _| {}).hint("⌘C");
        let (row, styles) = lower_styled(copy);
        assert_eq!(faults(&row), []);
        assert_eq!(
            look(&row, &styles).size.height,
            Some(POINTER.sheet_row.into())
        );
        assert_eq!(interactivity(&row).active, None);
    }

    #[test]
    fn a_strip_is_the_strip_tall_under_a_finger_and_at_least_that_under_a_pointer() {
        let theme = Theme::light();
        let bar = |ladder: &Ladder| {
            let bar = composite("pages", Role::TabList, "Pages").build();
            let files = tab("files", "Files", true, ladder, &theme, |_, _, _| {});
            let (node, styles) =
                lower_styled(strip(bar, ladder, &theme).child(item(files, Role::Tab, true)));
            assert_eq!(faults(&node), []);
            look(&node, &styles)
        };
        let touch = bar(&TOUCH);
        assert_eq!(touch.size.height, Some(rem(44.).into()));
        assert_eq!(touch.border_widths.bottom, Some(px(1.).into()));
        let pointer = bar(&POINTER);
        assert_eq!(pointer.size.height, None);
        assert_eq!(pointer.min_size.height, Some(POINTER.strip.into()));
    }

    #[test]
    fn under_touch_an_empty_state_centres_its_glyph_over_its_words() {
        let theme = Theme::light();
        let (empty, styles) = lower_styled(empty_state(
            "none",
            "users",
            "No accounts",
            "Nothing yet.",
            &TOUCH,
            &theme,
        ));
        assert_eq!(faults(&empty), []);
        let state = look(&empty, &styles);
        assert_eq!(state.align_items, Some(gpui::AlignItems::Center));
        assert_eq!(state.padding.top, Some(rem(40.).into()));
        assert_eq!(state.padding.left, Some(rem(32.).into()));
        let glyph = look(&empty.children()[0], &styles);
        assert_eq!(glyph.size.height, Some(rem(28.).into()));
        assert_eq!(glyph.text.color, Some(theme.faint));
    }

    #[test]
    fn under_a_pointer_an_empty_state_is_its_words_alone() {
        let theme = Theme::light();
        let (empty, _) = lower_styled(empty_state(
            "none",
            "users",
            "No accounts",
            "Nothing yet.",
            &POINTER,
            &theme,
        ));
        assert_eq!(faults(&empty), []);
        assert_eq!(empty.children().len(), 2);
    }

    #[test]
    fn under_touch_a_refused_read_is_an_alert_whose_retry_reaches_8_past_it() {
        let theme = Theme::light();
        let notice = refused("rooms", "The node refused.", &TOUCH, &theme, |_, _, _| {});
        let (screen, styles) = lower_styled(div().w(px(360.)).child(notice));
        assert_eq!(faults(&screen), []);
        crate::testing::assert_fits(&screen, &styles, &[], 360., &TOUCH);
        let notice = &screen.children()[0];
        let alert = interactivity(notice);
        assert_eq!(alert.role, Some(Role::Alert));
        assert_eq!(alert.aria.live, Some(wire::Live::Assertive));
        let retry = &notice.children()[2];
        let control = interactivity(retry);
        assert!(control.focusable && control.on_click.is_some());
        let reach = look(retry, &styles);
        assert_eq!(drawn_px(reach.size.height), Some(46.));
        assert_eq!(
            (drawn_px(reach.margin.top), drawn_px(reach.margin.left)),
            (Some(-8.), Some(-8.))
        );
        assert_eq!(reach.padding.left, Some(rem(16.).into()));
    }

    #[test]
    fn under_touch_the_kits_medium_roles_ask_for_500() {
        let theme = Theme::light();
        let weight = |(node, styles): (wire::Node, wire::Styles)| {
            styles[node.style().expect("a styled node")]
                .text
                .font_weight
        };
        let medium = Some(FontWeight::MEDIUM);
        let label = |kind: Kind| {
            weight(lower_styled(
                button("save", "Save", &TOUCH, &theme, |_, _, _| {}).kind(kind),
            ))
        };
        assert_eq!(label(Kind::Outline), medium);
        assert_eq!(label(Kind::Quiet), None);
        let tag = |ladder: &Ladder| {
            weight(lower_styled(badge(
                "n",
                "3",
                ladder,
                theme.foreground,
                theme.surface,
            )))
        };
        assert_eq!(tag(&TOUCH), medium);
        let chosen = |ladder: &Ladder| {
            let (node, styles) = lower_styled(segmented(
                "mode",
                "Mode",
                ladder,
                &theme,
                Some(1),
                [("a".into(), "A".into()), ("b".into(), "B".into())],
                |_, _, _| {},
            ));
            let picked = node.children()[2].clone();
            [
                weight((node.children()[1].clone(), styles.clone())),
                weight((picked, styles)),
            ]
        };
        assert_eq!(chosen(&TOUCH), [None, medium]);
        assert_eq!(chosen(&POINTER), [None, None]);
        let retry = |ladder: &Ladder| {
            let (node, styles) = lower_styled(refused("feed", "No.", ladder, &theme, |_, _, _| {}));
            weight((node.children()[2].clone(), styles))
        };
        assert_eq!(retry(&TOUCH), medium);
        assert_eq!(retry(&POINTER), medium);
    }

    #[test]
    fn a_segmented_choice_is_a_radio_group_with_its_name() {
        let theme = Theme::light();
        let node = lower(segmented(
            "format",
            "Object format",
            &POINTER,
            &theme,
            Some(0),
            [("sha1".into(), "SHA-1".into())],
            |_, _, _| {},
        ));
        let group = interactivity(&node);
        assert_eq!(group.role, Some(Role::RadioGroup));
        assert_eq!(group.aria.label.as_deref(), Some("Object format"));
        assert!(group.focusable && group.on_key_down.is_some());
        assert_eq!(faults(&node), []);
    }

    #[test]
    fn a_box_around_a_field_is_marked_one_pixel_inside_its_edge_while_focus_is_within() {
        let theme = Theme::light();
        let field = field_focus_within(div().id("box").border_1(), &theme, |lit| lit.h_auto());
        let (node, styles) = lower_styled(field);
        assert_eq!(
            interactivity(&node).tab_stop,
            Some(false),
            "the field in it is the stop"
        );
        let lit = interactivity(&node)
            .focus_within
            .map(|style| styles[style].clone())
            .expect("a look while focus is within");
        assert_eq!(lit.border_color, Some(theme.accent));
        assert_eq!(lit.size.height, Some(gpui::Length::Auto));
        let marks: Vec<_> = lit
            .box_shadow
            .iter()
            .flatten()
            .map(|shadow| (shadow.spread_radius, shadow.inset))
            .collect();
        assert_eq!(marks, [(px(1.), true)]);
        assert_ne!(
            lit,
            focus_ring(theme.accent),
            "a field is marked thinner than a control's ring"
        );
    }

    #[test]
    fn a_button_the_keys_stand_on_in_a_list_is_edged_as_its_own_focus_edges_it() {
        let theme = Theme::light();
        let drawn = |ladder: &Ladder, kind, small: bool, lit| {
            let made = button("board", "Delivery", ladder, &theme, |_, _, _| {});
            let made = made.kind(kind).item(true).lit(lit);
            let made = match small {
                true => made.small(),
                false => made,
            };
            let (node, styles) = lower_styled(made);
            assert!(!interactivity(&node).focusable, "the list holds the focus");
            let boxed = match small & ladder.touch {
                true => node.children()[0].style(),
                false => node.style(),
            };
            let style = styles[boxed.expect("a styled button")].clone();
            (style.border_color, style.box_shadow)
        };
        for (ladder, small) in [(&POINTER, true), (&TOUCH, true), (&TOUCH, false)] {
            let (edge, _) = drawn(ladder, Kind::Outline, small, true);
            assert_eq!(edge, Some(theme.accent));
            let (edge, _) = drawn(ladder, Kind::Outline, small, false);
            assert_ne!(edge, Some(theme.accent));
        }
        let (edge, ring) = drawn(&POINTER, Kind::Quiet, false, true);
        let focus = focus_ring(theme.accent);
        assert_eq!((edge, ring), (focus.border_color, focus.box_shadow));
    }

    #[test]
    fn a_quiet_button_gains_no_box_as_it_goes_off() {
        let theme = Theme::light();
        for (ladder, small) in [(&POINTER, false), (&TOUCH, false), (&TOUCH, true)] {
            let is_boxed = |kind, enabled| {
                let made = button("who", "Change", ladder, &theme, |_, _, _| {});
                let made = made.kind(kind).enabled(enabled);
                let made = match small {
                    true => made.small(),
                    false => made,
                };
                let drawn = format!("{:?}", lower_styled(made).0);
                drawn.contains("plate")
            };
            assert!(is_boxed(Kind::Outline, false));
            assert!(!is_boxed(Kind::Quiet, true) && !is_boxed(Kind::Quiet, false));
        }
    }

    #[test]
    fn a_focusable_node_shows_the_focus_ring_unless_it_draws_its_own() {
        let theme = Theme::light();
        let shown = |element: crate::AnyElement| {
            let (node, styles) = lower_styled(element);
            node.interactivity()
                .and_then(|interactivity| interactivity.focus_visible)
                .map(|style| styles[style].clone())
        };
        let quiet = button("undo", "Undo", &POINTER, &theme, |_, _, _| {}).kind(Kind::Quiet);
        assert_eq!(
            shown(quiet.into_any_element()),
            Some(focus_ring(theme.accent))
        );
        let edged = |color: Hsla, across: f32, over: f32| {
            let style = StyleRefinement::default()
                .border(px(2.))
                .border_color(color);
            Some(style.px(px(across)).py(px(over)))
        };
        let plain = button("save", "Save", &POINTER, &theme, |_, _, _| {});
        assert_eq!(shown(plain.into_any_element()), edged(theme.accent, 7., 3.));
        let ink = button("send", "Send", &POINTER, &theme, |_, _, _| {}).kind(Kind::Primary);
        assert_eq!(
            shown(ink.into_any_element()),
            edged(theme.primary_foreground, 6., 2.)
        );
        let own = div()
            .id("menu")
            .focusable()
            .focus_visible(|style| style.opacity(0.5));
        assert_eq!(
            shown(own.into_any_element()),
            Some(StyleRefinement::default().opacity(0.5))
        );
        let still = div().id("box").child("text");
        assert_eq!(shown(still.into_any_element()), None);
        let frame = focus_shown(div().id("frame").focusable(), &theme, |style| {
            style.shadow_lg()
        });
        let shown = shown(frame.into_any_element()).unwrap();
        assert_eq!(shown.border_color, Some(theme.accent));
        let shadows = shown.box_shadow.unwrap();
        assert_eq!(shadows.len(), 3);
        assert_eq!(shadows[0], ring_shadow(theme.accent, 2., true));
    }

    #[test]
    fn a_switch_that_is_on_reports_toggled_true() {
        let theme = Theme::light();
        for (on, toggled) in [(true, Toggled::True), (false, Toggled::False)] {
            let node = lower(switch(
                "dark",
                "Dark",
                on,
                true,
                &POINTER,
                &theme,
                |_, _, _| {},
            ));
            let control = interactivity(&node);
            assert_eq!(control.role, Some(Role::Switch));
            assert_eq!(control.aria.toggled, Some(toggled));
            assert_eq!(control.aria.selected, None);
            assert_eq!(faults(&node), []);
        }
    }

    #[test]
    fn a_control_keeps_its_press_from_a_pressable_row_around_it() {
        let theme = Theme::light();
        for ladder in [&POINTER, &TOUCH] {
            let segments = segmented(
                "mode",
                "Mode",
                ladder,
                &theme,
                Some(0),
                [("a".into(), "A".into())],
                |_, _, _| {},
            );
            let card = LinkCard {
                link: "duck://net-1/@ducktape-industries/task/7",
                label: Some("Mend the door"),
                caption: Some("Task · 7"),
                standing: None,
                unfolded: false,
                shows: LinkShows::Framed(|_| px(300.)),
                arriving: false,
                slim: false,
            };
            let link = link_card("link", card, ladder, &theme, |_, _, _| {}, |_, _, _| {});
            let controls = [
                lower(link),
                lower(refused(
                    "read",
                    "It was refused",
                    ladder,
                    &theme,
                    |_, _, _| {},
                )),
                lower(button("go", "Go", ladder, &theme, |_, _, _| {})),
                lower(tab("files", "Files", true, ladder, &theme, |_, _, _| {})),
                lower(switch(
                    "dark",
                    "Dark",
                    true,
                    true,
                    ladder,
                    &theme,
                    |_, _, _| {},
                )),
                lower(checkbox(
                    "also",
                    "Also",
                    true,
                    true,
                    ladder,
                    &theme,
                    |_, _, _| {},
                )),
                lower(segments),
            ];
            for control in controls {
                let presses = presses_in(&control);
                assert!(!presses.is_empty(), "{control:?}");
                assert!(presses.iter().all(|keeps| *keeps), "{control:?}");
            }
        }
    }

    fn presses_in(node: &wire::Node) -> Vec<bool> {
        let own = node.interactivity().filter(|it| it.on_click.is_some());
        let own = own.map(|it| it.consumes_click);
        let beneath = node.children().iter().flat_map(presses_in);
        own.into_iter().chain(beneath).collect()
    }

    #[test]
    fn a_ticked_checkbox_reports_toggled_true() {
        let theme = Theme::light();
        for (on, toggled) in [(true, Toggled::True), (false, Toggled::False)] {
            let node = lower(checkbox(
                "also",
                "Also send to the channel",
                on,
                true,
                &POINTER,
                &theme,
                |_, _, _| {},
            ));
            let control = interactivity(&node);
            assert_eq!(control.role, Some(Role::CheckBox));
            assert_eq!(control.aria.toggled, Some(toggled));
            assert_eq!(faults(&node), []);
        }
    }

    #[test]
    fn the_picked_segment_reports_toggled_true_and_is_the_active_one() {
        let theme = Theme::light();
        let node = lower(segment("sha1".into(), true, &POINTER, &theme, |_, _, _| {}));
        let control = interactivity(&node);
        assert_eq!(control.role, Some(Role::RadioButton));
        assert_eq!(control.aria.toggled, Some(Toggled::True));
        assert_eq!(control.aria.selected, None);
        assert!(!control.focusable);
        let group = lower(segmented(
            "format",
            "Object format",
            &POINTER,
            &theme,
            Some(1),
            [
                ("sha256".into(), "SHA-256".into()),
                ("sha1".into(), "SHA-1".into()),
            ],
            |_, _, _| {},
        ));
        let claims: Vec<bool> = group
            .children()
            .iter()
            .skip(1)
            .map(|segment| interactivity(segment).aria.active_descendant)
            .collect();
        assert_eq!(claims, [false, true]);
    }

    #[test]
    fn under_touch_segments_share_a_36_box_and_press_through_a_44_hit() {
        let theme = Theme::light();
        let (node, styles) = lower_styled(segmented(
            "mode",
            "Mode",
            &TOUCH,
            &theme,
            Some(1),
            [("a".into(), "A".into()), ("b".into(), "B".into())],
            |_, _, _| {},
        ));
        let style = |node: &wire::Node| styles[node.style().expect("a styled node")].clone();
        for (segment, chosen) in node.children()[1..].iter().zip([false, true]) {
            let look = style(segment);
            assert_eq!(look.size.height, Some(rem(34.).into()));
            assert_eq!(look.flex_grow, Some(1.));
            assert_eq!(look.flex_basis, Some(gpui::Length::Auto));
            assert_eq!(look.text.font_size, Some(TOUCH.secondary.size.into()));
            assert_eq!(look.text.line_height, TOUCH.secondary.line.map(Into::into));
            assert_eq!(segment.interactivity().and_then(|i| i.on_click), None);
            let press = segment.children().last().expect("the press");
            let control = interactivity(press);
            assert_eq!(control.role, Some(Role::RadioButton));
            assert_eq!(control.aria.toggled, Some(chosen.into()));
            assert_eq!(control.aria.active_descendant, chosen);
            assert!(control.on_click.is_some() && !control.focusable);
            let inset = style(press).inset;
            assert_eq!(
                (drawn_px(inset.top), drawn_px(inset.bottom)),
                (Some(-5.), Some(-5.))
            );
            assert_eq!(
                (inset.left, inset.right),
                (Some(rem(0.).into()), Some(rem(0.).into()))
            );
        }
        assert_eq!(faults(&node), []);
        crate::testing::assert_fits(&node, &styles, &[], 360., &TOUCH);
    }

    #[test]
    fn under_touch_a_tab_spans_its_strip_and_underlines_the_chosen_one_above_the_hairline() {
        let theme = Theme::light();
        let strip = |chosen: bool| {
            let tab = item(
                tab("files", "Files", chosen, &TOUCH, &theme, |_, _, _| {}),
                Role::Tab,
                chosen,
            );
            let bar = div()
                .id("bar")
                .h(TOUCH.strip)
                .flex()
                .border_b_1()
                .child(tab);
            lower_styled(bar)
        };
        let (bar, styles) = strip(true);
        crate::testing::assert_fits(&bar, &styles, &[], 360., &TOUCH);
        let tab = &bar.children()[0];
        let look = &styles[tab.style().expect("a styled tab")];
        assert_eq!(look.size.height, Some(rem(44.).into()));
        assert_eq!(look.padding.bottom, Some(px(1.).into()));
        assert_eq!(look.padding.left, Some(rem(10.).into()));
        assert_eq!(look.text.font_size, Some(TOUCH.body.size.into()));
        assert_eq!(look.text.font_weight, Some(FontWeight::MEDIUM));
        assert_eq!(look.text.color, Some(theme.foreground));
        assert_eq!(look.border_widths.bottom, None);
        let control = interactivity(tab);
        assert_eq!((control.hover, control.active), (None, None));
        let underline = &styles[tab.children()[1].style().expect("the underline")];
        assert_eq!(underline.position, Some(gpui::Position::Absolute));
        assert_eq!(
            (
                underline.inset.left,
                underline.inset.right,
                underline.inset.bottom
            ),
            (
                Some(rem(10.).into()),
                Some(rem(10.).into()),
                Some(px(1.).into())
            )
        );
        assert_eq!(underline.size.height, Some(px(2.).into()));
        assert_eq!(underline.background, Some(theme.foreground.into()));
        let (bar, styles) = strip(false);
        let tab = &bar.children()[0];
        assert_eq!(
            styles[tab.style().expect("a styled tab")].text.color,
            Some(theme.muted)
        );
        assert_eq!(tab.children().len(), 1, "no underline");
    }

    #[test]
    fn what_is_pressed_dims_under_a_finger_and_not_under_a_pointer() {
        let theme = Theme::light();
        let dim = |ladder: &Ladder| {
            let ada = row("ada", ladder, &theme).role(Role::Button).focusable();
            let (node, styles) = lower_styled(pressed(ada, ladder).on_click(|_, _, _| {}));
            interactivity(&node)
                .active
                .and_then(|active| styles[active].opacity)
        };
        assert_eq!(dim(&TOUCH), Some(0.6));
        assert_eq!(dim(&POINTER), None);
    }

    #[test]
    fn an_icon_button_told_it_is_on_says_so_and_as_an_item_leaves_the_tab_order() {
        let theme = Theme::light();
        let cell = || icon_button("react", "👍", "React with 👍", &TOUCH, &theme, |_, _, _| {});
        let node = lower(cell());
        assert_eq!(interactivity(&node).aria.toggled, None);
        assert!(interactivity(&node).focusable);
        let node = lower(cell().toggled(true).item(true));
        let control = interactivity(&node);
        assert_eq!(control.aria.toggled, Some(Toggled::True));
        assert!(!control.focusable && control.aria.active_descendant);
        assert!(control.on_click.is_some());
    }

    #[test]
    fn a_section_heads_trailing_child_sits_after_its_label() {
        let theme = Theme::light();
        let (head, styles) = lower_styled(section_head("keys", "Keys", &TOUCH, &theme).child("3"));
        let look = &styles[head.style().expect("a styled head")];
        assert_eq!(look.text.font_size, Some(TOUCH.secondary.size.into()));
        assert_eq!(look.text.color, Some(theme.muted));
        assert_eq!(look.justify_content, None);
        let [label, count] = head.children() else {
            panic!("the label and the count: {head:?}")
        };
        assert_eq!(
            styles[label.style().expect("a styled label")].flex_grow,
            Some(1.)
        );
        assert!(
            matches!(count, wire::Node::Text(wire::TextNode { content, .. }) if content.as_str() == "3"),
            "{count:?}"
        );
        let (head, styles) =
            lower_styled(section_head("keys", "Keys", &POINTER, &theme).child("3"));
        assert_eq!(
            styles[head.style().expect("a styled head")].justify_content,
            Some(gpui::JustifyContent::SpaceBetween)
        );
    }

    #[test]
    fn a_flush_sentence_starts_each_line_at_the_paragraph_edge() {
        let theme = Theme::dark();
        for ladder in [&TOUCH, &POINTER] {
            for flush in [false, true] {
                let title = button(
                    "work",
                    "Open the work\nand read the question",
                    ladder,
                    &theme,
                    |_, _, _| {},
                )
                .kind(Kind::Quiet)
                .wraps();
                let (face, styles) = lower_styled(if flush { title.flush() } else { title });
                let row = &styles[face.style().unwrap()];
                let label = face.children().last().unwrap();
                let words = &styles[label.style().unwrap()];
                assert_eq!(
                    row.justify_content,
                    (!flush).then_some(gpui::JustifyContent::Center)
                );
                assert_eq!(
                    words.text.text_align,
                    (!flush).then_some(gpui::TextAlign::Center)
                );
            }
        }
    }

    #[test]
    fn a_button_is_a_toggle_only_once_told_it_is_selected() {
        let theme = Theme::light();
        let plain = lower(button("save", "Save", &POINTER, &theme, |_, _, _| {}));
        assert_eq!(interactivity(&plain).aria.toggled, None);
        for (selected, toggled) in [(true, Toggled::True), (false, Toggled::False)] {
            let node =
                lower(button("tree", "Tree", &POINTER, &theme, |_, _, _| {}).selected(selected));
            let control = interactivity(&node);
            assert_eq!(control.role, Some(Role::Button));
            assert_eq!(control.aria.toggled, Some(toggled));
            assert_eq!(control.aria.selected, None);
        }
    }

    #[test]
    fn a_checked_button_keeps_its_name_in_its_middle_and_a_check_before_it_while_it_is_on() {
        let theme = Theme::light();
        for ladder in [&POINTER, &TOUCH] {
            for (on, toggled) in [(true, Toggled::True), (false, Toggled::False)] {
                let snap = button("snap", "Snap to grid", ladder, &theme, |_, _, _| {});
                let (node, styles) = lower_styled(snap.small().checked(on));
                assert_eq!(faults(&node), []);
                assert_eq!(interactivity(&node).aria.toggled, Some(toggled));
                let face = match ladder.touch {
                    true => &node.children()[0],
                    false => &node,
                };
                let [_, before, label, after] = face.children() else {
                    panic!("a plate, a place, the label and a place: {face:?}")
                };
                assert!(format!("{label:?}").contains("Snap to grid"));
                let side = |place| look(place, &styles).size.width;
                assert_eq!(side(before), Some(ladder.icon_row.into()));
                assert_eq!(side(after), side(before));
                let is_checked = |place| format!("{place:?}").contains("icons/check.svg");
                assert_eq!((is_checked(before), is_checked(after)), (on, false));
            }
        }
    }

    #[derive(Default, serde::Serialize, serde::Deserialize)]
    struct Panes {
        moved: Vec<f32>,
        edged: Vec<f32>,
    }

    impl crate::View for Panes {
        const NAME: &'static str = "Panes";
        fn new(_: &mut Window, _: &mut crate::Context<Self>) -> Self {
            Self::default()
        }
    }

    impl crate::Render for Panes {
        fn render(&mut self, _: &mut Window, cx: &mut crate::Context<Self>) -> impl IntoElement {
            let theme = Theme::light();
            div()
                .child(divider(
                    "panes-resize",
                    "Resize the list",
                    |_, _| Held::before(200., 100., 400.),
                    &theme,
                    cx,
                    |panes: &mut Self, width| panes.moved.push(width),
                ))
                .child(edge(
                    "panes-edge",
                    "Resize the pane",
                    |_, _| Some(Held::after(120., 0., 600.)),
                    &theme,
                    cx,
                    |panes: &mut Self, dy, _| panes.edged.push(dy),
                ))
        }
    }

    #[test]
    fn a_divider_is_a_named_focusable_splitter_the_arrows_move() {
        let mut cx = crate::testing::TestAppContext::new();
        let panes = cx.open::<Panes>();
        let node = cx.find("panes-resize").expect("the divider").clone();
        let handle = interactivity(&node);
        assert_eq!(handle.role, Some(Role::Splitter));
        assert_eq!(handle.aria.label.as_deref(), Some("Resize the list"));
        assert_eq!(handle.aria.orientation, Some(gpui::Orientation::Vertical));
        assert!(handle.focusable && handle.tab_stop == Some(true));
        assert_eq!(faults(&node), []);
        cx.simulate_focus("panes-resize");
        for keystroke in ["left", "right", "shift-left", "shift-right", "up", "a"] {
            cx.simulate_key_down("panes-resize", keystroke);
        }
        cx.simulate_drag("panes-resize", 5., 0.);
        cx.simulate_drag("panes-resize", 900., 0.);
        panes.read(|panes| assert_eq!(panes.moved, [192., 208., 168., 232., 205., 400.]));
    }

    #[test]
    fn an_edge_is_a_named_focusable_splitter_up_and_down_move() {
        let mut cx = crate::testing::TestAppContext::new();
        let panes = cx.open::<Panes>();
        let node = cx.find("panes-edge").expect("the edge").clone();
        let handle = interactivity(&node);
        assert_eq!(handle.role, Some(Role::Splitter));
        assert_eq!(handle.aria.label.as_deref(), Some("Resize the pane"));
        assert_eq!(handle.aria.orientation, Some(gpui::Orientation::Horizontal));
        assert!(handle.focusable && handle.tab_stop == Some(true));
        assert_eq!(faults(&node), []);
        cx.simulate_focus("panes-edge");
        for keystroke in ["up", "down", "shift-up", "shift-down", "left", "a"] {
            cx.simulate_key_down("panes-edge", keystroke);
        }
        cx.simulate_drag("panes-edge", 0., 5.);
        panes.read(|panes| assert_eq!(panes.edged, [-8., 8., -32., 32., 5.]));
    }

    #[test]
    fn a_divider_and_an_edge_hand_the_host_the_pane_they_hold() {
        let mut cx = crate::testing::TestAppContext::new();
        let _ = cx.open::<Panes>();
        let held = |cx: &crate::testing::TestAppContext, name: &str| match cx.find(name) {
            Some(crate::wire::Node::ResizeHandle { hold, .. }) => *hold,
            _ => panic!("{name} is a resize handle"),
        };
        let hold = |side, axis, size, min, max| {
            Some(crate::wire::ResizeHold {
                side,
                axis,
                size,
                min,
                max,
            })
        };
        use crate::wire::{HoldAxis, HoldSide};
        assert_eq!(
            held(&cx, "panes-resize"),
            hold(HoldSide::Before, HoldAxis::Width, 200., 100., 400.)
        );
        assert_eq!(
            held(&cx, "panes-edge"),
            hold(HoldSide::After, HoldAxis::Height, 120., 0., 600.)
        );
    }

    #[derive(Default, serde::Serialize, serde::Deserialize)]
    struct Format {
        picked: usize,
    }

    impl crate::View for Format {
        const NAME: &'static str = "Format";
        fn new(_: &mut Window, _: &mut crate::Context<Self>) -> Self {
            Self::default()
        }
    }

    impl crate::Render for Format {
        fn render(&mut self, _: &mut Window, cx: &mut crate::Context<Self>) -> impl IntoElement {
            segmented(
                "format",
                "Object format",
                &POINTER,
                &Theme::light(),
                Some(self.picked),
                [
                    ("sha256".into(), "SHA-256".into()),
                    ("sha1".into(), "SHA-1".into()),
                ],
                cx.processor(|view: &mut Self, index, _, cx| {
                    view.picked = index;
                    cx.notify();
                }),
            )
        }
    }

    #[test]
    fn the_mark_slides_under_the_words_of_every_choice() {
        let mut cx = crate::testing::TestAppContext::new();
        cx.open::<Format>();
        let slides = |node: &wire::Node| {
            let motion = node.interactivity().and_then(|held| held.motion.as_ref());
            motion.is_some_and(|motion| motion.moves.is_some())
        };
        let marks = |node: &wire::Node| node.children().iter().filter(|held| slides(held)).count();
        for (pressed, at) in [("sha1", 1), ("sha256", 0)] {
            cx.simulate_click(pressed);
            let [ground, choices @ ..] = cx.root().children() else {
                panic!("a ground, then the choices over it")
            };
            let grounds: Vec<_> = ground.children().iter().map(marks).collect();
            assert_eq!(grounds[at], 2, "the mark came under {pressed}");
            assert_eq!(grounds[1 - at], 0);
            assert_eq!(choices.iter().map(marks).sum::<usize>(), 0);
        }
    }

    #[test]
    fn the_ground_under_a_choice_is_as_large_as_the_choice() {
        let theme = Theme::light();
        let narrow = |ladder| Ladder {
            narrow: true,
            ..ladder
        };
        for ladder in [POINTER, TOUCH, narrow(POINTER), narrow(TOUCH)] {
            let choices = [("a".into(), "Everyone".into()), ("b".into(), "Me".into())];
            let (group, styles) = lower_styled(segmented(
                "who",
                "Who",
                &ladder,
                &theme,
                Some(1),
                choices,
                |_, _, _| {},
            ));
            let [ground, choices @ ..] = group.children() else {
                panic!("a ground, then the choices over it")
            };
            for (under, over) in ground.children().iter().zip(choices) {
                let mut shown = look(over, &styles);
                shown.border_color = None;
                shown.text.color = None;
                shown.mouse_cursor = None;
                assert_eq!(look(under, &styles), shown);
            }
            let row = [&group, ground].map(|node| {
                let look = look(node, &styles);
                (look.display, look.flex_wrap, look.align_items)
            });
            assert_eq!(row[0], row[1]);
        }
    }

    #[test]
    fn a_segmented_choice_checks_the_next_choice_on_an_arrow() {
        let mut cx = crate::testing::TestAppContext::new();
        let format = cx.open::<Format>();
        cx.simulate_focus("format");
        cx.simulate_key_down("format", "right");
        format.read(|view| assert_eq!(view.picked, 1));
        assert_eq!(
            interactivity(cx.find("sha1").expect("the picked segment"))
                .aria
                .toggled,
            Some(Toggled::True)
        );
        cx.simulate_key_down("format", "right");
        format.read(|view| assert_eq!(view.picked, 0));
        cx.simulate_click("sha1");
        format.read(|view| assert_eq!(view.picked, 1));
    }

    thread_local! {
        static SILENT: std::cell::RefCell<(Vec<usize>, Vec<usize>)> = Default::default();
    }

    #[derive(Default, serde::Serialize, serde::Deserialize)]
    struct Picker {
        silent: bool,
        role: Option<Role>,
        horizontal: bool,
        columns: Option<usize>,
        cells: Option<(usize, usize)>,
        wrap: bool,
        active: usize,
        count: usize,
        moved: Vec<usize>,
        moved_cell: Vec<usize>,
        pressed: Vec<usize>,
        pressed_cells: Vec<Option<usize>>,
        link: bool,
        moves_only: bool,
    }

    impl crate::View for Picker {
        const NAME: &'static str = "Picker";
        const CAPABILITIES: &'static [crate::methods::Capability] =
            &[crate::methods::Capability::Link];
        fn new(_: &mut Window, _: &mut crate::Context<Self>) -> Self {
            Self {
                role: Some(Role::ListBox),
                count: 3,
                ..Self::default()
            }
        }
    }

    impl crate::Render for Picker {
        fn render(&mut self, _: &mut Window, cx: &mut crate::Context<Self>) -> impl IntoElement {
            let role = self.role.unwrap_or(Role::ListBox);
            let mut list = composite("picker", role, "Pick one")
                .active(self.active, self.count)
                .on_move(cx.processor(|view: &mut Self, index, _, cx| {
                    if view.silent {
                        return SILENT.with_borrow_mut(|log| log.0.push(index));
                    }
                    view.moved.push(index);
                    view.active = index;
                    cx.notify();
                }))
                .on_press(cx.listener(|view: &mut Self, press: &Press, _, cx| {
                    if view.silent {
                        return SILENT.with_borrow_mut(|log| log.1.push(press.index));
                    }
                    view.pressed.push(press.index);
                    view.pressed_cells.push(press.cell);
                    cx.notify();
                }));
            if self.moves_only {
                list.on_press = None;
            }
            if self.horizontal {
                list = list.orientation(Orientation::Horizontal);
            }
            if let Some(columns) = self.columns {
                list = list.grid(columns);
            }
            if let Some((cell, _)) = self.cells {
                list = list.cells(cell).on_move_cell(cx.processor(
                    |view: &mut Self, step: CellStep, _, cx| {
                        let (cell, cells) = view.cells.unwrap_or_default();
                        let to = step.land(cell, cells.saturating_sub(1));
                        if to == cell {
                            return;
                        }
                        view.cells = Some((to, cells));
                        cx.notify();
                        if view.silent {
                            return SILENT.with_borrow_mut(|log| log.0.push(to));
                        }
                        view.moved_cell.push(to);
                    },
                ));
            }
            if self.wrap {
                list = list.wrap();
            }
            let item_role = match role {
                Role::TabList => Role::Tab,
                Role::Grid => Role::GridCell,
                _ => Role::ListBoxOption,
            };
            let active = self.active;
            let link = self.link;
            let items = list.items();
            list.build()
                .children((0..self.count).map(move |index| {
                    let row = div()
                        .id(format!("pick-{index}"))
                        .child(format!("Choice {index}"));
                    let row = match item_role {
                        Role::GridCell => row,
                        _ => row.aria_selected(index == active),
                    };
                    let cell = items.item(index, row, item_role);
                    match item_role {
                        Role::GridCell => {
                            div().id(format!("row-{index}")).role(Role::Row).child(cell)
                        }
                        _ => cell,
                    }
                }))
                .when(link, |list| {
                    list.child(super::link(
                        "inside",
                        "block 12",
                        "duck://a/b",
                        &POINTER,
                        &Theme::light(),
                    ))
                })
        }
    }

    fn picker(
        set: impl FnOnce(&mut Picker),
    ) -> (crate::testing::TestAppContext, crate::Entity<Picker>) {
        let mut cx = crate::testing::TestAppContext::new();
        let picker = cx.open::<Picker>();
        cx.update(&picker, |view, _, cx| {
            set(view);
            cx.notify();
        });
        cx.run_until_parked();
        cx.simulate_focus("picker");
        (cx, picker)
    }

    fn found(cx: &crate::testing::TestAppContext, key: &str) -> wire::Interactivity {
        interactivity(cx.find(key).expect(key)).clone()
    }

    #[test]
    fn a_composite_is_one_tab_stop_whose_arrows_pick_its_items() {
        let (mut cx, picker) = picker(|_| {});
        let list = found(&cx, "picker");
        assert_eq!(list.role, Some(Role::ListBox));
        assert_eq!(list.aria.label.as_deref(), Some("Pick one"));
        assert_eq!(list.aria.orientation, Some(Orientation::Vertical));
        assert!(list.focusable && list.tab_stop == Some(true));
        assert!(list.on_key_down.is_some());
        for index in 0..3 {
            let row = found(&cx, &format!("pick-{index}"));
            assert!(!row.focusable && row.tab_stop.is_none());
            assert_eq!(row.aria.active_descendant, index == 0);
        }
        cx.simulate_key_down("picker", "down");
        assert!(found(&cx, "pick-1").aria.active_descendant);
        cx.simulate_key_down("picker", "end");
        cx.simulate_key_down("picker", "left");
        cx.simulate_key_down("picker", "enter");
        cx.simulate_key_down("picker", "home");
        cx.simulate_key_down("picker", "up");
        cx.simulate_key_down("picker", "space");
        cx.simulate_key_down("picker", "a");
        picker.read(|view| {
            assert_eq!(view.moved, [1, 2, 0]);
            assert_eq!(view.pressed, [2, 0]);
        });
    }

    #[test]
    fn a_click_on_an_item_presses_it_as_enter_does() {
        let (mut cx, picker) = picker(|_| {});
        cx.simulate_click("pick-2");
        picker.read(|view| {
            assert_eq!(view.pressed, [2]);
            assert_eq!(
                view.moved,
                Vec::<usize>::new(),
                "a press moves no cursor itself"
            );
        });
        cx.simulate_focus("picker");
        cx.simulate_key_down("picker", "enter");
        picker.read(|view| assert_eq!(view.pressed, [2, 0]));
    }

    #[test]
    fn a_click_on_an_item_of_a_composite_that_only_moves_picks_it_as_an_arrow_does() {
        let (mut cx, picker) = picker(|view| view.moves_only = true);
        cx.simulate_click("pick-2");
        picker.read(|view| {
            assert_eq!(view.moved, [2]);
            assert_eq!(view.active, 2);
        });
        cx.simulate_focus("picker");
        cx.simulate_key_down("picker", "up");
        cx.simulate_key_down("picker", "enter");
        picker.read(|view| {
            assert_eq!(view.moved, [2, 1]);
            assert_eq!(view.pressed, Vec::<usize>::new());
        });
    }

    #[test]
    fn a_link_inside_a_composite_keeps_its_press_from_it() {
        let (mut cx, picker) = picker(|view| view.link = true);
        cx.simulate_focus("inside");
        cx.simulate_key_down("inside", "space");
        cx.simulate_key_down("inside", "enter");
        picker.read(|view| assert_eq!(view.pressed, Vec::<usize>::new()));
        cx.simulate_click("inside");
        assert_eq!(
            cx.host().visited(crate::methods::LinkPlace::Here),
            ["duck://a/b"]
        );
        cx.simulate_focus("picker");
        cx.simulate_key_down("picker", "enter");
        picker.read(|view| assert_eq!(view.pressed, [0]));
    }

    #[test]
    fn a_key_from_a_node_inside_a_composite_leaves_its_items_alone() {
        let (mut cx, picker) = picker(|view| view.link = true);
        cx.simulate_focus("inside");
        for keystroke in ["down", "end", "up"] {
            cx.simulate_key_down("inside", keystroke);
        }
        picker.read(|view| assert_eq!(view.moved, Vec::<usize>::new()));
        cx.simulate_focus("picker");
        cx.simulate_key_down("picker", "down");
        picker.read(|view| assert_eq!(view.moved, [1]));
    }

    #[test]
    fn a_press_right_after_a_move_lands_on_the_item_moved_to() {
        SILENT.take();
        let (mut cx, _) = picker(|view| view.silent = true);
        cx.simulate_key_down("picker", "down");
        cx.simulate_key_down("picker", "enter");
        assert_eq!(SILENT.take(), (vec![1], vec![1]));
        let (mut cx, _) = picker(|view| {
            view.silent = true;
            view.role = Some(Role::Grid);
            view.cells = Some((0, 3));
            view.count = 2;
        });
        for keystroke in ["right", "right", "down", "right", "enter"] {
            cx.simulate_key_down("picker", keystroke);
        }
        assert_eq!(
            SILENT.take(),
            (vec![1, 2, 1], vec![1]),
            "a row move leaves the cell to the view, which keeps it here"
        );
    }

    #[test]
    fn a_focusable_control_as_an_item_leaves_the_tab_order_and_claims() {
        let theme = Theme::light();
        let cells = [
            (
                lower(button("compare", "Compare", &POINTER, &theme, |_, _, _| {}).item(true)),
                Role::Button,
            ),
            (
                lower(item(
                    link("activity", "block 12", "duck://a/b", &POINTER, &theme),
                    Role::Link,
                    true,
                )),
                Role::Link,
            ),
        ];
        for (cell, role) in cells {
            let control = interactivity(&cell);
            assert!(!control.focusable && control.tab_stop.is_none(), "{role:?}");
            assert!(control.aria.active_descendant && control.on_click.is_some());
            assert_eq!(control.role, Some(role));
        }
    }

    #[test]
    fn a_tab_list_wraps_and_a_list_box_stops() {
        let (mut cx, tabs) = picker(|view| {
            view.role = Some(Role::TabList);
            view.horizontal = true;
            view.wrap = true;
            view.active = 2;
        });
        assert_eq!(
            found(&cx, "picker").aria.orientation,
            Some(Orientation::Horizontal)
        );
        cx.simulate_key_down("picker", "right");
        cx.simulate_key_down("picker", "left");
        cx.simulate_key_down("picker", "down");
        tabs.read(|view| assert_eq!(view.moved, [0, 2]));
        let (mut cx, list) = picker(|view| view.active = 2);
        cx.simulate_key_down("picker", "down");
        cx.simulate_key_down("picker", "home");
        cx.simulate_key_down("picker", "up");
        list.read(|view| assert_eq!(view.moved, [0]));
    }

    #[test]
    fn a_modified_arrow_is_not_the_composites() {
        let (mut cx, list) = picker(|_| {});
        for keystroke in [
            "alt-down",
            "cmd-down",
            "shift-down",
            "ctrl-down",
            "ctrl-end",
        ] {
            cx.simulate_key_down("picker", keystroke);
        }
        cx.simulate_key_down("picker", "shift-enter");
        list.read(|view| assert!(view.moved.is_empty() && view.pressed.is_empty()));
    }

    #[test]
    fn a_grid_steps_a_row_by_its_columns_and_home_end_by_its_row() {
        let (mut cx, grid) = picker(|view| {
            view.role = Some(Role::Grid);
            view.columns = Some(3);
            view.count = 8;
            view.active = 4;
        });
        for keystroke in [
            "down",
            "up",
            "up",
            "down",
            "home",
            "end",
            "right",
            "left",
            "ctrl-home",
            "ctrl-end",
            "down",
            "end",
        ] {
            cx.simulate_key_down("picker", keystroke);
        }
        grid.read(|view| assert_eq!(view.moved, [7, 4, 1, 4, 3, 5, 6, 5, 0, 7]));
        assert!(found(&cx, "pick-7").aria.active_descendant);
    }

    #[test]
    fn a_grid_of_rows_with_their_own_cells_steps_cells_sideways_and_rows_up_and_down() {
        let (mut cx, grid) = picker(|view| {
            view.role = Some(Role::Grid);
            view.cells = Some((0, 3));
            view.count = 4;
            view.active = 1;
        });
        for keystroke in [
            "right",
            "right",
            "right",
            "down",
            "home",
            "left",
            "end",
            "up",
            "up",
            "up",
            "ctrl-end",
            "ctrl-home",
            "enter",
        ] {
            cx.simulate_key_down("picker", keystroke);
        }
        grid.read(|view| {
            assert_eq!(view.moved_cell, [1, 2, 0, 2]);
            assert_eq!(view.moved, [2, 1, 0, 3, 0]);
            assert_eq!(view.pressed, [0]);
            assert_eq!(
                view.pressed_cells,
                [None],
                "a key presses the cell the view keeps"
            );
        });
    }
}
