//! The one route model a view has at every width: its [`Pages`] stack,
//! and the [`page`] frame one page is drawn in under a Compact body.
use serde::{Deserialize, Serialize};

use super::{Ladder, TextType, Type, heading, placeholder, rem, space};
use crate::faces::Wearer;
use crate::interactivity::EventListener;
use crate::prelude::*;
use crate::{AnyElement, Div, FontWeight, Hsla, Rems, Stateful, StyleRefinement, relative};
use gpui::SharedString;

/// The view's own route stack, newest last: part of the view's state, so
/// it snapshots and restores with it. One stack drives every width: a
/// Compact body shows [`top`](Self::top) alone and Back pops; a wider body
/// reads the same `top()` into its panes, so a resize across the Compact
/// edge loses nothing. gpui's own pattern (a view owns its state and
/// renders it), not a router.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
pub struct Pages<P> {
    #[serde(deserialize_with = "rooted")]
    stack: Vec<P>,
}

impl<P: Default> Default for Pages<P> {
    fn default() -> Self {
        Self::root(P::default())
    }
}

fn rooted<'de, P: Deserialize<'de>, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<P>, D::Error> {
    let stack = Vec::<P>::deserialize(deserializer)?;
    match stack.is_empty() {
        true => Err(serde::de::Error::custom("a page stack has its root")),
        false => Ok(stack),
    }
}

impl<P> Pages<P> {
    /// A stack with `page` at its root.
    pub fn root(page: P) -> Self {
        Self { stack: vec![page] }
    }
    pub fn push(&mut self, page: P) {
        self.stack.push(page);
    }
    /// The top page, popped; never the root, which stays and answers
    /// `None`. A Back that arrives a tick late (JSC lands a frame behind)
    /// is therefore a no-op at the root.
    pub fn pop(&mut self) -> Option<P> {
        (self.stack.len() > 1).then(|| self.stack.pop()).flatten()
    }
    /// Replaces the top page: a list's selection moving while a detail is
    /// open.
    pub fn replace(&mut self, page: P) {
        *self.stack.last_mut().expect("a stack has its root") = page;
    }
    pub fn top(&self) -> &P {
        self.stack.last().expect("a stack has its root")
    }
    /// The root page, under every other.
    pub fn first(&self) -> &P {
        self.stack.first().expect("a stack has its root")
    }
    /// `0` at the root: `.when(pages.depth() > 0, |root| root.on_back(..))`
    /// sets Back exactly when there is somewhere to go back to.
    pub fn depth(&self) -> usize {
        self.stack.len() - 1
    }
    /// Root first.
    pub fn iter(&self) -> impl Iterator<Item = &P> {
        self.stack.iter()
    }
}

pub use crate::wire::TitleRow;

/// What a title row keeps clear on the right, under touch, for a host
/// before [`TITLE_ROW_LEVEL`](crate::wire::TITLE_ROW_LEVEL), which floats
/// its `···` and `×` over the view there. A later host takes the place back.
pub(crate) const FLOATED_CONTROLS: Pixels = px(96.);

/// The row that tops a screen under a finger, [`Ladder::header`] tall:
/// [`page`] draws it, and a screen whose row holds something else (a search
/// field) fills one itself. It is marked for the host
/// (`wire::Interactivity::title_row`), whose own controls go in it: `···`
/// after its last child, and a `←` before its first when `row` says the
/// view draws no Back there.
pub fn title_row(
    id: impl Into<ElementId>,
    row: TitleRow,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let mut drawn = div()
        .id(id)
        .flex_none()
        .min_h(ladder.header)
        .flex()
        .items_center()
        .gap(space::XXS)
        .px(space::SM)
        .pr(FLOATED_CONTROLS)
        .bg(theme.background);
    drawn.interactivity().interactions().title_row = Some(row);
    drawn
}

fn page_part_key(id: &ElementId, part: &str) -> ElementId {
    ElementId::Name(format!("{id}-{part}").into())
}

/// Where a [`page`] sits in its view's stack, said at every [`page`]
/// call, so a first page cannot be drawn as a child page by leaving
/// something out. Chosen from the stack's depth:
/// `match pages.depth() { 0 => Nav::root(reader), depth => Nav::back(depth, pop) }`.
///
/// Under a finger the depth crosses with the page (the root's is `0`), so
/// the host moves from one page to the next as the phone does: a deeper
/// page slides in over the one it was opened from, a shallower one is
/// uncovered, and a page at the same depth (a tab) is put in place. The
/// view draws only the page on top and writes nothing for the motion.
pub enum Nav {
    /// The view's first page and the reader on it (the Expo kit's
    /// `Header` `root={{ name }}`, `Header.tsx:19-23`). Under a finger its
    /// title is [`Ladder::big_title`], its hairline clear (`Header.tsx:41`,
    /// `:59`), and the reader's avatar leads the row (`{id}-account`,
    /// [`Ladder::avatar`] in a [`Ladder::hit`] box, named "Account", no
    /// dim on a press, as Expo's `Pressable` at `Header.tsx:46-54` sets
    /// none). A press asks the host to bring up the reader's account, or
    /// where one is made for a reader with none (`host.show`
    /// [`Place::Account`], so the view declares `Capability::Host`), as a
    /// `notify`: a refusal (a host older than either) is silent and the
    /// press does nothing.
    /// No other page draws the avatar. A pointer draws the first page as
    /// a [`Nav::Child`], with no avatar.
    ///
    /// The reader is read as the view reads any account (the session names
    /// only the account number); until they are, their face is the plain
    /// ground ([`face`](super::face)).
    Root(Wearer),
    /// A page under another, and the way back to it: a control
    /// (`{id}-back`, [`Ladder::hit`] each way, named "Back") that runs the
    /// listener, and the place it returns to beside it (`{id}-back-to`) when
    /// one is named. Under a finger it is the Expo kit's header `Hit` with the
    /// Lucide arrow (`Header.tsx:45`), and where the row is short the place's
    /// name gives way to the title first, down to the arrow alone, before the
    /// title shortens; under a pointer Lucide's chevron-left
    /// at the icon size. The phone's own Back is not this: it is the view root's
    /// `on_back` (SPEC §9 rule 13), set from the same depth. The depth is
    /// the page's place over the root: `1` for a page opened from the
    /// root, one more for each page over that, a page the view lays over
    /// its stack (a form, a link's empty page) one more than the stack's
    /// top.
    Back(usize, Option<SharedString>, EventListener<ClickEvent>),
    /// A page a link landed on: Back leaves for where the link was, so its list is named too.
    Landed(
        usize,
        EventListener<ClickEvent>,
        SharedString,
        EventListener<ClickEvent>,
    ),
    /// A page a link is on its way to, how far over the root not known yet: it has a Back, no depth.
    Arriving(EventListener<ClickEvent>),
    /// A page under another with no Back of its own (the Expo `Header`
    /// with neither `back` nor `root`, `Header.tsx:16`, `:23`): the 17
    /// title over the hairline. It is on no stack the view moves, so it
    /// crosses with no depth and the host never slides it.
    Child,
}

impl Nav {
    /// [`Nav::Root`] with the reader.
    pub fn root(reader: Wearer) -> Self {
        Self::Root(reader)
    }
    /// [`Nav::Back`] at `depth` over the root, running `back`.
    pub fn back(depth: usize, back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        Self::Back(depth, None, Box::new(back))
    }
    pub fn back_to(
        depth: usize,
        to: impl Into<SharedString>,
        back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self::Back(depth, Some(to.into()), Box::new(back))
    }
    pub fn landed(
        depth: usize,
        back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        list: impl Into<SharedString>,
        show_list: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self::Landed(depth, Box::new(back), list.into(), Box::new(show_list))
    }
    pub fn arriving(back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        Self::Arriving(Box::new(back))
    }
}

/// One page's frame: a title row (`{id}-title`, [`Ladder::header`] tall)
/// with the heading (`{id}-heading`, truncating), its Back or the reader's
/// avatar by `nav`, what the page adds beside it ([`Page::leading`],
/// [`Page::mark`], [`Page::caption`], [`Page::trailing`]), over the
/// children, which fill the rest: `design::page("rooms", top, match pages.depth() { 0 =>
/// Nav::root(reader), depth => Nav::back(depth, pop) }, &ladder, &theme)`.
///
/// Under a finger the row is the Expo kit's `Header` (`Header.tsx:28-73`):
/// 56 tall, 8 in, 4 between its parts, a hairline under it, the title in
/// [`Ladder::title`] medium.
pub fn page(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    nav: Nav,
    ladder: &Ladder,
    theme: &Theme,
) -> Page {
    let id = id.into();
    let own_back = matches!(nav, Nav::Back(..) | Nav::Landed(..) | Nav::Arriving(_));
    let mut trailing = Vec::new();
    let over_the_root = |depth: usize| Some(u32::try_from(depth).unwrap_or(u32::MAX));
    let (root, depth, nav, nav_named) = match nav {
        Nav::Root(reader) => (
            true,
            Some(0),
            ladder.touch.then(|| account(&id, reader, ladder, theme)),
            false,
        ),
        Nav::Back(depth, to, back) => (
            false,
            over_the_root(depth),
            Some(back_control(&id, to.as_ref(), back, ladder, theme)),
            to.is_some(),
        ),
        Nav::Landed(depth, back, list, show_list) => {
            trailing.push(list_control(&id, list, show_list, ladder, theme));
            let back = back_control(&id, None, back, ladder, theme);
            (false, over_the_root(depth), Some(back), false)
        }
        Nav::Arriving(back) => {
            let back = back_control(&id, None, back, ladder, theme);
            (false, None, Some(back), false)
        }
        Nav::Child => (false, None, None, false),
    };
    Page {
        id,
        root,
        depth,
        title: title.into(),
        caption: None,
        mark: None,
        nav,
        nav_named,
        own_back,
        still_read: false,
        goes_on: None,
        opens: None,
        shrinks: None,
        leading: Vec::new(),
        trailing,
        ladder: *ladder,
        theme: *theme,
        body: Vec::new(),
    }
}

fn account(id: &ElementId, reader: Wearer, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let show = |_: &ClickEvent, _: &mut Window, cx: &mut App| {
        cx.host().notify::<HostShow>(Place::Account);
    };
    div()
        .id(page_part_key(id, "account"))
        .size(ladder.hit)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .role(Role::Button)
        .aria_label(say!(account))
        .focusable()
        .on_click(show)
        .child(super::face(reader, ladder.avatar, theme))
        .into_any_element()
}

fn back_control(
    id: &ElementId,
    to: Option<&SharedString>,
    back: EventListener<ClickEvent>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let theme = *theme;
    let label = page_part_key(id, "back-to");
    let id = page_part_key(id, "back");
    if let Some(to) = to {
        let mark = match ladder.touch {
            true => div()
                .w(ladder.hit)
                .flex()
                .items_center()
                .justify_center()
                .child(super::icon("arrow-left", ladder.icon).text_color(theme.foreground)),
            false => div()
                .pr(super::space::SM)
                .flex()
                .items_center()
                .child(super::icon("chevron-left", ladder.icon)),
        };
        let word = div()
            .id(label)
            .flex_none()
            .h(ladder.hit)
            .flex()
            .items_center()
            .whitespace_nowrap()
            .text_type(ladder.body)
            .child(to.clone());
        return div()
            .id(id)
            .min_w_0()
            .h(ladder.hit)
            .flex()
            .flex_wrap()
            .content_start()
            .overflow_hidden()
            .text_color(match ladder.touch {
                true => theme.foreground,
                false => theme.muted,
            })
            .hover(move |style| style.text_color(theme.foreground))
            .role(Role::Button)
            .aria_label(BACK)
            .aria_description(to.clone())
            .focusable()
            .on_click(back)
            .child(mark.flex_none().h(ladder.hit))
            .child(word)
            .into_any_element();
    }
    match ladder.touch {
        true => super::icon_button(
            id,
            super::icon("arrow-left", ladder.icon),
            BACK,
            ladder,
            &theme,
            back,
        )
        .into_any_element(),
        false => div()
            .id(id)
            .min_w(ladder.hit)
            .min_h(ladder.hit)
            .flex()
            .items_center()
            .justify_center()
            .text_color(theme.muted)
            .hover(move |style| style.text_color(theme.foreground))
            .role(Role::Button)
            .aria_label(BACK)
            .focusable()
            .on_click(back)
            .child(super::icon("chevron-left", ladder.icon))
            .into_any_element(),
    }
}

fn list_control(
    id: &ElementId,
    list: SharedString,
    show: EventListener<ClickEvent>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let theme = *theme;
    let id = page_part_key(id, "list");
    let glyph = super::icon("layout-list", ladder.icon);
    if ladder.touch {
        return super::icon_button(id, glyph, list, ladder, &theme, show).into_any_element();
    }
    div()
        .id(id)
        .min_h(ladder.hit)
        .flex()
        .items_center()
        .gap(super::space::SM)
        .when(!ladder.narrow, Styled::whitespace_nowrap)
        .text_type(ladder.body)
        .text_color(theme.muted)
        .hover(move |style| style.text_color(theme.foreground))
        .role(Role::Button)
        .aria_label(list.clone())
        .focusable()
        .on_click(show)
        .child(glyph)
        .child(list)
        .into_any_element()
}

pub fn back_button(
    id: impl Into<ElementId>,
    to: impl Into<SharedString>,
    back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let to = to.into();
    back_control(&id.into(), Some(&to), Box::new(back), ladder, theme)
}

pub fn back_arrow(
    id: impl Into<ElementId>,
    back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    back_control(&id.into(), None, Box::new(back), ladder, theme)
}

/// The way to the list of what [`Nav::landed`] stands on, for a [`title_row`] that no [`page`] draws.
pub fn list_button(
    id: impl Into<ElementId>,
    list: impl Into<SharedString>,
    show: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    list_control(&id.into(), list.into(), Box::new(show), ladder, theme)
}

/// A [`page`] being filled: its title row's slots, and its children in a column under that row.
pub struct Page {
    id: ElementId,
    root: bool,
    depth: Option<u32>,
    title: SharedString,
    caption: Option<SharedString>,
    mark: Option<AnyElement>,
    nav: Option<AnyElement>,
    nav_named: bool,
    own_back: bool,
    still_read: bool,
    goes_on: Option<String>,
    opens: Option<Opens>,
    shrinks: Option<ElementId>,
    leading: Vec<AnyElement>,
    trailing: Vec<AnyElement>,
    ladder: Ladder,
    theme: Theme,
    body: Vec<AnyElement>,
}

/// What a press on a page's title opens, in words, the press, and where that is a menu whether it
/// is open.
struct Opens {
    says: SharedString,
    press: EventListener<ClickEvent>,
    menu: Option<bool>,
    name: Option<String>,
}

pub const BACK: Words = crate::sentences::back;
const TITLE_ROOM: Rems = rem(60.);
const TITLE_WAY: Pixels = px(60.);
const TITLE_ASIDE: Pixels = px(30.);
const TITLE_BOX: Rems = rem(36.);
const TITLE_DOWN: Rems = rem(10.);
const THE_PHONES_MORE: usize = 1;

fn title_room(caption: Option<SharedString>, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let caption = caption.map(|caption| {
        super::caption_lines(div().id("caption"), ladder)
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(caption)
    });
    div()
        .id("title-room")
        .flex_none()
        .px(space::BLOCK)
        .pt(TITLE_DOWN + TITLE_BOX)
        .min_h(TITLE_ROOM)
        .children(caption)
}

impl Page {
    /// A line under the title (`{id}-caption`, [`Ladder::caption`] size,
    /// [`caption_lines`](super::caption_lines)): a count, a state, who the
    /// page is with.
    pub fn caption(mut self, caption: impl Into<SharedString>) -> Self {
        self.caption = Some(caption.into());
        self
    }
    pub fn shrinks(mut self, of: impl Into<ElementId>) -> (Self, Option<Stateful<Div>>) {
        if !self.ladder.touch {
            return (self, None);
        }
        self.shrinks = Some(of.into());
        let room = title_room(self.caption.take(), &self.ladder, &self.theme);
        (self, Some(room))
    }
    pub fn goes_on(mut self, name: impl Into<String>) -> Self {
        self.goes_on = Some(name.into());
        self
    }
    pub fn still_read(mut self) -> Self {
        self.still_read = true;
        self
    }
    pub fn opens(
        mut self,
        says: impl Into<SharedString>,
        press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.opens = Some(Opens {
            says: says.into(),
            press: Box::new(press),
            name: None,
            menu: None,
        });
        self
    }
    pub fn drops(
        mut self,
        says: impl Into<SharedString>,
        is_open: bool,
        press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.opens = Some(Opens {
            says: says.into(),
            press: Box::new(press),
            name: None,
            menu: Some(is_open),
        });
        self
    }
    /// What stands on the title's own line, right after it: a dot on a page
    /// that is live, the room a thread is in.
    pub fn mark(mut self, mark: impl IntoElement) -> Self {
        self.mark = Some(mark.into_any_element());
        self
    }
    /// An element before the heading, after Back: another person's avatar
    /// (a DM room's peer).
    pub fn leading(mut self, element: impl IntoElement) -> Self {
        let slot = div().flex_none().child(element);
        self.leading.push(slot.into_any_element());
        self
    }
    /// A control of the page itself at the row's end (New, Copy, Edit,
    /// a search, ‹ ›), sized by the caller to the ladder.
    ///
    /// Under a finger the host's own control sits just past it: `ellipsis`
    /// named More (the program's menu; a host before
    /// [`TITLE_ROW_LEVEL`](crate::wire::TITLE_ROW_LEVEL) has an `x` named
    /// Close beside it). A control here must not read as the host's More:
    /// it draws what is behind it (`plus` where everything behind it
    /// creates, `pencil` where everything edits, `ellipsis-vertical` for a
    /// mix), never `ellipsis`, and is named for what it does (Add,
    /// Actions), never More or Close.
    pub fn trailing(mut self, control: impl IntoElement) -> Self {
        self.trailing.push(control.into_any_element());
        self
    }
    /// A line that lies over the page's content (`design/over.rs`), right under its title row
    /// whatever the page holds already.
    pub fn over_content(mut self, line: Option<Div>) -> Self {
        if let Some(line) = line {
            self.body.insert(0, line.into_any_element());
        }
        self
    }
}

impl gpui::prelude::FluentBuilder for Page {}

impl ParentElement for Page {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.body.extend(elements);
    }
}

// Keep two shares for the page below (its content and, where it has one, an editor).
const TITLE_SHARE: f32 = 1. / 3.;

impl IntoElement for Page {
    type Element = Stateful<Div>;
    fn into_element(self) -> Self::Element {
        let (ladder, theme, id, root) = (self.ladder, self.theme, self.id, self.root);
        let title_shrinks = self.shrinks.is_some() && !ladder.narrow;
        let header = match ladder.touch {
            _ if title_shrinks => {
                let of = self.shrinks;
                let the_phones_back = usize::from(!self.own_back);
                let own_nav = usize::from(self.nav.is_some());
                let controls_before = the_phones_back + own_nav + self.leading.len();
                let own_after = usize::from(self.mark.is_some()) + self.trailing.len();
                let controls_after = own_after + THE_PHONES_MORE;
                let title = shrinking(
                    page_part_key(&id, "heading-room"),
                    titled(&id, self.title, self.opens, &ladder, &theme),
                    of.clone(),
                    (controls_before, controls_after),
                    &ladder,
                );
                let row = TitleRow {
                    back: self.own_back,
                    rises: false,
                };
                let bare = StyleRefinement::default().border_color(theme.border.opacity(0.));
                title_row(page_part_key(&id, "title"), row, &ladder, &theme)
                    .border_b_1()
                    .border_color(theme.border)
                    .motion(super::motion::settles(of, TITLE_WAY, bare))
                    .relative()
                    .children(self.nav)
                    .children(self.leading)
                    .child(title)
                    .child(div().flex_1())
                    .children(self.mark)
                    .children(self.trailing)
                    .into_any_element()
            }
            true => {
                let title = match root {
                    true => ladder.heading,
                    false => ladder.title,
                };
                let opens = self.opens.filter(|_| !self.still_read);
                let (opens, name) = match opens {
                    Some(opens) => {
                        let name = self.goes_on;
                        (Some(Opens { name, ..opens }), None)
                    }
                    None => (None, self.goes_on),
                };
                let heading = match self.still_read {
                    true => title_to_come(&id, self.title, title, &theme),
                    false => titled(&id, self.title, opens, &ladder, &theme)
                        .text_type(title)
                        .font_weight(FontWeight::MEDIUM),
                };
                let words = div()
                    .flex_grow(1.)
                    .min_w_0()
                    .py(space::XXS)
                    .flex()
                    .flex_col()
                    .child(match name {
                        Some(name) => marked(super::goes_on(name, heading), self.mark),
                        None => marked(heading, self.mark),
                    })
                    .children(self.caption.map(|caption| {
                        super::caption_lines(div().id(page_part_key(&id, "caption")), &ladder)
                            .text_type(ladder.secondary)
                            .text_color(theme.muted)
                            .child(caption)
                    }));
                let row = TitleRow {
                    back: self.own_back,
                    rises: false,
                };
                let header = title_row(page_part_key(&id, "title"), row, &ladder, &theme)
                    .when(ladder.narrow, Styled::flex_wrap)
                    .border_b_1()
                    .border_color(match root {
                        true => Hsla::transparent_black(),
                        false => theme.border,
                    })
                    .children(lead(
                        &id,
                        self.nav,
                        self.nav_named,
                        self.leading,
                        words,
                        &ladder,
                    ))
                    .children(self.trailing);
                // The marked row keeps its full height, including any controls the host adds.
                // Limit only how much of it we show, not how much room its words can take.
                match ladder.narrow {
                    true => div()
                        .id(page_part_key(&id, "title-scroll"))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .max_h(relative(TITLE_SHARE))
                        .overflow_y_scroll()
                        .child(header)
                        .into_any_element(),
                    false => header.into_any_element(),
                }
            }
            false => PageHeader {
                id: id.clone(),
                title: self.title,
                still_read: self.still_read,
                opens: self.opens,
                state: match (self.mark, self.caption) {
                    (Some(mark), caption) => Some(
                        (div().flex().items_center().gap(space::SM))
                            .child(mark)
                            .children(caption)
                            .into_any_element(),
                    ),
                    (None, caption) => caption.map(IntoElement::into_any_element),
                },
                lead: self.nav.into_iter().chain(self.leading).collect(),
                actions: self.trailing,
                ladder,
                theme,
            }
            .into_any_element(),
        };
        let page = div()
            .id(id)
            .when_some(self.depth.filter(|_| ladder.touch), |page, depth| {
                page.page_depth(depth)
            });
        let body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .children(self.body);
        page.flex().flex_col().size_full().child(header).child(body)
    }
}

fn titled(
    id: &ElementId,
    title: SharedString,
    opens: Option<Opens>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let key = page_part_key(id, "heading");
    let Some(Opens {
        says,
        press,
        menu,
        name,
    }) = opens
    else {
        let heading = heading(key, title, 1, theme);
        return super::one_line(heading.min_w_0(), ladder);
    };
    let raised = theme.surface_raised;
    let words = super::one_line(div().min_w_0(), ladder).child(title.clone());
    let words = match name {
        Some(name) => super::goes_on(name, words),
        None => words,
    };
    let drops =
        menu.map(|is_open| super::drop_mark(is_open, ladder.icon_row).text_color(theme.muted));
    let button = div()
        .id(page_part_key(id, "open"))
        .min_w_0()
        .min_h(ladder.hit)
        .flex()
        .items_center()
        .gap(space::XS)
        .hover(move |style| style.bg(raised))
        .child(words)
        .children(drops);
    let button = super::pressed(button, ladder)
        .role(Role::Button)
        .when_some(menu, |button, is_open| {
            button
                .aria_has_popup(crate::accesskit::HasPopup::Menu)
                .aria_expanded(is_open)
        })
        .aria_label(super::heard([title.to_string()]))
        .aria_description(says)
        .focusable()
        .on_click(press);
    super::heading_holding(key, button, 1, theme).min_w_0()
}

fn title_to_come(id: &ElementId, title: SharedString, role: Type, theme: &Theme) -> Stateful<Div> {
    let name = placeholder::TITLE * NAME;
    let shape = placeholder::line(role, name, theme.surface_raised);
    let shape = shape.id("shape").motion(super::pulses());
    super::heading_holding(page_part_key(id, "heading"), shape, 1, theme)
        .min_w_0()
        .aria_label(title)
        .aria_busy(true)
        .motion(super::shows_if_it_lasts())
}

/// The title goes past the controls before it rises into their line, so it crosses none of them.
fn shrinking(
    room: ElementId,
    heading: Stateful<Div>,
    of: Option<ElementId>,
    (controls_before, controls_after): (usize, usize),
    ladder: &Ladder,
) -> Stateful<Div> {
    let control = ladder.hit + space::XXS;
    let past = |controls: usize| space::SM * 2. + control * controls as f32;
    let margins = StyleRefinement::default()
        .left(space::BLOCK)
        .right(space::BLOCK);
    let big = StyleRefinement::default()
        .top(ladder.header + TITLE_DOWN)
        .text_type(ladder.heading.on_line(TITLE_BOX));
    let heading = heading
        .absolute()
        .left_0()
        .right_0()
        .top((ladder.header - TITLE_BOX) * 0.5)
        .h(TITLE_BOX)
        .text_type(ladder.title.on_line(TITLE_BOX))
        .font_weight(FontWeight::MEDIUM)
        .motion(super::motion::settles(of.clone(), TITLE_WAY, big));
    div()
        .id(room)
        .absolute()
        .top_0()
        .left(past(controls_before))
        .right(past(controls_after))
        .motion(super::motion::settles(of, TITLE_ASIDE, margins))
        .child(heading)
}

fn marked(words: impl Styled + IntoElement, mark: Option<AnyElement>) -> AnyElement {
    match mark {
        None => words.into_any_element(),
        Some(mark) => (div().flex().items_center().gap(space::SM))
            .child(words.min_w_0())
            .child(mark)
            .into_any_element(),
    }
}

const TITLE_BESIDE: Rems = rem(64.);

fn lead(
    id: &ElementId,
    nav: Option<AnyElement>,
    nav_named: bool,
    leading: Vec<AnyElement>,
    words: Div,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let named = div()
        .id(page_part_key(id, "named"))
        .min_w_0()
        .flex()
        .items_center()
        .gap(space::SM)
        .px(space::SM)
        .children(leading)
        .child(words);
    match (nav, nav_named) {
        (Some(nav), true) => {
            let back = div()
                .id(page_part_key(id, "back-room"))
                .ml(-ladder.hit)
                .min_w(ladder.hit)
                .pr(space::XXS)
                .flex()
                .items_center()
                .child(nav);
            let lead = div()
                .id(page_part_key(id, "lead"))
                .flex_1()
                .when(ladder.narrow, |lead| lead.flex_basis(TITLE_BESIDE))
                .min_w_0()
                .flex()
                .items_center()
                .pl(ladder.hit)
                .child(back)
                .child(named.flex_none().max_w_full());
            vec![lead.into_any_element()]
        }
        (nav, _) => nav
            .into_iter()
            .chain([(named.flex_1())
                .when(ladder.narrow, |named| named.flex_basis(TITLE_BESIDE))
                .into_any_element()])
            .collect(),
    }
}

pub fn page_header(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
) -> PageHeader {
    PageHeader {
        id: id.into(),
        title: title.into(),
        still_read: false,
        opens: None,
        state: None,
        lead: Vec::new(),
        actions: Vec::new(),
        ladder: *ladder,
        theme: *theme,
    }
}

/// A desktop pane's header, [`page`]'s under a pointer: its name, state and actions on one row.
pub struct PageHeader {
    id: ElementId,
    title: SharedString,
    still_read: bool,
    opens: Option<Opens>,
    state: Option<AnyElement>,
    lead: Vec<AnyElement>,
    actions: Vec<AnyElement>,
    ladder: Ladder,
    theme: Theme,
}

impl PageHeader {
    pub fn back(mut self, back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        let control = back_control(&self.id, None, Box::new(back), &self.ladder, &self.theme);
        self.lead.push(control);
        self
    }
    pub fn back_to(
        mut self,
        to: impl Into<SharedString>,
        back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        let to = to.into();
        let control = back_control(
            &self.id,
            Some(&to),
            Box::new(back),
            &self.ladder,
            &self.theme,
        );
        self.lead.push(control);
        self
    }
    pub fn still_read(mut self) -> Self {
        self.still_read = true;
        self
    }
    pub fn state(mut self, state: impl IntoElement) -> Self {
        self.state = Some(state.into_any_element());
        self
    }
    pub fn action(mut self, control: impl IntoElement) -> Self {
        self.actions.push(control.into_any_element());
        self
    }
}

impl gpui::prelude::FluentBuilder for PageHeader {}

const TITLE_BAR: Rems = rem(50.);
const NAME: f32 = 0.7;
const STATE_SHARE: f32 = 0.5;

impl IntoElement for PageHeader {
    type Element = Div;
    fn into_element(self) -> Self::Element {
        let (ladder, theme, id) = (self.ladder, self.theme, self.id);
        let state = self.state.map(|state| {
            super::caption_lines(div().id(page_part_key(&id, "caption")).flex_none(), &ladder)
                .max_w(relative(STATE_SHARE))
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(state)
        });
        let actions = (!self.actions.is_empty()).then(|| {
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(space::XS)
                .ml_auto()
                .children(self.actions)
        });
        let title = match self.still_read {
            true => title_to_come(&id, self.title, ladder.title, &theme),
            false => titled(&id, self.title, self.opens, &ladder, &theme).text_type(ladder.title),
        };
        let title_row = div()
            .id(page_part_key(&id, "title"))
            .min_h(TITLE_BAR)
            .flex()
            .items_center()
            .gap(space::SM)
            .map(|row| super::wraps(row, &ladder))
            .px(space::BLOCK)
            .py(space::MD)
            .children(self.lead)
            .child(title)
            .children(state)
            .children(actions);
        div()
            .flex_none()
            .flex()
            .flex_col()
            .border_b_1()
            .border_color(theme.border)
            .child(title_row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stack_never_pops_its_root() {
        let mut pages = Pages::root("rooms");
        assert_eq!(pages.depth(), 0);
        assert_eq!(pages.pop(), None);
        pages.push("room");
        pages.push("thread");
        assert_eq!(pages.depth(), 2);
        assert_eq!(pages.top(), &"thread");
        assert_eq!(pages.pop(), Some("thread"));
        pages.replace("details");
        assert_eq!(
            pages.iter().copied().collect::<Vec<_>>(),
            ["rooms", "details"]
        );
        assert_eq!(pages.pop(), Some("details"));
        assert_eq!(pages.pop(), None);
        assert_eq!(pages.top(), &"rooms");
        let bytes = serde_json::to_string(&pages).unwrap();
        assert_eq!(serde_json::from_str::<Pages<&str>>(&bytes).unwrap(), pages);
        assert!(serde_json::from_str::<Pages<&str>>(r#"{"stack":[]}"#).is_err());
    }

    #[test]
    fn a_wrapped_phone_title_scrolls_instead_of_pushing_the_body_out() {
        let theme = Theme::dark();
        let ladder = Ladder {
            narrow: true,
            ..super::super::TOUCH
        };
        let (node, styles, _) = crate::testing::lower(|_: &mut Context<()>| {
            let action = |id: &'static str| div().id(id).flex_none().size(ladder.hit);
            page(
                "room",
                "#notes",
                Nav::back(1, |_, _, _| {}),
                &ladder,
                &theme,
            )
            .caption("3 members · Open")
            .trailing(action("call"))
            .trailing(action("info"))
            .child(div().id("body").flex_1().min_h_0())
        });
        // 390 × 763 pt between the safe edges at 53 pt.
        let laid = crate::testing::laid::laid_within(&node, &styles, (125., 245.));
        let body = laid.place("body").unwrap();
        assert!(body.height() >= 163., "{body:?}");
        let top = laid.place("room-title-scroll").unwrap();
        let row = laid.place("room-title").unwrap();
        assert_eq!(top.bottom, body.top);
        assert!(row.bottom > top.bottom);
        assert!(laid.place("room-back").unwrap().bottom <= top.bottom);
        assert!(laid.place("info").unwrap().bottom <= row.bottom);
        let scroll = &node.children()[0];
        let style = &styles[scroll.style().unwrap()];
        assert_eq!(style.overflow.y, Some(gpui::Overflow::Scroll));
    }

    #[test]
    fn under_a_pointer_a_page_says_its_state_beside_its_name_and_its_actions_at_the_right_end() {
        let theme = Theme::light();
        let (node, styles, _) = crate::testing::lower(|_: &mut Context<()>| {
            page("nodes", "Nodes", Nav::Child, &super::super::POINTER, &theme)
                .caption("4 running")
                .trailing(div().id("add").child("Add"))
        });
        let [header, _body] = node.children() else {
            panic!("a header and a body: {node:?}");
        };
        let [title_row] = header.children() else {
            panic!("the title row alone: {header:?}");
        };
        let [heading, state, actions] = title_row.children() else {
            panic!("name, state, actions on one row: {title_row:?}");
        };
        let texts = |node: &crate::wire::Node| format!("{node:?}");
        assert!(texts(heading).contains("Nodes") && texts(state).contains("4 running"));
        let look = |node: &crate::wire::Node| styles[node.style().expect("styled")].clone();
        assert_eq!(look(actions).margin.left, Some(gpui::Length::Auto));
        assert_eq!(look(state).text.color, Some(theme.muted));
        assert_eq!(look(header).border_widths.bottom, Some(px(1.).into()));
    }

    #[test]
    fn a_name_over_its_caption_keeps_off_the_rows_edges_and_one_line_of_it_fits_the_row() {
        fn over(node: &crate::wire::Node) -> Option<&crate::wire::Node> {
            let mut held = node.children().iter();
            match held.any(|child| child.key() == Some("agent-caption")) {
                true => Some(node),
                false => node.children().iter().find_map(over),
            }
        }
        let theme = Theme::light();
        let ladder = super::super::TOUCH;
        let one_line = |name: Type| {
            let edge = super::super::of_px(super::super::HAIRLINE);
            name.line_h() + ladder.secondary.line_h() + space::XXS * 2. + edge
        };
        assert!(one_line(ladder.title).0 <= ladder.header.0);
        assert!(one_line(ladder.heading).0 <= ladder.header.0);
        let (node, styles, _) = crate::testing::lower(|_: &mut Context<()>| {
            page("agent", "Scout", Nav::Child, &ladder, &theme)
                .caption("suspended · account 12 · managed by eddy")
        });
        let words = over(&node).expect("the name and its caption");
        let around = &styles[words.style().expect("styled")].padding;
        let kept = Some(space::XXS.into());
        assert_eq!((around.top, around.bottom), (kept, kept));
    }

    #[test]
    fn a_landed_page_names_its_list_before_its_own_controls_in_words_under_a_pointer() {
        fn keyed<'a>(node: &'a crate::wire::Node, key: &str) -> Option<&'a crate::wire::Node> {
            if node.key() == Some(key) {
                return Some(node);
            }
            node.children().iter().find_map(|child| keyed(child, key))
        }
        let theme = Theme::light();
        let looks = [(super::super::POINTER, 2), (super::super::TOUCH, 1)];
        for (ladder, glyph_and_words) in looks {
            let (node, _, _) = crate::testing::lower(|_: &mut Context<()>| {
                let nav = Nav::landed(1, |_, _, _| {}, "Requests", |_, _, _| {});
                page("request", "Raise the limit", nav, &ladder, &theme)
                    .trailing(div().id("copy").child("Copy"))
            });
            let drawn = format!("{node:?}");
            let at = |part: &str| {
                drawn
                    .find(part)
                    .unwrap_or_else(|| panic!("{part}: {drawn}"))
            };
            assert!(at("request-back") < at("Raise the limit"));
            assert!(at("Raise the limit") < at("request-list"));
            assert!(at("request-list") < at("Copy"));
            let list = keyed(&node, "request-list").expect("the way to the list");
            assert!(format!("{list:?}").contains("Requests"), "{list:?}");
            assert_eq!(list.children().len(), glyph_and_words, "{list:?}");
        }
    }

    #[test]
    fn a_page_on_its_way_has_a_back_and_no_depth_to_slide_by() {
        let theme = Theme::light();
        let drawn = |nav: Nav| {
            let (node, _, _) = crate::testing::lower(|_: &mut Context<()>| {
                page("file", "lib.rs", nav, &super::super::TOUCH, &theme)
            });
            let depth = node.interactivity().and_then(|drawn| drawn.page);
            (depth, format!("{node:?}").contains("file-back"))
        };
        assert_eq!(drawn(Nav::back(2, |_, _, _| {})), (Some(2), true));
        assert_eq!(drawn(Nav::arriving(|_, _, _| {})), (None, true));
    }

    #[test]
    fn a_title_that_opens_something_is_a_button_in_its_heading_and_is_said_once() {
        fn keyed<'a>(node: &'a crate::wire::Node, key: &str) -> Option<&'a crate::wire::Node> {
            if node.key() == Some(key) {
                return Some(node);
            }
            node.children().iter().find_map(|child| keyed(child, key))
        }
        let theme = Theme::light();
        for ladder in [super::super::POINTER, super::super::TOUCH] {
            let (node, styles, _) = crate::testing::lower(|_: &mut Context<()>| {
                page("task", "T-7 · Op cards", Nav::Child, &ladder, &theme)
                    .opens("Opens the task separately", |_, _, _| {})
            });
            let heading = keyed(&node, "task-heading").expect("the heading");
            let role = heading.interactivity().and_then(|held| held.role);
            assert_eq!(role, Some(Role::Heading));
            let button = keyed(heading, "task-open").expect("the button in it");
            let held = button.interactivity().expect("it is pressed");
            assert_eq!(held.role, Some(Role::Button));
            assert_eq!(held.aria.label.as_deref(), Some("T-7, Op cards"));
            let says = held.aria.description.as_deref();
            assert_eq!(says, Some("Opens the task separately"));
            let target = styles[button.style().expect("styled")].min_size.height;
            assert_eq!(target, Some(ladder.hit.into()));
            assert_eq!(format!("{node:?}").matches("T-7 · Op cards").count(), 1);
        }
    }

    #[test]
    fn a_title_goes_on_from_its_name_by_its_words_and_not_by_the_button_round_them() {
        fn keyed<'a>(node: &'a crate::wire::Node, key: &str) -> Option<&'a crate::wire::Node> {
            if node.key() == Some(key) {
                return Some(node);
            }
            node.children().iter().find_map(|child| keyed(child, key))
        }
        let theme = Theme::light();
        let (node, _, _) = crate::testing::lower(|_: &mut Context<()>| {
            page("room", "Launch", Nav::Child, &super::super::TOUCH, &theme)
                .goes_on("name-7")
                .opens("Opens what the room is", |_, _, _| {})
        });
        let name = keyed(&node, "name-7").expect("the words go on by their name");
        assert!(keyed(name, "room-open").is_none(), "{name:?}");
        assert!(format!("{name:?}").contains("Launch"));
    }

    #[test]
    fn a_title_that_drops_a_menu_says_so_and_whether_it_is_open() {
        fn keyed<'a>(node: &'a crate::wire::Node, key: &str) -> Option<&'a crate::wire::Node> {
            if node.key() == Some(key) {
                return Some(node);
            }
            node.children().iter().find_map(|child| keyed(child, key))
        }
        let theme = Theme::light();
        for (is_open, mark) in [(false, "chevron-down"), (true, "chevron-up")] {
            let (node, _, _) = crate::testing::lower(|_: &mut Context<()>| {
                page("plan", "Van plan", Nav::Child, &super::super::TOUCH, &theme).drops(
                    "Page actions",
                    is_open,
                    |_, _, _| {},
                )
            });
            let button = keyed(&node, "plan-open").expect("the title is a button");
            let held = button.interactivity().expect("it is pressed");
            assert_eq!(held.aria.expanded, Some(is_open));
            assert_eq!(held.aria.has_popup, Some(crate::accesskit::HasPopup::Menu));
            assert!(format!("{button:?}").contains(mark), "{button:?}");
        }
    }

    #[test]
    fn a_title_that_shrinks_rests_in_the_pages_margin_whatever_its_row_holds() {
        type Row = fn(Page) -> Page;
        let theme = Theme::dark();
        let ladder = super::super::TOUCH;
        let the_phones_back_and_a_face = Nav::root(Wearer::unknown());
        let the_phones_back = Nav::Child;
        let own_back = Nav::back(1, |_, _, _| {});
        let rows: [(&str, Nav, Row, usize, usize); 4] = [
            (
                "the phone's Back and the reader",
                the_phones_back_and_a_face,
                |page| page,
                2,
                1,
            ),
            ("the phone's Back alone", the_phones_back, |page| page, 1, 1),
            ("its own Back", own_back, |page| page, 1, 1),
            (
                "controls of its own on both sides",
                Nav::root(Wearer::unknown()),
                |page| {
                    let control = |id: &'static str| div().id(id).size(super::super::TOUCH.hit);
                    (page.leading(control("peer")))
                        .trailing(control("search"))
                        .trailing(control("add"))
                },
                3,
                3,
            ),
        ];
        for (row, nav, held, before, after) in rows {
            let (node, styles, _) = crate::testing::lower(|_: &mut Context<()>| {
                let page = held(page("agents", "Agents", nav, &ladder, &theme));
                page.shrinks("agents-list").0
            });
            let title_row = &node.children()[0];
            let room = (title_row.children().iter())
                .find(|child| child.key() == Some("agents-heading-room"))
                .unwrap_or_else(|| panic!("{row}: the title is laid out in its row: {node:?}"));
            let motion = room.interactivity().and_then(|i| i.motion.clone());
            let at_rest = motion
                .and_then(|motion| motion.follows?.pose.style)
                .unwrap_or_else(|| panic!("{row}: the title follows the scroll"));
            let sides = |style: &StyleRefinement| (style.inset.left, style.inset.right);
            let margin: Option<gpui::Length> = Some(space::BLOCK.into());
            assert_eq!(sides(&styles[at_rest]), (margin, margin), "{row}, at rest");
            let past = |controls: usize| {
                let each = ladder.hit + space::XXS;
                Some((space::SM * 2. + each * controls as f32).into())
            };
            let small = styles[room.style().expect("styled")].clone();
            assert_eq!(
                sides(&small),
                (past(before), past(after)),
                "{row}, scrolled"
            );
        }
    }

    #[test]
    fn a_title_that_shrinks_is_past_the_controls_before_its_letters_reach_them() {
        let ladder = super::super::TOUCH;
        let way = f32::from(TITLE_ASIDE) / f32::from(TITLE_WAY);
        let reached = |from: Rems, to: Rems| from + (to - from) * way;
        let under = ladder.header + TITLE_DOWN;
        let beside = (ladder.header - TITLE_BOX) * 0.5;
        let size = reached(ladder.heading.size, ladder.title.size);
        let letters = reached(under, beside) + (TITLE_BOX - size) * 0.5;
        let controls = (ladder.header + ladder.avatar.side) * 0.5;
        assert!(letters.0 >= controls.0, "{letters:?} over {controls:?}");
    }

    #[test]
    fn the_word_beside_back_stands_whole_or_not_at_all() {
        let theme = Theme::dark();
        let ladder = super::super::TOUCH;
        let mut seen = [false; 2];
        for letters in 1..=60 {
            let (node, styles, _) = crate::testing::lower(|_: &mut Context<()>| {
                page(
                    "room",
                    "a".repeat(letters),
                    Nav::back_to(1, "Channels", |_, _, _| {}),
                    &ladder,
                    &theme,
                )
                .trailing(div().id("info").child("i"))
            });
            let laid = crate::testing::laid::laid(&node, &styles, 390.);
            let back = laid.place("room-back").expect("Back is drawn");
            let mut said = laid.said().into_iter();
            let word = said.find(|said| said.says == "Channels");
            let word = word.expect("Back has its word").drawn;
            let is_whole = (word.right <= back.right) & (word.bottom <= back.bottom);
            let is_out = word.top >= back.bottom;
            assert!(is_whole ^ is_out, "{letters} letters: {word:?} in {back:?}");
            seen[usize::from(is_whole)] = true;
        }
        assert_eq!(seen, [true; 2], "titles with room for it and without");
    }

    #[test]
    fn under_a_finger_a_named_back_gives_its_room_to_the_title_down_to_its_arrow() {
        let theme = Theme::dark();
        let ladder = super::super::TOUCH;
        let (node, styles, _) = crate::testing::lower(|_: &mut Context<()>| {
            page(
                "room",
                "#project-a-long-room-name",
                Nav::back_to(1, "Channels", |_, _, _| {}),
                &ladder,
                &theme,
            )
            .trailing(div().id("info").child("i"))
        });
        fn keyed<'a>(node: &'a crate::wire::Node, key: &str) -> Option<&'a crate::wire::Node> {
            if node.key() == Some(key) {
                return Some(node);
            }
            node.children().iter().find_map(|child| keyed(child, key))
        }
        let look = |key: &str| {
            let found = keyed(&node, key).unwrap_or_else(|| panic!("{key} is drawn: {node:?}"));
            styles[found.style().expect("styled")].clone()
        };
        let back = look("room-back-room");
        let hit: gpui::Length = ladder.hit.into();
        assert_eq!(
            (back.min_size.width, back.margin.left),
            (Some(hit), Some((-ladder.hit).into())),
            "Back's room shrinks to its arrow, and the arrow stands in the lead's inset"
        );
        let named = look("room-named");
        assert_eq!(
            (named.flex_shrink, named.max_size.width),
            (Some(0.), Some(gpui::relative(1.).into())),
            "the title keeps its width while Back has words to give, and is held to the lead past that"
        );
    }
}
