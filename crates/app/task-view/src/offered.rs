//! What stands under the question told on a card: the pictures it was asked with, the parts of the
//! answer recommended to it and that answer in one press, slid where nobody can take it back. All of
//! it comes at once, when the pictures are read, and what its asker changes since waits for a press,
//! so nobody answers with words they never saw. Beside where it is answered stands the press that
//! clears it off the list instead.
use gallery_view::{InPlace, PicturePlace, Still, Up, opens_in_place};
use view::design::{Kind, Ladder, Says, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful};
use working_view::asks::{Pressed, Under};
use working_view::lists::Look;

use crate::answering::{Offer, QuestionId, Stands};
use crate::list::List;
use crate::read::Pictured;

const FOR_GOOD: Words = crate::sentences::cant_be_undone;
const CHANGED: Words = crate::sentences::show_what_changed;
const WIDEST_PICTURE: f32 = 400.;
const WIDEST_ANSWER: Rems = rem(420.);

pub(crate) fn under(view: &List, look: &Look, cx: &mut Context<List>) -> Under {
    let told = view.yours.told().filter(|_| !view.yours_laid);
    let Some((at, question)) = told else {
        return Under::default();
    };
    let offer = Offer::of(&view.yours, question);
    let leads = offer.is_some();
    let id = QuestionId::of(question);
    let beside = id.as_ref().and_then(|id| clear(view, id, look, cx));
    let refused = id.as_ref().and_then(|id| refused(view, id, look));
    let Some(asked_with) = asked_with(view, at, look, cx) else {
        return Under {
            drawn: refused.into_iter().collect(),
            leads,
            beside,
        };
    };
    let parts = offer
        .as_ref()
        .and_then(|offer| parts(view, offer, look, cx));
    let answer = offer.as_ref().map(|offer| answer(view, offer, look, cx));
    let drawn = asked_with.into_iter().chain(parts).chain(answer);
    Under {
        drawn: drawn.chain(refused).collect(),
        leads,
        beside,
    }
}

/// None once it is answered.
fn clear(
    view: &List,
    question: &QuestionId,
    look: &Look,
    cx: &mut Context<List>,
) -> Option<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let (is_clearing, is_answering) = match view.yours.answering.stands(question) {
        Stands::Answered(_) => return None,
        Stands::Clearing { .. } => (true, false),
        Stands::Sent { .. } => (false, true),
        Stands::Asked | Stands::Refused(_) => (false, false),
    };
    let cleared = question.clone();
    let clears = cx.listener(move |view: &mut List, _: &ClickEvent, _, cx| {
        view.clear(&cleared, cx);
    });
    let button = design::button("asks-clear", say!(clear), ladder, theme, clears)
        .kind(Kind::Quiet)
        .busy(is_clearing)
        .enabled(!is_answering);
    Some(div().flex_none().child(button).into_any_element())
}

/// Why the last press on it, to answer or to clear, came to nothing.
fn refused(view: &List, question: &QuestionId, look: &Look) -> Option<AnyElement> {
    let Stands::Refused(said) = view.yours.answering.stands(question) else {
        return None;
    };
    let line = div()
        .id("asks-press-refused")
        .text_type(look.sizes.now)
        .text_color(look.theme.danger)
        .child(said.clone());
    Some(design::alerted(line).into_any_element())
}

/// None while they are read.
fn asked_with(
    view: &List,
    at: usize,
    look: &Look,
    cx: &mut Context<List>,
) -> Option<Option<AnyElement>> {
    let read = &view.yours.shown.pictures;
    if let Some(refusal) = read.failed() {
        let retry = cx.listener(|view: &mut List, _: &ClickEvent, _, cx| {
            view.read_its_pictures(cx);
        });
        let said = design::sentence(refusal);
        let refused = design::refused("asks-pictures", said, &look.ladder, &look.theme, retry);
        return Some(Some(refused.into_any_element()));
    }
    let pictures = read.ready()?;
    if pictures.is_empty() {
        return Some(None);
    }
    let place = PicturesAt {
        among: view.yours.shown.question.as_ref()?.names_its_pictures(),
        up: view.picture_up(),
    };
    let pictures = pictures.iter().enumerate().map(|(n, held)| match held {
        Pictured::Drawn(still) => picture(n, still, &place, look, cx),
        Pictured::NotShown(name) => not_shown(n, name, at, look, cx),
    });
    let pictures: Vec<_> = pictures.collect();
    let line = div()
        .id("asks-pictures")
        .flex()
        .gap(space::SM)
        .overflow_x_scroll()
        .children(pictures);
    Some(Some(line.into_any_element()))
}

/// Where a question's pictures stand on its card, and which of them is seen whole.
struct PicturesAt {
    among: String,
    up: Option<Up>,
}

fn picture(
    n: usize,
    still: &Still,
    at: &PicturesAt,
    look: &Look,
    cx: &mut Context<List>,
) -> Stateful<Div> {
    let Look { ladder, theme, .. } = look;
    let opens = cx.listener(move |view: &mut List, _: &ClickEvent, _, cx| {
        view.see_picture(n, cx);
    });
    let high: f32 = match ladder.touch {
        true => 150.,
        false => 132.,
    };
    let (wide, high) = view::picture::fit(still.size, (WIDEST_PICTURE, high));
    let (ground, plain) = (theme.surface, *theme);
    let cannot = say!(name_cant_be_shown_here, name = still.name);
    let image = (still.drawn())
        .size_full()
        .object_fit(ObjectFit::Contain)
        .with_loading(move || div().size_full().bg(ground).into_any_element())
        .with_fallback(move || cannot_show(cannot.clone(), &plain).into_any_element());
    let stands = div()
        .id(format!("asks-picture-{n}/stands"))
        .w(rem(f64::from(wide)))
        .h(rem(f64::from(high)))
        .max_w_full();
    let place = PicturePlace {
        files: &at.among,
        which: n as u64,
    };
    let stands = match place.holds(at.up.as_ref().map(Up::place)) {
        InPlace::Named(name) => stands.motion(opens_in_place(name)).child(image),
        InPlace::Beside => stands.child(image),
        InPlace::Gone => stands.bg(ground),
    };
    tile(n, say!(open_name, name = still.name), look)
        .on_click(opens)
        .child(stands)
}

fn not_shown(
    n: usize,
    name: &str,
    at: usize,
    look: &Look,
    cx: &mut Context<List>,
) -> Stateful<Div> {
    let opens = cx.listener(move |view: &mut List, _: &ClickEvent, _, cx| {
        view.pressed_yours(Pressed::Answer(at), cx);
    });
    tile(n, name.to_owned(), look)
        .aria_description(say!(opens_where_it_was_asked))
        .on_click(opens)
        .child(cannot_show(
            say!(name_cant_be_shown_here, name),
            &look.theme,
        ))
}

fn cannot_show(said: String, theme: &Theme) -> Div {
    design::quiet(said, theme).p(space::SM)
}

fn tile(n: usize, named: String, look: &Look) -> Stateful<Div> {
    let Look { ladder, theme, .. } = look;
    let tile = div()
        .id(format!("asks-picture-{n}"))
        .flex_none()
        .max_w_full()
        .border_1()
        .border_color(theme.border)
        .role(Role::Button)
        .aria_label(named)
        .focusable();
    design::focus_shown(design::pressed(tile, ladder), theme, |style| style)
}

fn for_good(look: &Look) -> Div {
    div()
        .text_type(look.sizes.small)
        .font_weight(FontWeight::MEDIUM)
        .text_color(look.theme.danger)
        .child(FOR_GOOD)
}

fn parts(
    view: &List,
    offer: &Offer<'_>,
    look: &Look,
    cx: &mut Context<List>,
) -> Option<AnyElement> {
    let stands = view.yours.answering.stands(offer.question);
    let is_given = !matches!(stands, Stands::Asked | Stands::Refused(_));
    let lines: Vec<_> = (0..offer.parts.len())
        .map(|n| part(n, offer, is_given, look, cx))
        .collect();
    let has_parts = !lines.is_empty();
    has_parts.then(|| {
        div()
            .id("asks-parts")
            .role(Role::Group)
            .aria_label(say!(what_to_answer_for))
            .flex()
            .flex_col()
            .children(lines)
            .into_any_element()
    })
}

fn part(
    n: usize,
    offer: &Offer<'_>,
    is_given: bool,
    look: &Look,
    cx: &mut Context<List>,
) -> Stateful<Div> {
    let Look { ladder, theme, .. } = look;
    let (part, taken) = offer.parts[n];
    let (question, name) = (offer.question.clone(), part.name.clone());
    let ticked = cx.listener(move |view: &mut List, _: &ClickEvent, _, cx| {
        view.tick(&question, &name, !taken, cx);
    });
    let ink = match taken {
        true => theme.foreground,
        false => theme.muted,
    };
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(div().text_color(ink).child(part.name.clone()))
        .children((!part.can_be_undone).then(|| for_good(look)));
    let line = div()
        .id(format!("asks-part-{n}"))
        .flex()
        .items_center()
        .gap(rem(10.))
        .min_h(ladder.hit)
        .py(space::XS)
        .text_type(ladder.body)
        .role(Role::CheckBox)
        .aria_label(part.name.clone())
        .when(!part.can_be_undone, |line| line.aria_description(FOR_GOOD))
        .aria_toggled(taken.into())
        .child(design::tick(taken, theme))
        .child(words);
    match is_given {
        true => line.aria_disabled(true),
        false => {
            let line = design::pressed_row(line, ladder)
                .focusable()
                .on_click(ticked);
            design::focus_shown(line, theme, |style| style)
        }
    }
}

fn answer(view: &List, offer: &Offer<'_>, look: &Look, cx: &mut Context<List>) -> AnyElement {
    let (is_sent, is_clearing) = match view.yours.answering.stands(offer.question) {
        Stands::Answered(said) => return answered(said.as_deref(), look).into_any_element(),
        Stands::Sent { .. } => (true, false),
        Stands::Clearing { .. } => (false, true),
        Stands::Refused(_) | Stands::Asked => (false, false),
    };
    let is_for_good = offer.says_something() && !offer.can_be_undone();
    let gives = match (offer.has_changed && !is_sent, is_for_good) {
        (true, _) => vec![changed(look, cx)],
        (false, true) => slid(view, offer, is_sent, look, cx),
        (false, false) => vec![pressed(offer, (is_sent, is_clearing), look, cx)],
    };
    div()
        .flex()
        .flex_col()
        .gap(space::SM)
        .when(!look.ladder.touch, |answer| answer.max_w(WIDEST_ANSWER))
        .children(gives)
        .into_any_element()
}

fn gives(offer: &Offer<'_>) -> impl Fn(&mut List, &mut Context<List>) + use<> {
    let (question, lines) = (offer.question.clone(), offer.lines());
    move |view: &mut List, cx: &mut Context<List>| view.answer(&question, lines.clone(), cx)
}

fn pressed(
    offer: &Offer<'_>,
    (is_sent, is_clearing): (bool, bool),
    look: &Look,
    cx: &mut Context<List>,
) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let gives = gives(offer);
    let click = cx.listener(move |view: &mut List, _: &ClickEvent, _, cx| gives(view, cx));
    let said = offer.recommended.answer.clone();
    let button = design::button("asks-recommended", said.clone(), ladder, theme, click)
        .named(say!(answer_with, answer = said))
        .wraps()
        .kind(Kind::Primary)
        .busy(is_sent)
        .enabled(offer.says_something() && !is_clearing);
    in_its_place(button, ladder)
}

/// Stands where the answer did, so a press meant for that one sends nothing.
fn changed(look: &Look, cx: &mut Context<List>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let shows = cx.listener(|view: &mut List, _: &ClickEvent, _, cx| view.show_what_changed(cx));
    let button = design::button("asks-recommended", CHANGED, ladder, theme, shows);
    in_its_place(button.kind(Kind::Outline), ladder)
}

fn in_its_place(button: impl IntoElement, ladder: &Ladder) -> AnyElement {
    div()
        .max_w_full()
        .when(!ladder.touch, Styled::self_start)
        .child(button)
        .into_any_element()
}

fn slid(
    view: &List,
    offer: &Offer<'_>,
    is_sent: bool,
    look: &Look,
    cx: &mut Context<List>,
) -> Vec<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let said = div()
        .text_type(ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .child(format!("“{}”", offer.recommended.answer));
    let gives = gives(offer);
    let slide = Says {
        slide: say!(slide_to_answer),
        done: say!(answering),
        glyph: "check",
    };
    let track = design::slide_to(
        "asks-slide",
        slide,
        (view.yours.answering.slid, is_sent),
        ladder,
        theme,
        cx,
        |view| &mut view.yours.answering.slid,
        move |view, _, cx| gives(view, cx),
    );
    vec![
        said.into_any_element(),
        for_good(look).into_any_element(),
        track,
    ]
}

fn answered(said: Option<&str>, look: &Look) -> Stateful<Div> {
    let Look { ladder, theme, .. } = look;
    let words = match said {
        Some(said) => say!(you_answered_with, answer = said),
        None => say!(you_answered_this_already).to_owned(),
    };
    let line = div()
        .id("asks-answered")
        .flex()
        .items_center()
        .gap(space::SM)
        .min_h(ladder.hit)
        .text_type(ladder.body)
        .text_color(theme.muted)
        .child(design::icon("check", ladder.icon_row).text_color(theme.success))
        .child(div().flex_1().min_w_0().child(words));
    design::announced(line)
}
