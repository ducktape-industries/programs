//! Now: the newest thing each of the network's other people and agents did, as the subscriptions
//! role keeps it, three lines at the top of the sidebar or, under a finger, one that unfolds to
//! them. Each is worded by the program whose thing it is, so what the reader may not read is none.
use abi::open::Open;
use conversations_contract::{POSTED_KIND, Posted};
use futures::StreamExt as _;
use futures::future::{join, ready};
use futures::stream;
use identity_contract::{Account, Control};
use store::standings::Stage;
use subscriptions_contract::Newest;
use view::design::{self, Ladder};
use view::faces::Wearer;
use view::labels::{Named, Stands, of_link};
use view::motion::{Leg, Motion, Pose, Timing};
use view::prelude::*;
use view::preview::PreviewBody;
use view::{Div, FontWeight, Rems, Stateful, StyleRefinement, relative};

use crate::Sidebar;
use crate::render::pressable;

const SHOWN: usize = 3;
const EACH: Rems = design::rem(34.);
const FACE: design::Face = design::Face::of(20.);
const DOT: f32 = 6.;

const ROLLS: Timing = Timing {
    duration_ms: 360,
    ..design::CHANGE
};

/// Where a thing was done: a place of its own name, or the program it is a thing of.
#[derive(Clone, Debug, PartialEq)]
enum Place {
    Named(String),
    Program(String),
}

#[derive(Clone, Debug, PartialEq)]
struct Did {
    n: u64,
    who: Account,
    words: String,
    place: Place,
    link: String,
}

#[derive(Default)]
pub(crate) struct Now {
    reader: Option<(String, Option<u64>)>,
    did: Reread<Vec<Did>>,
    came: design::Arrivals<u64>,
    newest: design::Moves<(), Did>,
    unfolded: bool,
}

impl Now {
    pub(crate) fn shows(&self) -> bool {
        self.did.ready().is_some_and(|did| !did.is_empty())
    }
}

impl Sidebar {
    pub(crate) fn follow_now(&mut self, cx: &mut Context<Self>) {
        let reader = Some((self.chain.clone(), self.account));
        let the_same = self.chain.is_empty() | (self.now.reader == reader);
        if the_same {
            return;
        }
        self.now = Now {
            reader,
            ..Now::default()
        };
        self.read_now(cx);
    }

    fn read_now(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.now.did,
            |view, reading| newest(reading.host(), view.chain.clone(), view.account),
            Self::read_now,
        );
    }

    pub(crate) fn happening(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let did = self.now.did.ready()?;
        let newest = did.last()?;
        let drawn = self.desk_sensor(
            "sidebar-now-drawn",
            |view, bounds| view.desk_drawn.now = bounds,
            cx,
        );
        let now = div()
            .id("sidebar-now")
            .role(view::Role::Group)
            .aria_label("Now")
            .relative()
            .flex_none()
            .flex()
            .flex_col()
            .child(drawn);
        let is_one_row = ladder.touch & !self.now.unfolded;
        Some(match is_one_row {
            true => now.child(self.newest_alone(newest, ladder, theme, cx)),
            false => now.children(self.every_line(did, newest.n, ladder, theme, cx)),
        })
    }

    fn every_line(
        &self,
        did: &[Did],
        newest: u64,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let came = (self.now.came).turns(did.iter().map(|did| did.n), cx);
        let head = div()
            .child(
                design::sidebar_caption("Now", theme)
                    .font_weight(FontWeight::MEDIUM)
                    .flex_none(),
            )
            .child(beat(newest, came.contains_key(&newest), theme));
        let head = match ladder.touch {
            true => {
                let head = head.child(div().flex_1());
                (self.now_head(head, "Now", ladder, theme, cx)).into_any_element()
            }
            false => in_a_row(head)
                .h(ladder.row)
                .px(design::space::SM)
                .into_any_element(),
        };
        let rule = div()
            .p(design::space::SM)
            .child(div().border_t_1().border_color(theme.sidebar_border));
        let mut lines = vec![head];
        for did in did {
            let row = self.did_row(did, came.contains_key(&did.n), ladder, theme, cx);
            lines.push(row.into_any_element());
        }
        lines.push(rule.into_any_element());
        lines
    }

    fn now_head(
        &self,
        head: Div,
        said: impl Into<SharedString>,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let unfolded = self.now.unfolded;
        let turns = cx.listener(|view, _: &ClickEvent, _, cx| {
            view.now.unfolded = !view.now.unfolded;
            cx.notify();
        });
        let head = in_a_row(head)
            .id("now-head")
            .h(ladder.hit)
            .pl(design::space::SM)
            .cursor_pointer()
            .aria_expanded(unfolded)
            .on_click(turns)
            .child(design::sidebar_fold("now-fold", unfolded, ladder, theme));
        design::pressed(pressable(head, said), ladder)
    }

    fn newest_alone(
        &self,
        newest: &Did,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let height = ladder.hit;
        let moved = self.now.newest.row((), newest.clone(), cx);
        let before = moved
            .map(|moved| moved.from)
            .filter(|before| before.n != newest.n);
        let came = before.is_some();
        let line = |did: &Did, id: String, cx: &mut Context<Self>| {
            in_a_row(div())
                .id(ElementId::Name(id.into()))
                .w_full()
                .h(height)
                .children(self.said_of(did, ladder, theme, cx))
        };
        let before = before.map(|before| {
            line(&before, format!("now-was-{}", before.n), cx)
                .absolute()
                .left_0()
                .top(Rems(-height.0))
                .opacity(0.)
                .motion(design::comes_from(from(1., height).pose, ROLLS))
        });
        let line = line(newest, format!("now-{}", newest.n), cx).when(came, |line| {
            line.motion(design::comes_from(from(0., height).pose, ROLLS))
        });
        let rolls = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h(height)
            .overflow_hidden()
            .children(before)
            .child(line);
        let head = div().child(beat(newest.n, came, theme)).child(rolls);
        let said = format!("Now. {}: {}", newest.who.card.name, newest.words);
        self.now_head(head, said, ladder, theme, cx)
    }

    fn did_row(
        &self,
        did: &Did,
        came: bool,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let link = did.link.clone();
        let opens = cx.listener(move |view, _: &ClickEvent, _, cx| {
            view.open(Some(link.clone()), cx);
        });
        let row = design::sidebar_row(format!("now-{}", did.n), false, ladder, theme)
            .h(each(ladder))
            .cursor_pointer()
            .on_click(opens)
            .motion(rolls(came, each(ladder)))
            .children(self.said_of(did, ladder, theme, cx));
        pressable(row, format!("{}: {}", did.who.card.name, did.words))
    }

    fn said_of(
        &self,
        did: &Did,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> [Div; 3] {
        let wearer = Wearer::of(&did.who, self.portraits.as_ref(), cx);
        let place = match &did.place {
            Place::Named(name) => name.clone(),
            Place::Program(program) => self.rail_label(program),
        };
        let words = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_type(ladder.secondary)
            .child(did.words.clone());
        let place = design::sidebar_caption(place, theme)
            .flex_none()
            .max_w(relative(1. / 3.));
        [design::face(wearer, FACE, theme), words, place]
    }

    fn rail_label(&self, program: &str) -> String {
        let row = (self.rail.rows.iter()).find(|row| row.program == program);
        let name = || program.rsplit('/').next().unwrap_or(program).to_owned();
        row.map_or_else(name, |row| row.label.clone())
    }
}

fn each(ladder: &Ladder) -> Rems {
    match ladder.touch {
        true => ladder.hit,
        false => EACH,
    }
}

fn in_a_row(line: Div) -> Div {
    line.flex().items_center().gap(design::space::SM)
}

fn from(opacity: f32, below: Rems) -> Leg {
    Leg {
        pose: Pose {
            style: Some(StyleRefinement::default().opacity(opacity)),
            translate: Some([0., below.0 * design::ROOT as f32]),
            ..Default::default()
        },
        timing: ROLLS,
        alternate: false,
    }
}

fn rolls(came: bool, each: Rems) -> Motion {
    Motion {
        enter: came.then(|| from(0., each)),
        exit: Some(from(0., Rems(-each.0))),
        layout: Some(ROLLS),
        ..Default::default()
    }
}

fn beat(newest: u64, came: bool, theme: &Theme) -> Stateful<Div> {
    let big = Leg {
        pose: Pose {
            scale: Some(1.6),
            ..Default::default()
        },
        timing: design::TAP,
        alternate: false,
    };
    div()
        .id(ElementId::Name(format!("now-beat-{newest}").into()))
        .flex_none()
        .size(px(DOT))
        .rounded_full()
        .bg(theme.success)
        .motion(Motion {
            enter: came.then_some(big),
            ..Default::default()
        })
}

async fn newest(host: Host, chain: String, reader: Option<u64>) -> Result<Vec<Did>, Error> {
    let page = subscriptions_contract::PageRequest::default();
    let heard = host
        .query(subscriptions_contract::ask::Newest { page })
        .await?;
    let kept = heard.items.iter().filter_map(Open::read);
    let others = kept.filter(|newest: &Newest| Some(newest.by) != reader);
    let lines = stream::iter(others)
        .map(|newest| did(&host, &chain, newest))
        .buffered(SHOWN)
        .filter_map(ready);
    let mut shown: Vec<Did> = lines.take(SHOWN).collect().await;
    shown.reverse();
    Ok(shown)
}

async fn did(host: &Host, chain: &str, newest: Newest) -> Option<Did> {
    let number = newest.by;
    let asked = host.query(identity_contract::ask::Get { number }).await;
    let who = asked.ok().flatten()?;
    let is_a_program = matches!(who.control, Control::System { .. });
    if is_a_program {
        return None;
    }
    let link = ducklink::on_chain(chain, &newest.address)?;
    let at = ducklink::Link::parse(&link).ok()?;
    let is_a_post = (at.program == conversations_contract::PROGRAM) & (newest.kind == POSTED_KIND);
    let (link, words, place) = match is_a_post {
        true => said(host, at, &newest).await?,
        false => {
            let words = done(host, &at, &newest.kind).await?;
            (link, words, Place::Program(at.program))
        }
    };
    Some(Did {
        n: newest.n,
        who,
        words,
        place,
        link,
    })
}

async fn said(
    host: &Host,
    mut link: ducklink::Link,
    newest: &Newest,
) -> Option<(String, String, Place)> {
    let posted = conversations_contract::frame::decode::<Posted>(&newest.event)?;
    let tail: Vec<&str> = link.tail.iter().map(String::as_str).collect();
    let (at, _) = conversations_contract::link::of(&tail)?;
    link.tail = conversations_contract::link::path(&at, Some(posted.seq));
    let place = host.query(conversations_contract::ask::Label {
        resource: at.resource,
    });
    let (place, preview) = join(place, view::preview::read(host, &link, 1)).await;
    let PreviewBody::Words(words) = preview?.body else {
        return None;
    };
    let first = words.lines().find(|line| !line.trim().is_empty());
    let words = first.map_or_else(|| verb(&newest.kind).unwrap_or_default(), str::to_owned);
    let place = Place::Named(place.ok().flatten()?.title);
    Some((link.to_string(), words, place))
}

async fn done(host: &Host, at: &ducklink::Link, kind: &str) -> Option<String> {
    let title = of_link::<Named>(host, at).await?;
    if let Some(verb) = verb(kind) {
        return Some(format!("{verb} {}", short_of_its_state(&title, kind)));
    }
    let stands = of_link::<Stands>(host, at).await;
    Some(match stands {
        Some(standing) => format!("{}: {title}", word(standing.stage)),
        None => title,
    })
}

fn verb(kind: &str) -> Option<String> {
    let mut letters = kind.chars();
    let first = letters.next()?;
    let says_what_was_done = kind.ends_with("ed");
    says_what_was_done.then(|| first.to_uppercase().chain(letters).collect())
}

fn short_of_its_state<'a>(title: &'a str, kind: &str) -> &'a str {
    match title.rsplit_once(" · ") {
        Some((name, state)) if kind.starts_with(state) => name,
        _ => title,
    }
}

fn word(stage: Stage) -> String {
    match stage {
        Stage::Unstarted { word } | Stage::Over { word, .. } => word,
        Stage::UnderWay => "Under way".to_owned(),
        Stage::Waiting { .. } => "Waiting".to_owned(),
    }
}

#[cfg(test)]
mod tests;
