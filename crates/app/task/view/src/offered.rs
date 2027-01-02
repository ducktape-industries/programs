//! The pictures a wait names and the press to clear it without an answer.
use gallery_view::{InPlace, PicturePlace, Still, Up, opens_in_place};
use view::design::{Kind, rem, space};
use view::prelude::*;
use view::{Div, Stateful};
use working_view::asks::{Pressed, Under};
use working_view::lists::Look;

use crate::answering::{QuestionId, Stands};
use crate::list::List;
use crate::read::Pictured;

const WIDEST_PICTURE: f32 = 400.;

pub(crate) fn under(view: &List, look: &Look, cx: &mut Context<List>) -> Under {
    let told = view.yours.told().filter(|_| !view.yours_laid);
    let Some((at, question)) = told else {
        return Under::default();
    };
    let id = QuestionId::of(question);
    let beside = id.as_ref().map(|id| clear(view, id, look, cx));
    let refused = id.as_ref().and_then(|id| refused(view, id, look));
    let drawn = asked_with(view, at, look, cx)
        .into_iter()
        .chain(refused)
        .collect();
    Under {
        drawn,
        leads: false,
        beside,
    }
}

fn clear(view: &List, question: &QuestionId, look: &Look, cx: &mut Context<List>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let is_clearing = matches!(
        view.yours.answering.stands(question),
        Stands::Clearing { .. }
    );
    let cleared = question.clone();
    let clears = cx.listener(move |view: &mut List, _: &ClickEvent, _, cx| {
        view.clear(&cleared, cx);
    });
    let button = design::button("asks-clear", say!(clear), ladder, theme, clears)
        .kind(Kind::Quiet)
        .busy(is_clearing);
    div().flex_none().child(button).into_any_element()
}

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
fn asked_with(view: &List, at: usize, look: &Look, cx: &mut Context<List>) -> Option<AnyElement> {
    let read = &view.yours.shown.pictures;
    if let Some(refusal) = read.failed() {
        let retry = cx.listener(|view: &mut List, _: &ClickEvent, _, cx| {
            view.read_its_pictures(cx);
        });
        let said = design::sentence(refusal);
        let refused = design::refused("asks-pictures", said, &look.ladder, &look.theme, retry);
        return Some(refused.into_any_element());
    }
    let pictures = read.ready()?;
    if pictures.is_empty() {
        return None;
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
    Some(line.into_any_element())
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
