//! The composer as drawn: the mention menu, the host's text area, a
//! refusal's notice, the Restore banner and the toolbar. Every press and key goes through
//! [`Draft::handle`], which asks the host for the edits.

use super::draft::{Draft, MentionChoice, matching_choices};
use crate::attach::gallery::pictured;
use crate::shortcuts::FORMATS;
use crate::threads_open::Share;
use crate::words;
use conversations_contract::message::Attachment;
use gallery_view::{InPlace, PicturePlace, opens_in_place};
use std::collections::BTreeMap;
use std::rc::Rc;
use view::design::Ladder;
use view::pictures::Picture;
use view::prelude::*;
use view::{Deferred, Div, MouseButton, Rems, Stateful, wire};
use writing_view::{Format, FormatButton};

// What the composer hears: the host's text moved, a key it claimed went
// down, or a control was pressed (`bold`, `italic`, `code`, `code-block`, `link`,
// `quote`, `send`, `restore`, `mention:<token>`, `note-whole`, `note-dismiss`).
#[derive(Clone, Debug)]
pub enum Event {
    Changed(wire::TextChange),
    Key(wire::keyboard::KeyState, bool),
    Action(String),
    // files let go for this draft, which the host holds
    Dropped(Vec<Picked>),
    // what attaches was pressed, here in the window
    Attach((f32, f32)),
}

/// What the view does after the draft handled an event: nothing more, or
/// the send the draft put in `submitted`.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Updated,
    /// Nothing the composer draws moved: the host already shows the text it changed.
    Unchanged,
    Action(String),
}

const PHOTO: Rems = design::rem(66.);
const CLOSE: Rems = design::rem(20.);
const CLOSE_MARK: Rems = design::rem(12.);
const CLOSE_OUT: Rems = design::rem(8.);
const NAMED: Rems = design::rem(280.);
const HAIRLINE: Pixels = px(1.);

/// What the conversation draws for its composer: a voice's chips by file, the strip one is said
/// into, the tools beside its own, the mentions drawn in the text and the picture seen whole.
pub struct Pieces<'a> {
    pub ladder: design::Ladder,
    pub(crate) share: Share,
    pub(crate) up_to_messages: bool,
    pub shows: view::file_preview::Shows,
    pub chips: BTreeMap<u64, AnyElement>,
    pub strip: Option<AnyElement>,
    pub tools: Vec<AnyElement>,
    pub tokens: Vec<(String, Div)>,
    pub(crate) seen: Option<PicturePlace<'a>>,
    /// The ground under it is another's, and so is the room round it: the microphone gives its place to
    /// Send there once there is something to send.
    pub(crate) is_bare: bool,
}

pub type Handle<V> = Rc<dyn Fn(&mut V, Event, &mut Window, &mut Context<V>)>;
/// A press on a composer control.
pub type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;
pub(crate) type Presses = Rc<dyn Fn(&str, &mut Window, &mut App)>;

impl Draft {
    /// Runs `event` on the draft under the composer `key`, asking the host
    /// for the edits it needs through `window`.
    pub fn handle(
        &mut self,
        event: Event,
        key: &str,
        choices: &[MentionChoice],
        window: &mut Window,
    ) -> Outcome {
        let tag = match event {
            Event::Changed(change) => {
                // Ordinary typing is already in the bound field. While a clear is pending the
                // listener also changes the field a snapshot keeps, even if the buttons stay put.
                let before = self.field.unsent().clone();
                if let Some(asked) = self.changed(&change) {
                    window.dispatch(self.field.asks(format!("{key}/editor"), asked));
                }
                return match before == *self.field.unsent()
                    && self.drawn_as == Some(self.drawn(key))
                {
                    true => Outcome::Unchanged,
                    false => Outcome::Updated,
                };
            }
            Event::Key(key, repeat) => match self.key_tag(&key, repeat, choices, window.touch()) {
                Some(tag) => tag,
                None => return Outcome::Unchanged,
            },
            Event::Action(tag) => tag,
            Event::Dropped(_) | Event::Attach(_) => return Outcome::Updated,
        };
        let (edits, outcome) = self.act(&tag, &format!("{key}/editor"), choices);
        for edit in edits {
            window.dispatch(edit);
        }
        outcome
    }
}

/// The formats that stand over a selection, in this order.
const BAR: [Format; 5] = [
    Format::Bold,
    Format::Italic,
    Format::Code,
    Format::Link,
    Format::Quote,
];

/// How a composer lets its words go: a message at the arrow, an edit at Save beside its Cancel.
pub enum Commit {
    Send,
    Save { cancel: Click },
}

fn send_button(
    key: &str,
    can_send: bool,
    on_click: Option<Click>,
    ladder: &Ladder,
    theme: &Theme,
) -> design::IconButton<Click> {
    let takes_a_press = on_click.is_some();
    let on_click: Click = on_click.unwrap_or_else(|| Box::new(|_, _, _| {}));
    design::icon_button(
        ElementId::Name(format!("{key}/send").into()),
        design::icon(design::SENDS, ladder.icon),
        words::SEND,
        ladder,
        theme,
        on_click,
    )
    .filled(design::Woken::sends(can_send & takes_a_press))
    .enabled(takes_a_press)
    .told_on_hover()
    .size(design::size::CONTROL)
}

#[derive(IntoElement)]
struct ActionButton {
    id: ElementId,
    label: SharedString,
    primary: bool,
    on_click: Option<Click>,
}

impl RenderOnce for ActionButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let awake = self.on_click.is_some();
        let button = div()
            .id(self.id)
            .role(Role::Button)
            .aria_label(self.label.clone())
            .aria_disabled(!awake)
            .flex()
            .items_center()
            .justify_center()
            .h(design::size::CONTROL)
            .px(design::space::SM)
            .text_type(design::text::SECONDARY);
        let mut button = match self.primary {
            true => {
                let woken = design::Woken::sends(awake);
                let tone = theme.primary_foreground;
                button
                    .relative()
                    .children(design::wakes(woken, tone, self.label, &theme))
            }
            false => button
                .border_1()
                .border_color(theme.border)
                .bg(theme.surface)
                .text_color(theme.foreground)
                .child(self.label),
        };
        if let Some(on_click) = self.on_click {
            button = button.focusable().on_click(on_click);
            if self.primary {
                button = design::focus_shown_on_ink(button, &theme);
            }
        }
        button
    }
}

/// A press that acts on the draft. A pointer press focuses the control it
/// lands on, so the press hands the keys back to `editor` first: the
/// typing goes on where it was.
pub(crate) fn press<V: 'static>(
    editable: bool,
    tag: String,
    editor: &str,
    handle: &Handle<V>,
    cx: &Context<V>,
) -> Option<Click> {
    let presses = presses(editable, editor, handle, cx)?;
    Some(picks(&presses, tag))
}

pub(crate) fn to_channel<V: 'static>(
    draft: &Draft,
    key: &str,
    editable: bool,
    editor_id: &str,
    handle: &Handle<V>,
    cx: &Context<V>,
    ladder: &design::Ladder,
) -> Stateful<Div> {
    let toggle = press(editable, "to-channel".into(), editor_id, handle, cx);
    let enabled = toggle.is_some();
    let toggle: Click =
        toggle.unwrap_or_else(|| Box::new(|_: &ClickEvent, _: &mut Window, _: &mut App| {}));
    design::checkbox(
        ElementId::Name(format!("{key}/to-channel").into()),
        words::ALSO_TO_CHANNEL,
        draft.to_channel,
        enabled,
        ladder,
        cx.global::<Theme>(),
        toggle,
    )
}

fn format_bar<V: 'static>(
    draft: &Draft,
    key: &str,
    editable: bool,
    editor_id: &str,
    handle: &Handle<V>,
    cx: &Context<V>,
    ladder: &Ladder,
) -> Div {
    let pressed = draft.field.formats();
    let presses = presses(editable, editor_id, handle, cx);
    let mut bar = div().flex().items_center().gap(design::space::HAIR);
    for format in BAR {
        let tag = format.tag();
        bar = bar.child(FormatButton {
            id: ElementId::Name(format!("{key}/{tag}").into()),
            format,
            is_pressed: pressed.contains(&format),
            ladder: *ladder,
            on_click: presses.as_ref().map(|presses| picks(presses, tag.into())),
        });
    }
    bar
}

fn picks(presses: &Presses, tag: String) -> Click {
    let presses = presses.clone();
    Box::new(move |_: &ClickEvent, window: &mut Window, cx: &mut App| presses(&tag, window, cx))
}

pub(crate) fn presses<V: 'static>(
    editable: bool,
    editor: &str,
    handle: &Handle<V>,
    cx: &Context<V>,
) -> Option<Presses> {
    if !editable {
        return None;
    }
    let handle = handle.clone();
    let editor = ElementId::Name(editor.to_owned().into());
    Some(Rc::new(cx.listener(
        move |view: &mut V, tag: &str, window: &mut Window, cx: &mut Context<V>| {
            window.focus(editor.clone());
            handle(view, Event::Action(tag.to_owned()), window, cx);
            cx.notify();
        },
    )))
}

pub(crate) fn commits<V: 'static>(
    draft: &Draft,
    key: &str,
    editable: bool,
    editor_id: &str,
    handle: &Handle<V>,
    cx: &Context<V>,
) -> Option<Click> {
    let sendable = editable & draft.commit_enabled(key);
    let closes = sendable & draft.is_left_as_opened(key);
    if !closes {
        return press(sendable, "send".into(), editor_id, handle, cx);
    }
    let handle = handle.clone();
    Some(Box::new(cx.listener(
        move |view: &mut V, _: &ClickEvent, window, cx| {
            handle(view, Event::Action("send".into()), window, cx);
            cx.notify();
        },
    )))
}

/// A press on what attaches leaves the keys off the field: what it opens takes them.
pub(crate) fn attaches<V: 'static>(
    editable: bool,
    handle: &Handle<V>,
    cx: &Context<V>,
) -> Option<Click> {
    if !editable {
        return None;
    }
    let handle = handle.clone();
    Some(Box::new(cx.listener(
        move |view: &mut V, press: &ClickEvent, window, cx| {
            let at = press.position();
            handle(view, Event::Attach((at.x.into(), at.y.into())), window, cx);
            cx.notify();
        },
    )))
}

/// The host's text area over the draft: what it shows, what it claims,
/// its lines wrapping; each design sizes it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn editor<V: 'static>(
    draft: &Draft,
    key: &str,
    label: &str,
    placeholder: &str,
    editable: bool,
    choices: &[MentionChoice],
    touch: bool,
    handle: &Handle<V>,
    cx: &Context<V>,
) -> Textarea {
    let changed = handle.clone();
    let keyed = handle.clone();
    let id = ElementId::Name(key.to_owned().into());
    let mut area = writing_view::area(id, &draft.field, label)
        .placeholder(placeholder)
        .read_only(!editable)
        .on_change(
            cx.listener(move |view, change: &wire::TextChange, window, cx| {
                changed(view, Event::Changed(change.clone()), window, cx);
            }),
        );
    if editable {
        let formats = writing_view::claims(&FORMATS, cx);
        area = area
            .claims(draft.claims(choices, touch).into_iter().chain(formats))
            .on_key(cx.listener(move |view, key: &KeyDownEvent, window, cx| {
                let state = wire::keyboard::KeyState::from(&key.keystroke);
                let event = match writing_view::pressed(&FORMATS, &state, cx) {
                    Some(format) => Event::Action(format.tag().to_owned()),
                    None => Event::Key(state, key.is_held),
                };
                keyed(view, event, window, cx);
            }));
    }
    area
}

pub(crate) fn with_tokens(area: Textarea, tokens: Vec<(String, Div)>) -> Textarea {
    (tokens.into_iter()).fold(area, |area, (id, drawn)| area.token(id, drawn))
}

pub(crate) fn picks_a_name(presses: Presses) -> mention_view::Pick {
    Rc::new(move |token: &str, window: &mut Window, cx: &mut App| {
        presses(&format!("mention:{token}"), window, cx)
    })
}

fn mention_menu<V: 'static>(
    draft: &Draft,
    key: &str,
    editor: &str,
    editable: bool,
    choices: &[MentionChoice],
    handle: &Handle<V>,
    cx: &Context<V>,
) -> Option<Deferred> {
    let (sigil, partial) = draft.typed()?;
    let matches: Rc<[MentionChoice]> = matching_choices(choices, sigil, &partial)
        .into_iter()
        .cloned()
        .collect();
    let selected = draft.highlight.picked(matches.len())?;
    let pick = picks_a_name(presses(editable, editor, handle, cx)?);
    Some(mention_view::menu(
        key,
        matches,
        selected,
        pick,
        draft.highlight.scroll(),
        cx.global::<Theme>(),
    ))
}

#[allow(clippy::too_many_arguments)]
pub fn view<V: 'static, F: Fn(&mut V, Event, &mut Window, &mut Context<V>) + 'static>(
    draft: &Draft,
    key: &str,
    // what the field is, for assistive technology ("New message"); the
    // hint is what to write in it ("Message #general") and is drawn
    label: &str,
    hint: &str,
    commit: Commit,
    editable: bool,
    offers_channel: bool,
    choices: &[MentionChoice],
    pictures: &dyn Fn(&Attachment) -> Option<Picture>,
    pieces: Pieces<'_>,
    cx: &mut Context<V>,
    handle: F,
) -> impl IntoElement + use<V, F> {
    let handle: Handle<V> = Rc::new(handle);
    let ladder = pieces.ladder;
    let editor_id = super::draft::editor_id(key);
    let line_filling_a_control = rems(design::size::CONTROL.0 - design::space::XXS.0 * 2.);
    let editor = editor(
        draft, &editor_id, label, hint, editable, choices, false, &handle, cx,
    )
    .walks(mention_view::list(key));
    let editor = match pieces.up_to_messages {
        true => editor.claim_at(wire::Edge::Start, crate::shortcuts::up()),
        false => editor,
    };
    let editor = with_tokens(editor, pieces.tokens)
        .min_h(design::size::CONTROL)
        .py(design::space::XXS)
        .text_type(design::text::BODY)
        .line_height(line_filling_a_control);
    let mut rows: Vec<AnyElement> = Vec::new();
    rows.extend(quote_preview(draft, key, &handle, cx));

    let menu = mention_menu(draft, key, &editor_id, editable, choices, &handle, cx);
    rows.extend(menu.map(IntoElement::into_any_element));
    let takes_files = !super::Target::edits(key);
    let chips = chips(
        draft,
        key,
        editable,
        &handle,
        cx,
        &ladder,
        pictures,
        (pieces.shows, pieces.seen),
        pieces.chips,
    );
    let field_row = rows.len();

    if draft.offers_what_was_not_sent() {
        rows.push(
            div()
                .flex()
                .items_center()
                .gap(design::space::SM)
                .p(design::space::SM)
                .bg(cx.global::<Theme>().danger_soft)
                .text_color(cx.global::<Theme>().danger)
                .child(div().flex_1().child(words::UNSENT))
                .child(ActionButton {
                    id: ElementId::Name(format!("{key}/restore").into()),
                    label: words::RESTORE.into(),
                    primary: false,
                    on_click: press(editable, "restore".into(), &editor_id, &handle, cx),
                })
                .into_any_element(),
        );
    }

    let tick = offers_channel.then(|| {
        to_channel(draft, key, editable, &editor_id, &handle, cx, &ladder)
            .self_start()
            .min_w_0()
            .text_type(ladder.body)
            .text_color(cx.global::<Theme>().muted)
    });

    let mut controls = div()
        .id(ElementId::Name(format!("{key}/controls").into()))
        .flex_none()
        .flex()
        .items_center()
        .gap(design::space::HAIR)
        .h(design::size::CONTROL);
    if takes_files {
        let attach = attaches(editable, &handle, cx);
        let theme = cx.global::<Theme>();
        let clip = design::icon("paperclip", design::text::BODY.size);
        let control = tool_control(key, "attach", clip, words::ATTACH, attach, theme);
        controls = controls.child(control);
    }
    let speaks = pieces.is_bare && !pieces.tools.is_empty() && !draft.holds_something();
    if speaks || !pieces.is_bare {
        controls = controls.children(pieces.tools);
    }
    let selects = draft.field.selects();
    let formats = (selects & draft.note.is_empty()).then(|| {
        let theme = cx.global::<Theme>();
        format_bar(draft, key, editable, &editor_id, &handle, cx, &ladder)
            .id(ElementId::Name(format!("{key}/formats").into()))
            .role(Role::Toolbar)
            .aria_label(say!(format))
            .absolute()
            .bottom_full()
            .left_0()
            .mb(design::space::XXS)
            .p(design::space::XXS)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .shadow_md()
    });
    let commits = commits(draft, key, editable, &editor_id, &handle, cx);
    let editor = pieces.share.of(editor);
    let around = Around::default();
    let within = text_and_files(key, editor, pieces.strip, chips, around, pieces.share);
    let theme = cx.global::<Theme>();
    let field = match commit {
        Commit::Send => {
            if !speaks {
                let send = send_button(key, draft.can_send(), commits, &ladder, theme);
                controls = controls.child(send);
            }
            let row = div()
                .flex()
                .items_end()
                .gap(design::space::SM)
                .child(design::beside(within))
                .child(controls.ml_auto());
            design::wraps(row, &ladder)
        }
        Commit::Save { cancel } => {
            let actions = controls
                .gap(design::space::SM)
                .child(ActionButton {
                    id: ElementId::Name(format!("{key}/cancel").into()),
                    label: words::CANCEL.into(),
                    primary: false,
                    on_click: Some(cancel),
                })
                .child(ActionButton {
                    id: ElementId::Name(format!("{key}/send").into()),
                    label: words::SAVE.into(),
                    primary: true,
                    on_click: commits,
                });
            let words = within
                .flex_none()
                .pb(design::space::LG)
                .border_b_1()
                .border_color(theme.border);
            div()
                .flex()
                .flex_col()
                .gap(design::space::LG)
                .child(words)
                .child(actions)
        }
    };
    rows.insert(field_row, field.into_any_element());
    if let Some(tick) = tick {
        rows.insert(field_row + 1, tick.into_any_element());
    }

    let notice = (!draft.note.is_empty()).then(|| {
        let dismiss = press(true, "note-dismiss".into(), &editor_id, &handle, cx);
        let shown = refusal(key, &draft.note, dismiss, cx.global::<Theme>());
        design::goes_once_read(draft.note.clone(), shown, note_goes(&handle, cx))
    });
    let theme = *cx.global::<Theme>();
    let column = match pieces.is_bare {
        true => bare_box(draft, key, label),
        false => field_box(draft, key, label, theme.faint, &theme).p(design::space::SM),
    };
    let column = column
        .relative()
        .gap(design::space::XXS)
        .children(rows)
        .children(formats)
        .children(crate::heard::told_of_the_draft(draft, key, cx));
    let column = match takes_files {
        true => column
            .on_file_drop(dropped(&handle, cx))
            .file_drag_over(move |style| style.border_color(theme.primary).bg(theme.accent_soft)),
        false => column,
    };
    under_what_was_refused(key, notice).child(column)
}

/// The note over the field gone by itself: the keys stay where they are.
pub(crate) fn note_goes<V: 'static>(
    handle: &Handle<V>,
    cx: &Context<V>,
) -> impl Fn(&(), &mut Window, &mut App) + 'static + use<V> {
    let handle = handle.clone();
    cx.listener(move |view: &mut V, _: &(), window, cx| {
        handle(view, Event::Action("note-dismiss".into()), window, cx);
        cx.notify();
    })
}

pub(crate) fn under_what_was_refused(
    key: &str,
    refused: Option<impl IntoElement>,
) -> Stateful<Div> {
    let part = |name: &str| ElementId::Name(format!("{key}/{name}").into());
    div()
        .id(part("composer"))
        .flex()
        .flex_col()
        .child(design::unfolded(part("refused"), refused).flex_none())
}

fn refusal(key: &str, note: &str, dismiss: Option<Click>, theme: &Theme) -> Div {
    let theme = *theme;
    let said = SharedString::from(note.to_owned());
    let notice = div()
        .id(ElementId::Name(format!("{key}/note").into()))
        .max_w_full()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .px(design::space::SM)
        .py(design::space::XXS)
        .border_1()
        .border_color(theme.danger)
        .bg(theme.danger_soft)
        .shadow_md()
        .text_type(design::text::BODY)
        .text_color(theme.danger)
        .role(Role::Button)
        .aria_label(said.clone())
        .focusable()
        .child(div().min_w(px(0.)).child(said))
        .child(
            div()
                .flex_none()
                .child(design::icon("x", design::text::BODY.size)),
        );
    let notice = match dismiss {
        Some(dismiss) => notice.on_click(dismiss),
        None => notice,
    };
    div().flex().pb(design::space::XXS).child(notice)
}

/// What a field stands in where the ground under it is another's.
pub(crate) fn bare_box(draft: &Draft, key: &str, label: &str) -> Stateful<Div> {
    let focused = key.to_owned();
    div()
        .id(ElementId::Name(format!("{key}/box").into()))
        .role(Role::Group)
        .aria_label(label.to_owned())
        .flex()
        .flex_col()
        .on_mouse_down(MouseButton::Left, move |_, window, _| {
            super::draft::focus(window, &focused)
        })
        .when_some(draft.box_focus.as_ref(), |within, focus| {
            within.track_focus(focus).tab_stop(false)
        })
}

pub(crate) fn field_box(
    draft: &Draft,
    key: &str,
    label: &str,
    edge: Hsla,
    theme: &Theme,
) -> Stateful<Div> {
    bare_box(draft, key, label)
        .border_1()
        .border_color(edge)
        .bg(theme.background)
        .when(draft.box_focus.is_some(), |within| {
            design::field_focus_within(within, theme, |lit| lit)
        })
}

/// What a field leaves clear between its edge and its files.
#[derive(Clone, Copy, Default)]
pub(crate) struct Around {
    pub(crate) over: Rems,
    pub(crate) beside: Rems,
}

fn close_reach(ladder: &Ladder) -> Rems {
    CLOSE_OUT + design::hit_reach(CLOSE, ladder)
}

pub(crate) fn text_and_files(
    key: &str,
    field: impl IntoElement<Element: Styled>,
    strip: Option<AnyElement>,
    files: Option<Stateful<Div>>,
    around: Around,
    share: Share,
) -> Div {
    let files = files.map(|files| files.flex_none().pt(around.over).px(around.beside));
    let text = div()
        .id(ElementId::Name(format!("{key}/text").into()))
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .child(field.into_element().flex_none())
        .children(strip);
    div()
        .flex()
        .flex_col()
        .children(files)
        .child(share.of(text))
}

// Files the host holds, let go over what takes them, to `handle`.
pub(crate) fn dropped<V: 'static>(
    handle: &Handle<V>,
    cx: &Context<V>,
) -> impl Fn(&Vec<Picked>, &mut Window, &mut App) + 'static {
    let handle = handle.clone();
    cx.listener(move |view: &mut V, files: &Vec<Picked>, window, cx| {
        handle(view, Event::Dropped(files.clone()), window, cx);
        cx.notify();
    })
}

// A toolbar control that hands the view `tag`: the host's picker, armoring.
pub(crate) fn tool_control(
    key: &str,
    tag: &str,
    glyph: impl IntoElement,
    label: Words,
    on_click: Option<Click>,
    theme: &Theme,
) -> Stateful<Div> {
    let theme = *theme;
    let mut control = div()
        .id(ElementId::Name(format!("{key}/{tag}").into()))
        .role(Role::Button)
        .aria_label(label)
        .aria_disabled(on_click.is_none())
        .flex()
        .items_center()
        .justify_center()
        .size(design::size::CONTROL)
        .text_color(theme.muted)
        .child(glyph);
    if let Some(on_click) = on_click {
        control = control
            .hover(move |style| style.bg(theme.surface_raised).text_color(theme.foreground))
            .focusable()
            .on_click(on_click);
    }
    control
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn chips<V: 'static>(
    draft: &Draft,
    key: &str,
    editable: bool,
    handle: &Handle<V>,
    cx: &Context<V>,
    ladder: &Ladder,
    pictures: &dyn Fn(&Attachment) -> Option<Picture>,
    (shows, seen): (view::file_preview::Shows, Option<PicturePlace<'_>>),
    mut drawn: BTreeMap<u64, AnyElement>,
) -> Option<Stateful<Div>> {
    let files: Vec<_> = draft.attachments.iter().filter(|file| !file.sent).collect();
    if files.is_empty() {
        return None;
    }
    let theme = *cx.global::<Theme>();
    let editor_id = super::draft::editor_id(key);
    let presses = presses(editable, &editor_id, handle, cx);
    let count = files.len();
    let chips = files.into_iter().map(|file| {
        if let Some(chip) = drawn.remove(&file.id) {
            return div()
                .flex_none()
                .max_w_full()
                .child(chip)
                .into_any_element();
        }
        let tag = format!("remove:{}", file.id);
        let chip = Chip {
            id: format!("{key}/file/{}", file.id),
            file,
            remove: presses.as_ref().map(|presses| picks(presses, tag)),
            takes: (!super::Target::edits(key)).then(|| Box::new(dropped(handle, cx)) as Takes),
            ladder,
            theme: &theme,
        };
        match file.is_picture(shows) {
            true => {
                let kept = file.read_as().and_then(pictures);
                let photo = pictured(file.photo.as_ref(), kept.as_ref()).map(|(photo, _)| {
                    let place = PicturePlace {
                        files: key,
                        which: file.id,
                    };
                    (photo, place.holds(seen), sees(file.id, handle, cx))
                });
                chip.picture(draft.went.before(file, cx), photo)
            }
            false => chip.named(),
        }
        .into_any_element()
    });
    let total = div()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(say!(count_of_files, count));
    let files = div()
        .id(format!("{key}/files"))
        .flex_none()
        .max_h(PHOTO + close_reach(ladder) + design::space::MD)
        .overflow_y_scroll()
        .pr(design::bar_room(ladder.touch))
        .flex()
        .flex_wrap()
        .content_start()
        .items_start()
        .gap(design::space::MD)
        .children(chips);
    Some(
        div()
            .id(format!("{key}/attachments"))
            .w_full()
            .flex()
            .flex_col()
            .gap(design::space::XS)
            .child(total)
            .child(files),
    )
}

fn sees<V: 'static>(id: u64, handle: &Handle<V>, cx: &Context<V>) -> Click {
    let handle = handle.clone();
    Box::new(cx.listener(move |view, _: &ClickEvent, window, cx| {
        handle(view, Event::Action(format!("see:{id}")), window, cx)
    }))
}

type Takes = Box<dyn Fn(&Vec<Picked>, &mut Window, &mut App)>;

struct Chip<'a> {
    id: String,
    file: &'a super::Attaching,
    remove: Option<Click>,
    takes: Option<Takes>,
    ladder: &'a Ladder,
    theme: &'a Theme,
}

impl Chip<'_> {
    fn part(&self, name: &str) -> ElementId {
        ElementId::Name(format!("{}/{name}", self.id).into())
    }

    fn status(&self) -> (String, Hsla, bool) {
        let (file, theme) = (self.file, self.theme);
        match (file.failed(), file.progress()) {
            (Some(why), _) => (why.to_owned(), theme.danger, false),
            (None, Some(progress)) => (words::uploading(progress), theme.muted, false),
            (None, None) if file.rests() => (words::size(file.size), theme.muted, false),
            (None, None) => (words::UPLOADING.to_owned(), theme.muted, true),
        }
    }

    fn picture(
        mut self,
        was: Option<design::Sent>,
        photo: Option<(view::Img, InPlace, Click)>,
    ) -> Stateful<Div> {
        let (said, _, _) = self.status();
        let (photo, sees) = photo
            .map(|(photo, place, sees)| (self.photo(photo, place), sees))
            .unzip();
        let failed = self.file.failed().map(str::to_owned);
        let covered = match failed {
            Some(_) => Vec::new(),
            None => design::covered(self.file.went(), was, self.theme),
        };
        let takes = self.takes.take();
        let keeps_its_press_from_the_field = |picture: Stateful<Div>| {
            let picture = picture.block_mouse_except_scroll();
            picture.when_some(takes, |picture, takes| picture.on_file_drop(takes))
        };
        let picture = div().id(self.part("picture"));
        let picture = match sees {
            Some(sees) => picture
                .role(Role::Button)
                .aria_label(format!("{}: {said}", words::open(&self.file.name)))
                .focusable()
                .focus_visible(|style| style.border_2().border_color(self.theme.accent))
                .on_click(sees)
                .when(self.ladder.touch, keeps_its_press_from_the_field),
            None => picture
                .role(Role::Image)
                .aria_label(format!("{}: {said}", self.file.name)),
        };
        let picture = picture
            .relative()
            .flex_none()
            .size(PHOTO)
            .overflow_hidden()
            .bg(self.theme.surface_raised)
            .when(failed.is_some(), |picture| {
                picture.border_1().border_color(self.theme.danger)
            })
            .children(photo)
            .children(covered);
        let why = failed.map(|why| {
            div()
                .id(self.part("status"))
                .w(NAMED)
                .max_w_full()
                .text_type(self.ladder.secondary)
                .text_color(self.theme.danger)
                .child(why)
        });
        let reach = close_reach(self.ladder);
        let framed = div()
            .relative()
            .flex_none()
            .mt(reach)
            .mr(reach)
            .child(picture)
            .child(self.takes_out());
        div()
            .id(ElementId::Name(self.id.clone().into()))
            .flex()
            .flex_wrap()
            .items_start()
            .flex_none()
            .max_w_full()
            .child(framed)
            .children(why)
    }

    fn photo(&self, photo: view::Img, place: InPlace) -> Stateful<Div> {
        let stands = div().id(self.part("photo")).size_full();
        let photo = photo.size_full().object_fit(ObjectFit::Cover);
        match place {
            InPlace::Gone => stands,
            InPlace::Beside => stands.child(photo),
            InPlace::Named(name) => stands.motion(opens_in_place(name)).child(photo),
        }
    }

    fn takes_out(&mut self) -> Div {
        let removable = self.remove.is_some();
        let press = design::hit(self.part("remove"), CLOSE, CLOSE, HAIRLINE, self.ladder)
            .role(Role::Button)
            .aria_label(words::remove_file(&self.file.name))
            .aria_disabled(!removable);
        let press = match self.remove.take() {
            Some(remove) => press.focusable().consumes_click().on_click(remove),
            None => press,
        };
        div()
            .absolute()
            .top(-CLOSE_OUT)
            .right(-CLOSE_OUT)
            .flex()
            .items_center()
            .justify_center()
            .size(CLOSE)
            .rounded_full()
            .border_1()
            .border_color(self.theme.border_strong)
            .bg(self.theme.background)
            .text_color(self.theme.foreground)
            .child(design::icon("x", CLOSE_MARK))
            .child(press)
    }

    fn named(mut self) -> Stateful<Div> {
        let (status, tone, waits) = self.status();
        let (file, theme) = (self.file, self.theme);
        let edge = match file.failed() {
            Some(_) => theme.danger,
            None => theme.border,
        };
        let named = div()
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .child(
                div()
                    .text_type(self.ladder.secondary)
                    .child(file.name.clone()),
            )
            // said whole, wrapping: why a file failed is always read in full
            .child({
                let line = div()
                    .id(self.part("status"))
                    .text_type(self.ladder.secondary)
                    .text_color(tone)
                    .child(status);
                match waits {
                    true => design::spinner_after(line, theme),
                    false => line,
                }
            });
        let share = file.progress().map(|(sent, all)| {
            let fill = match file.failed() {
                Some(_) => theme.danger,
                None => theme.foreground,
            };
            design::bar(
                self.part("progress"),
                format!("{}: {}", file.name, words::UPLOADING),
                sent as f32 / all.max(1) as f32,
                fill,
                theme,
            )
        });
        let remove = self.remove.take();
        let removable = remove.is_some();
        let remove: Click = remove.unwrap_or_else(|| Box::new(|_, _, _| {}));
        let remove = design::icon_button(
            self.part("remove"),
            design::icon("x", self.ladder.icon),
            words::remove_file(&file.name),
            self.ladder,
            theme,
            remove,
        )
        .enabled(removable);
        let row = div()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .pl(design::space::SM)
            .child(named)
            .child(remove);
        div()
            .id(ElementId::Name(self.id.clone().into()))
            .flex()
            .flex_col()
            .flex_none()
            .w(NAMED)
            .max_w_full()
            .border_1()
            .border_color(edge)
            .bg(theme.surface)
            .child(row)
            .children(share)
    }
}

#[cfg(test)]
mod tests;

pub(crate) fn quote_preview<V: 'static>(
    draft: &Draft,
    key: &str,
    handle: &Handle<V>,
    cx: &mut Context<V>,
) -> Option<AnyElement> {
    draft.quote.as_ref()?;
    let theme = *cx.global::<Theme>();
    let click = press(
        true,
        "quote-remove".into(),
        &super::draft::editor_id(key),
        handle,
        cx,
    );
    Some(
        div()
            .id(format!("{key}/message-quote"))
            .flex()
            .items_center()
            .gap(design::space::SM)
            .p(design::space::MD)
            .child(
                div().flex_1().min_w_0().line_clamp(3).child(
                    draft
                        .quote_preview
                        .clone()
                        .unwrap_or_else(|| crate::words::QUOTED.into()),
                ),
            )
            .children(click.map(|click| {
                design::icon_button(
                    ElementId::Name(format!("{key}/quote-remove").into()),
                    design::icon("x", design::POINTER.icon),
                    say!(remove_quote),
                    &design::POINTER,
                    &theme,
                    click,
                )
            }))
            .into_any_element(),
    )
}
