//! What came of the work: a card a thing its agents made, which unfolds the thing in its place.
use std::borrow::Cow;

use view::design::{LinkCard, LinkShows, LinkStanding, space};
use view::prelude::*;
use view::{Div, Memo, Stateful, Window};
use working_view::Line;

use super::Look;
use crate::Agents;
use crate::record::Says;
use crate::ui::{opened, toggler};
use crate::waits::made_stands;

const PART: &str = "conversation-made-part";
const MADE: &str = "conversation-made";
const FEW: usize = 3;

#[derive(Clone, PartialEq)]
struct Thing {
    link: String,
    label: Option<String>,
    program: String,
    stands: Option<Line>,
    is_unfolded: bool,
}

#[derive(Clone, PartialEq)]
struct Made {
    things: Vec<Thing>,
    too: usize,
    is_of_an_answer: bool,
}

fn key(link: &str) -> String {
    format!("made-{link}")
}

impl Made {
    fn of(view: &Agents) -> Option<Made> {
        let record = view.record();
        let (_, lead) = record.lead()?;
        let every = record.made_shown();
        let is_shown = record.rewound_to().is_none() && !every.is_empty();
        if !is_shown {
            return None;
        }
        let shown = match opened(view, MADE, false) {
            true => every.len(),
            false => every.len().min(FEW),
        };
        let things = every[..shown].iter().map(|link| Thing {
            link: link.clone(),
            label: record.labels.title(link).map(Cow::into_owned),
            program: ducklink::Link::parse(link)
                .map(|link| design::program_called(&link.program))
                .unwrap_or_default(),
            stands: (record.standings.answer(link))
                .and_then(|standing| made_stands(standing, lead.row.agent, view)),
            is_unfolded: opened(view, &key(link), false),
        });
        Some(Made {
            things: things.collect(),
            too: every.len() - shown,
            is_of_an_answer: matches!(record.said_under_the_face(), Some((Says::Answer(_), _))),
        })
    }

    fn drawn(&self, look: &Look, cx: &mut Context<Agents>) -> Stateful<Div> {
        let Look { ladder, theme, .. } = look;
        let cards = self.things.iter().enumerate().map(|(index, thing)| {
            let id = format!("{MADE}-{index}");
            let toggle = toggler(key(&thing.link), cx);
            let paned = thing.link.clone();
            let open = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                cx.host().open_link_beside(&paned);
            };
            let standing = thing.stands.as_ref().map(|line| LinkStanding {
                line: working_view::line(format!("{id}-stands"), line, None, theme, ladder)
                    .into_any_element(),
                words: line.words(),
                moved: None,
            });
            let card = LinkCard {
                link: &thing.link,
                label: thing.label.as_deref(),
                caption: Some(&thing.program),
                standing,
                unfolded: thing.is_unfolded,
                shows: LinkShows::Framed(|size| size.height / 3.),
                arriving: false,
                slim: false,
            };
            design::link_card(&id, card, ladder, theme, toggle, open)
        });
        let cards: Vec<_> = cards.collect();
        let too = (self.too > 0).then(|| {
            let label = say!(show_too_more, too = self.too);
            let every = toggler(MADE.to_owned(), cx);
            let more = design::button("conversation-made-more", label, ladder, theme, every);
            div().flex().child(more.kind(design::Kind::Quiet))
        });
        let head =
            (!self.is_of_an_answer).then(|| look.section("conversation-made-head", say!(made)));
        look.inset(div().id(MADE))
            .pt(match self.is_of_an_answer {
                true => space::LG,
                false => look.sizes.apart,
            })
            .flex()
            .flex_col()
            .children(head)
            .child(div().flex().flex_col().gap(space::XS).children(cards))
            .children(too)
    }
}

pub(super) fn part(cx: &Context<Agents>, look: Look) -> Memo {
    cx.part(PART, move |view, _, cx| {
        let made = Made::of(view)
            .map(|made| cx.memo(MADE, made.clone(), move |_, _, cx| made.drawn(&look, cx)));
        div().id(PART).flex_none().children(made)
    })
}
