//! How Now reads on screen: a row an account in a wide pane, two lines an account in a narrow one
//! and under a finger, and what stands there while nothing is read or nobody did anything.
use std::collections::BTreeSet;

use view::accounts::Principal;
use view::design::{Face, Ladder, Nav, WidthClass, space};
use view::motion::Motion;
use view::prelude::*;
use view::{Bounds, Div, FontWeight, Paged, Pixels, Rems, Stateful, relative, sensor};

use crate::{Line, Now};

const CAPTION: &str = "What each person and agent did last";
const FACE: Face = Face::of(20.);
const NAME: Rems = design::rem(112.);
const PLACE: Rems = design::rem(140.);
const AGO: Rems = design::rem(40.);
const TALL: Rems = design::rem(46.);

impl Render for Now {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = design::ladder(window.touch());
        let rem = window.rem_size();
        let is_narrow =
            cx.measure(move |size| design::width_class(size.width, rem) == WidthClass::Compact);
        let two_lines = ladder.touch | is_narrow;
        let newest = self.lines.as_ref().and_then(|lines| lines.rows().first());
        let newest = newest.map(|line| line.did.n);
        let before = newest.and_then(|newest| self.newest.row((), newest, cx));
        let before = before.map(|moved| moved.from);
        let live = newest.filter(|_| ladder.touch);
        let live = live.map(|newest| newest_view::beat(newest, before.is_some(), &theme));
        let body = self.body(two_lines, before, &ladder, &theme, cx);
        let page = design::page("now-page", Self::NAME, Nav::Child, &ladder, &theme)
            .caption(CAPTION)
            .when_some(live, |page, live| page.mark(live))
            .child(body);
        div()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(page)
    }
}

impl Now {
    fn body(
        &self,
        two_lines: bool,
        before: Option<u64>,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(lines) = &self.lines else {
            return reading("now-reading", theme).into_any_element();
        };
        if let Some(refusal) = lines.failed() {
            let again = cx.listener(|view, _: &ClickEvent, _, cx| view.read_on(cx));
            let why = design::sentence(refusal);
            return design::refused("now", why, ladder, theme, again).into_any_element();
        }
        if lines.is_loading() {
            return reading("now-reading", theme).into_any_element();
        }
        if lines.rows().is_empty() {
            return design::empty_scene(
                "now-quiet",
                scene_view::by_a_fire(),
                "All quiet",
                "What people and agents do here shows up as it happens.",
                ladder,
                theme,
            )
            .into_any_element();
        }
        let mut drawn = BTreeSet::new();
        let shown: Vec<&Line> = (lines.rows().iter())
            .filter(|line| drawn.insert(line.did.who))
            .collect();
        let accounts = shown.iter().map(|line| line.did.who);
        let unseen = self.came.turns(accounts, cx);
        let rows: Vec<_> = (shown.into_iter())
            .map(|line| {
                let is_newer = before.is_some_and(|before| line.did.n > before);
                let came = is_newer & unseen.contains_key(&line.did.who);
                self.row(line, two_lines, came, ladder, theme, cx)
            })
            .collect();
        div()
            .id("now-lines")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .py(space::XS)
            .overflow_y_scroll()
            .children(rows)
            .children(rest(lines, ladder, theme, cx))
            .into_any_element()
    }

    fn row(
        &self,
        line: &Line,
        two_lines: bool,
        came: bool,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let did = &line.did;
        let who = Principal::Account(did.who);
        let wearer = self.accounts.faces().of(did.who);
        let names = self.accounts.names();
        let link = did.link.clone();
        let opens = cx.listener(move |_, _: &ClickEvent, _, cx| {
            cx.host().open_link(&link);
        });
        let motion = match came {
            true => Motion {
                layout: design::slides().layout,
                ..design::arrives()
            },
            false => design::slides(),
        };
        let hovered = theme.surface_raised;
        let name = div()
            .truncate()
            .text_type(ladder.body)
            .font_weight(FontWeight::MEDIUM)
            .child(names.member(&who));
        let words = div().min_w_0().truncate().child(did.words.clone());
        let place = design::row_caption(line.place.clone(), ladder, theme);
        let ago = (did.at.zip(self.now)).map(|(at, now)| design::ago(now, at));
        let ago = design::row_caption(ago.unwrap_or_default(), ladder, theme).flex_none();
        let row = div()
            .id(ElementId::Name(format!("now-{}", did.who).into()))
            .flex_none()
            .w_full()
            .flex()
            .px(space::BLOCK)
            .cursor_pointer()
            .hover(move |style| style.bg(hovered))
            .motion(motion)
            .role(view::Role::Button)
            .aria_label(format!(
                "{}, {}: {}",
                names.spoken(&who),
                line.place,
                did.words
            ))
            .focusable()
            .on_click(opens);
        let row = design::pressed_row(row, ladder);
        match two_lines {
            false => row
                .items_center()
                .h(ladder.row)
                .gap(space::SM)
                .child(design::face(wearer, FACE, theme))
                .child(name.flex_none().w(NAME))
                .child(words.flex_1().text_type(ladder.body))
                .child(place.flex_none().w(PLACE).ml(space::SM))
                .child(ago.w(AGO).text_right()),
            true => {
                let (face, gap, tall) = match ladder.touch {
                    true => (ladder.avatar, space::LG, ladder.row_tall),
                    false => (FACE, space::SM, TALL),
                };
                let said = div()
                    .flex()
                    .items_center()
                    .gap(space::SM)
                    .child(name.flex_none().max_w(relative(0.5)))
                    .child(place.flex_1().min_w_0())
                    .child(ago);
                let told = div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(said)
                    .child(words.text_type(ladder.secondary));
                row.items_center()
                    .min_h(tall)
                    .gap(gap)
                    .child(design::face(wearer, face, theme))
                    .child(told)
            }
        }
    }
}

fn reading(id: &'static str, theme: &Theme) -> Div {
    div()
        .p(space::BLOCK)
        .child(design::waiting(id, "Reading…", theme))
}

fn rest(
    lines: &Paged<Line, Now>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Now>,
) -> Option<AnyElement> {
    if let Some(refusal) = lines.refused() {
        let again = cx.listener(|view, _: &ClickEvent, _, cx| view.read_on(cx));
        let why = design::sentence(refusal);
        let refused = design::refused("now-rest", why, ladder, theme, again);
        return Some(refused.into_any_element());
    }
    let near = cx.listener(|view, _: &Bounds<Pixels>, _, cx| view.read_on(cx));
    let after = lines.rows().len();
    (lines.goes_on()).then(|| {
        sensor(
            format!("now-rest-{after}"),
            reading("now-rest-reading", theme),
        )
        .on_bounds(near)
        .into_any_element()
    })
}
