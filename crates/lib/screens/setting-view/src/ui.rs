//! What such a screen is drawn with: its sections under its title or in a frame, the votes that are open for it, and the
//! presses that start one.
use ducklink::on_chain;
use validators_role::Motion;
use view::design::{Kind, Ladder, Nav, space};
use view::methods::FrameLayout;
use view::prelude::*;
use view::{Div, FontWeight, Stateful};
use vote_view::open::{self, Open, Vote};
use vote_view::ui::Shown;
use vote_view::voters::Voters;

use crate::{Keeps, Setting, Votes, asks, read_votes};

/// What the sections are drawn by, once the votes that are open are read.
#[derive(Clone, Copy)]
pub struct On<'a> {
    pub setting: &'a Setting,
    pub open: &'a Open,
    pub voters: &'a Voters,
    pub ladder: &'a Ladder,
    pub theme: &'a Theme,
}

impl On<'_> {
    /// Whether a vote for exactly this is open.
    pub fn is_open(&self, motion: &Motion) -> bool {
        let id = open::id(&abi::encode(motion));
        self.open.votes.iter().any(|vote| vote.id == id)
    }

    fn shown(&self) -> Shown<'_> {
        Shown {
            chain: &self.setting.chain,
            reader: self.setting.reader.account,
            ladder: self.ladder,
            theme: self.theme,
        }
    }
}

pub fn group() -> Div {
    div().flex().flex_col().gap(space::SM)
}

pub fn quiet(words: impl Into<SharedString>, on: On) -> Div {
    design::quiet(words, on.theme)
}

pub fn heading(id: impl Into<ElementId>, words: impl Into<SharedString>, on: On) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(3)
        .text_type(on.ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .child(words.into())
}

pub fn on<'a, V: Keeps>(
    view: &'a V,
    ladder: &'a Ladder,
    theme: &'a Theme,
    cx: &mut Context<V>,
) -> Result<On<'a>, Div> {
    let setting = view.setting();
    let Votes { open, voters } = read(&setting.votes, read_votes, ladder, theme, cx)?;
    Ok(On {
        setting,
        open,
        voters,
        ladder,
        theme,
    })
}

/// What was read, or what stands in its place while it is on its way or was refused.
pub fn read<'a, V: Keeps, T>(
    read: &'a Reread<T>,
    read_again: fn(&mut V, &mut Context<V>),
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<V>,
) -> Result<&'a T, Div> {
    match (read.ready(), read.failed()) {
        (Some(read), _) => Ok(read),
        (None, Some(refusal)) => {
            let retry = cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| {
                read_again(view, cx);
            });
            let why = say!(this_could_not_be_read, refusal = design::sentence(refusal));
            let refused = design::refused("setting", why, ladder, theme, retry);
            Err(div().child(refused.px_0()))
        }
        (None, None) => {
            let reading = design::reading("setting-reading", say!(reading_setting), theme);
            Err(div().child(reading))
        }
    }
}

fn page_of(on: On, vote: &Vote) -> Option<String> {
    let page = vote.page.as_ref()?;
    on_chain(&on.setting.chain, page)
}

/// An open vote, called `title`, with the way to its own page.
pub fn vote(on: On, title: impl Into<SharedString>, vote: &Vote) -> Div {
    vote_view::ui::open(title, vote, on.open.needed, page_of(on, vote), on.shown())
}

/// How an open vote stands, under words that say what it is for, with the way to its own page.
pub fn stands(on: On, vote: &Vote) -> Div {
    vote_view::ui::stands(vote, on.open.needed, page_of(on, vote), on.shown())
}

/// A press that has the validators asked for `motion`, which does what `does` says, with `note` for whoever approves it.
pub fn press<V: Keeps>(
    on: On,
    (id, label): (impl Into<String>, &'static str),
    (motion, note): (Motion, String),
    does: impl Into<String>,
    cx: &mut Context<V>,
) -> AnyElement {
    let (id, does) = (id.into(), does.into());
    let is_busy = on.setting.is_busy_with(&id);
    let press = id.clone();
    let pressed = cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| {
        let asked = (motion.clone(), note.clone());
        asks(view, press.clone(), asked, &does, cx);
    });
    design::button(id, label, on.ladder, on.theme, pressed)
        .kind(Kind::Primary)
        .enabled(!on.setting.is_busy())
        .busy(is_busy)
        .into_any_element()
}

/// The press that starts a vote, with what comes of it under it, or why this reader starts none.
pub fn starts(on: On, press: AnyElement) -> Div {
    let press = div().flex().child(press);
    vote_view::ui::starts(press, on.voters, on.open.needed, on.shown())
}

/// What comes of a press that starts a vote, for a page that says it once for several presses.
pub fn comes_of_it(on: On) -> String {
    let reader = on.setting.reader.account;
    vote_view::ui::comes_of_it(on.voters, on.open.needed, reader)
}

/// The way to what the network runs, or to the page of the program `of` there.
pub fn opens_software(
    on: On,
    (id, label): (&'static str, &'static str),
    of: Option<&str>,
) -> Option<Div> {
    let path = of.map(software_trait::page_of).unwrap_or_default();
    let link = on.setting.software.mint(&on.setting.chain, &path)?;
    let open = design::open_button(id, label, link, on.ladder, on.theme);
    Some(div().flex().child(open.kind(Kind::Outline)))
}

/// Why what was asked for last was refused, a line each.
pub fn problems(setting: &Setting, ladder: &Ladder, theme: &Theme) -> Vec<Stateful<Div>> {
    let problems = setting.problems.iter().enumerate();
    let problems = problems.map(|(at, why)| {
        let line = div()
            .id(format!("setting-problem-{at}"))
            .text_type(ladder.secondary)
            .text_color(theme.danger)
            .child(why.clone());
        design::alerted(line)
    });
    problems.collect()
}

/// The setting under its title, or in a frame its sections alone, since the screen that frames it names it.
pub fn screen<V: Keeps>(
    view: &V,
    title: &'static str,
    sections: Vec<Div>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<V>,
) -> AnyElement {
    let setting = view.setting();
    let body = body(theme).children(problems(setting, ladder, theme));
    let framed = match setting.layout {
        FrameLayout::Fill => return on_a_page(view, title, body, sections, ladder, theme, cx),
        FrameLayout::Fit => body.max_h_full().overflow_y_scroll(),
        // The page a flowing frame stands in scrolls it, so no edge is kept here for a bar that never comes.
        FrameLayout::Flow => body,
    };
    framed
        .gap(space::BLOCK)
        .children(sections)
        .child(setting.results.told(cx))
        .into_any_element()
}

fn on_a_page<V: Keeps>(
    view: &V,
    title: &'static str,
    body: Stateful<Div>,
    sections: Vec<Div>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<V>,
) -> AnyElement {
    let body = on_its_own(body, view.setting(), sections, theme, cx);
    let over = view.over_content(ladder, theme, cx);
    if ladder.touch {
        return design::page("setting-page", title, Nav::Child, ladder, theme)
            .over_content(over)
            .child(body)
            .into_any_element();
    }
    let head = design::heading("setting-title", title, 1, theme);
    let head = head.px(space::BLOCK).pt(space::BLOCK);
    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .child(head)
        .children(over)
        .child(body)
        .into_any_element()
}

/// A page the setting opens in its place, with the way back to it. It draws the [`problems`] of its presses itself, beside
/// them.
pub fn page<V: Keeps>(
    view: &V,
    title: impl Into<SharedString>,
    nav: Nav,
    sections: Vec<Div>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<V>,
) -> design::Page {
    let body = on_its_own(body(theme), view.setting(), sections, theme, cx);
    design::page("setting-page", title, nav, ladder, theme)
        .over_content(view.over_content(ladder, theme, cx))
        .child(body)
}

fn body(theme: &Theme) -> Stateful<Div> {
    div()
        .id("setting")
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .text_color(theme.foreground)
}

fn on_its_own<V: Keeps>(
    body: Stateful<Div>,
    setting: &Setting,
    sections: Vec<Div>,
    theme: &Theme,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    let sections = sections
        .into_iter()
        .map(|section| design::section(theme).child(section));
    body.flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .bg(theme.background)
        .children(sections)
        .child(setting.results.told(cx))
}
