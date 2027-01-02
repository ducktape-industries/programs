//! What the view draws, one page of its stack at a time on every screen, and the sheet over the first of them. It only
//! reads.
mod mine;
mod policy;
mod sheets;
mod team;

use view::design::{Further, Ladder, Nav};
use view::host::Error;
use view::prelude::*;
use view::{Div, ElementId, Paged, Stateful, Svg};

use crate::{Open, Policies};

/// How wide a page's rows and words run.
const COLUMN: view::Rems = design::rem(720.);

pub(crate) fn render(
    view: &Policies,
    window: &mut Window,
    cx: &mut Context<Policies>,
) -> Stateful<Div> {
    let theme = *cx.global::<Theme>();
    let ladder = &window.ladder();
    let page = match &view.open {
        Open::Mine => mine::page(view, cx, ladder, &theme),
        Open::Team(team) => team::page(view, team, cx, ladder, &theme),
        Open::Policy(policy) => policy::page(view, policy, cx, ladder, &theme),
    };
    let sheet = sheets::sheet(view, cx, ladder, &theme);
    let nowhere = view
        .visits
        .led_nowhere(|view| &mut view.visits, ladder, &theme, cx);
    let goes_back = sheet.is_some() | view.visits.pops(view.pages.depth());
    let back = cx.listener(|view: &mut Policies, _: &BackEvent, _, cx| view.step_back(cx));
    div()
        .id("policies")
        .role(Role::Group)
        .aria_label(say!(policies))
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(ladder.body)
        .when(goes_back, |root| root.on_back(back))
        .children(nowhere)
        .child(page)
        .children(sheet)
        .child(view.results.told(cx))
}

/// The way back from a page over the first, which a page a link opened also names.
fn nav(view: &Policies, cx: &Context<Policies>) -> Nav {
    let depth = view.pages.depth();
    let back = cx.listener(|view: &mut Policies, _: &ClickEvent, _, cx| view.step_back(cx));
    if !view.visits.landed_on(depth) {
        return Nav::back(depth, back);
    }
    let show = cx.listener(|view: &mut Policies, _: &ClickEvent, _, cx| view.show_mine(cx));
    Nav::landed(depth, back, say!(your_policies), show)
}

/// What scrolls under a page's title.
fn column(id: &'static str) -> Column {
    Column(
        div()
            .id(id)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .items_center(),
        div()
            .w_full()
            .max_w(COLUMN)
            .flex()
            .flex_col()
            .pb(design::space::BLOCK),
    )
}

struct Column(Stateful<Div>, Div);

impl ParentElement for Column {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.1.extend(elements);
    }
}

impl IntoElement for Column {
    type Element = <Stateful<Div> as IntoElement>::Element;

    fn into_element(self) -> Self::Element {
        self.0.child(self.1).into_element()
    }
}
fn line(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(text.into())
}

fn note(text: impl Into<SharedString>, tone: Hsla, ladder: &Ladder) -> Div {
    div()
        .text_type(ladder.secondary)
        .text_color(tone)
        .child(text.into())
}

fn glyph(name: &str, ladder: &Ladder, theme: &Theme) -> Svg {
    design::icon(name, ladder.icon_row).text_color(theme.muted)
}

fn quiet(id: &'static str, text: impl Into<SharedString>, theme: &Theme) -> AnyElement {
    let words = design::quiet(text, theme);
    let line = div().id(id).px(design::space::BLOCK).py(design::space::SM);
    line.child(words).into_any_element()
}

fn caption(text: impl Into<SharedString>, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(text.into())
}

fn unread(
    id: &str,
    refusal: &Error,
    again: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    design::refused(id, design::sentence(refusal), ladder, theme, again)
}

type Reads<V> = fn(&mut V, &mut Context<V>);
type Listing<T, V> = fn(&mut V) -> Option<&mut Paged<T, V>>;

/// A press that reads something of `of` again.
fn reads<V: 'static>(
    of: &Entity<V>,
    read: Reads<V>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let of = of.clone();
    move |_, _, cx| of.update(cx, read)
}

fn section(
    id: &'static str,
    title: &'static str,
    (count, rows): (String, Vec<AnyElement>),
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let head = design::section_head(id, title, ladder, theme).child(count);
    let head = std::iter::once(head.into_any_element());
    head.chain(rows).collect()
}

/// How many rows are read, with a plus where there are more.
fn count<T: 'static, V: 'static>(listing: &Paged<T, V>) -> String {
    let more = if listing.goes_on() { "+" } else { "" };
    format!("{}{more}", listing.rows().len())
}

fn more<V: 'static, T: PartialEq + Clone + 'static>(
    names: (&str, &str),
    further: Further<'_>,
    (of, listing): (&Entity<V>, Listing<T, V>),
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    let of = of.clone();
    let press = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
        of.update(cx, |of, cx| {
            if let Some(listing) = listing(of) {
                listing.more(cx);
            }
        });
    };
    let more = design::show_more(further, names, ladder, theme, press);
    more.map(IntoElement::into_any_element)
}
