//! What the page's conversations are about: the thing by its own title with how its program says it
//! stands, or, about nothing else, the words that were asked. A press opens it.
use harness_contract::Place;
use harness_contract::rooms::named_now;
use resource_trait::Resource;
use store::standings::Stage;
use view::design::{Face, rem, space};
use view::faces::Wearer;
use view::prelude::*;
use view::{Div, FontWeight, Memo, Stateful, Window};

use super::{Ink, Look, said_in};
use crate::Agents;
use crate::places::Opening;
use crate::record::State;
use crate::spoken::Ask;
use crate::ui::said::Text;
use crate::words::{conversation_label, when};

const PART: &str = "conversation-about";
const HEAD: &str = "conversation-head";
const PRESS: &str = "conversation-open";
const FACE: Face = Face::of(28.);

#[derive(Clone, PartialEq)]
enum About {
    Thing {
        title: Option<String>,
        icon: &'static str,
        kind: Option<String>,
        stands: Option<(String, Ink)>,
        link: String,
    },
    Asked {
        wearer: Wearer,
        name: String,
        aside: String,
        said: Text,
        link: Option<String>,
    },
    Called(String),
}

fn kind(at: Option<Resource>, program: &str, is_told: bool) -> Option<String> {
    let resource = at.filter(|resource| resource.program == program);
    let Some(resource) = resource else {
        return (!is_told).then(|| design::program_called(program));
    };
    let called = resource_trait::called(&resource);
    let last = called.rsplit(' ').next();
    let number = last.filter(|last| last.parse::<u64>().is_ok());
    let number = number.map(str::to_owned);
    number.or_else(|| (!is_told).then(|| design::capital(&called)))
}

fn stands(record: &State, link: &str) -> Option<(String, Ink)> {
    let said = |word: &str, ink: Ink| Some((word.to_owned(), ink));
    match &record.standings.answer(link)?.stage {
        Stage::Unstarted { word } => said(word, Ink::Muted),
        Stage::UnderWay => said(say!(active), Ink::Muted),
        Stage::Waiting { .. } => said(say!(waiting), Ink::Muted),
        Stage::Over { word, tone } => said(word, Ink::of(*tone)),
    }
}

pub(super) fn asker(view: &Agents, ask_by: Option<u64>, name: Option<&String>) -> (Wearer, String) {
    match (ask_by, name) {
        (Some(account), _) => (view.faces().of(account), view.called().name(account)),
        (None, Some(name)) => (Wearer::program(name.clone()), name.clone()),
        (None, None) => {
            let name = say!(this_network);
            (Wearer::program(name), name.to_owned())
        }
    }
}

impl About {
    fn of(view: &Agents) -> Option<About> {
        let record = view.record();
        let (_, bearing) = record.lead()?;
        if let Some(link) = record.about() {
            let program = ducklink::Link::parse(link).ok()?.program;
            let stands = stands(&record, link);
            let at = Place::of_key(&bearing.row.place);
            let at = at.map(|place| named_now(place.resource(), view.keeps_rooms.program()));
            let unnamed = || conversation_label(&bearing.row, view.called());
            let title = record.labels.heard(link);
            return Some(About::Thing {
                title: title.map(|title| title.cloned().unwrap_or_else(unnamed)),
                icon: view.kinds().icon(&program),
                kind: kind(at, &program, stands.is_some()),
                stands,
                link: link.clone(),
            });
        }
        let Some((_, ask)) = record.asked_on_top() else {
            let called = conversation_label(&bearing.row, view.called());
            return Some(About::Called(called));
        };
        Some(About::asked(view, &record, ask))
    }

    fn asked(view: &Agents, record: &State, ask: &Ask) -> About {
        let (wearer, name) = asker(view, ask.by, ask.name.as_ref());
        let at = ask.at.as_ref();
        let place = at.map(|spot| said_in(view, record, &spot.resource));
        let time = when(record.now, ask.time, say!(yesterday_in_text));
        let aside = [place, Some(time)].into_iter().flatten();
        let opens = at.and_then(|spot| Opening::said_at(view.keeps_rooms.program(), spot));
        About::Asked {
            wearer,
            name,
            aside: aside.collect::<Vec<_>>().join(", "),
            said: Text::of(&ask.words, &record.labels, view.called().names),
            link: opens.and_then(|opening| opening.link(&view.chain)),
        }
    }

    fn drawn(&self, view: &Agents, look: &Look, cx: &mut Context<Agents>) -> Stateful<Div> {
        let Look {
            sizes,
            ladder,
            theme,
            ..
        } = look;
        let title = |title: String| {
            design::heading("conversation-title", title, 1, theme)
                .text_type(sizes.title)
                .font_weight(FontWeight::SEMIBOLD)
        };
        let press = |label: String, link: &str| {
            let (address, link) = (link.to_owned(), link.to_owned());
            let opens =
                move |_: &ClickEvent, _: &mut Window, cx: &mut App| cx.host().open_link(&link);
            design::pressed_row(div().id(PRESS).absolute().inset_0(), ladder)
                .resource(address)
                .role(Role::Link)
                .aria_label(label)
                .focusable()
                .on_click(opens)
        };
        let chevron = || design::chevron(ladder, theme).flex_none();
        let head = look
            .inset(div().id(HEAD))
            .min_h(ladder.hit)
            .py(rem(14.))
            .flex()
            .items_center()
            .gap(space::LG)
            .border_b_1()
            .border_color(theme.border);
        let words = div().flex_1().min_w_0().flex().flex_col().gap(space::XXS);
        match self {
            About::Called(called) => head.child(words.child(title(called.clone()))),
            About::Asked {
                wearer,
                name,
                aside,
                said,
                link,
            } => {
                let opens = link.as_ref();
                let opens = opens.map(|link| press(say!(open_what_name_asked, name), link));
                let goes = opens.is_some().then(chevron);
                let who = div()
                    .relative()
                    .when(opens.is_some(), |who| who.min_h(ladder.hit))
                    .children(opens)
                    .flex()
                    .items_center()
                    .gap(space::SM)
                    .child(design::face(wearer.clone(), FACE, theme))
                    .child(super::before::said_by(name, aside, look))
                    .children(goes);
                let read = (view.called().names, &view.fences);
                let said = said.whole("conversation-asked", sizes.title, read, cx, theme, ladder);
                head.child(words.child(who).child(said))
            }
            About::Thing {
                title: called,
                icon,
                kind,
                stands,
                link,
            } => {
                let label = match called {
                    Some(called) => say!(open_called, called),
                    None => say!(open_what_this_is_about).to_owned(),
                };
                let stands = stands.as_ref().map(|(word, ink)| {
                    let told = div().text_color(ink.hue(theme));
                    told.child(word.clone())
                });
                let dot = (kind.is_some() && stands.is_some()).then(|| div().child("·"));
                let meta = div()
                    .id("conversation-kind")
                    .flex()
                    .items_center()
                    .gap(space::XXS)
                    .text_type(sizes.small)
                    .text_color(theme.muted)
                    .child(design::icon(icon, rem(14.)).mr(space::XXS))
                    .children(kind.clone())
                    .children(dot)
                    .children(stands);
                let called = match called {
                    Some(called) => title(called.clone()).into_any_element(),
                    None => {
                        let id = "conversation-title-loading".to_owned();
                        crate::ui::placeholders::words(id, theme, ladder).into_any_element()
                    }
                };
                head.relative()
                    .child(press(label, link))
                    .child(words.child(called).child(meta))
                    .child(chevron())
            }
        }
    }
}

pub(super) fn drawn(view: &Agents, look: &Look, cx: &mut Context<Agents>) -> Option<Stateful<Div>> {
    let about = About::of(view)?;
    Some(about.drawn(view, look, cx).pt_0())
}

pub(super) fn part(cx: &Context<Agents>, look: Look) -> Memo {
    cx.part(PART, move |view, _, cx| {
        let headed = div().id(PART).flex_none();
        let Some(about) = About::of(view) else {
            return headed;
        };
        let head = cx.memo(HEAD, about.clone(), move |view, _, cx| {
            about.drawn(view, &look, cx)
        });
        headed.child(head)
    })
}
