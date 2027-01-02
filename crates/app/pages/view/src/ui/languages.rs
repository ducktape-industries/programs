//! The globe the page's languages open from, their list, and the line that says how the page stands in
//! the one it is read in.
use pages_contract::AccountNumber;
use view::design::{self, PickerList, space};
use view::prelude::*;
use view::{Anchor, Div};

use crate::languages::{Choice, Kept, PICKER, Stands, time_of};
use crate::{Cx, Kit, Pages, language_names, words};

const WIDE: view::Rems = design::rem(280.);
const WORDS_LEAST: view::Rems = design::rem(180.);

pub(super) fn button(view: &Pages, cx: Cx, k: &Kit) -> Option<AnyElement> {
    let picking = view.open_page.language.picking.as_ref();
    let is_on = picking.is_some() | view.reads_a_language();
    if !(view.offers_languages() | is_on) {
        return None;
    }
    let turn = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.turn_languages(cx));
    let globe = super::action(PICKER, "globe", words::LANGUAGES, is_on, turn, k);
    let is_unplaced = picking.is_some_and(|open| open.over.is_none());
    let place = is_unplaced.then(|| {
        let placed = cx.listener(|view: &mut Pages, bounds: &Bounds<Pixels>, window, cx| {
            view.place_languages(*bounds, window, cx)
        });
        sensor("pages-languages-at", div().size_full())
            .absolute()
            .inset_0()
            .on_bounds(placed)
    });
    let list = list(view, cx, k);
    let globe = design::picker_with(globe, list).children(place);
    Some(globe.into_any_element())
}

fn list(view: &Pages, cx: Cx, k: &Kit) -> Option<PickerList> {
    let language = &view.open_page.language;
    let open = language.picking.as_ref().filter(|_| language.is_read())?;
    let moved =
        cx.processor(|view: &mut Pages, index: usize, _, cx| view.move_in_languages(index, cx));
    let close = cx.listener(|view: &mut Pages, _: &(), _, cx| view.close_languages(cx));
    let list = design::picker_list(
        PICKER,
        words::LANGUAGES,
        open.over?,
        &open.search,
        &open.scroll,
        &k.ladder,
        &k.theme,
    )
    .out_from(Anchor::BottomRight, WIDE)
    .placeholder(words::SEARCH_LANGUAGES)
    .active(open.active)
    .on_move(moved)
    .on_dismiss(move |window, app| close(&(), window, app));
    let original = cx.listener(|view: &mut Pages, _: &(), _, cx| view.read_as_written(cx));
    let original = design::picker_choice(
        SharedString::from(format!("{PICKER}-original")),
        words::ORIGINAL,
        move |window, app| original(&(), window, app),
    )
    .picked(language.tag().is_none());
    let choices = language.choices().into_iter();
    Some(choices.fold(list.choice(original), |list, choice| {
        let is_picked = (language.tag()).is_some_and(|tag| tag.eq_ignore_ascii_case(&choice.tag));
        list.choice(offered(choice, cx).picked(is_picked))
    }))
}

fn offered(choice: Choice, cx: Cx) -> design::PickerChoice {
    let Choice { tag, kept } = choice;
    let called = language_names::called(&tag).to_owned();
    let own = language_names::own_name(&tag).filter(|own| *own != called);
    let kept = match kept {
        Some(Kept::Available) => Some(words::AVAILABLE),
        Some(Kept::Rotten) => Some(words::ROTTEN),
        Some(Kept::Begun) | None => None,
    };
    let caption: Vec<&str> = own
        .into_iter()
        .chain(kept.map(|kept| kept.said()))
        .collect();
    let id = SharedString::from(format!("{PICKER}-{tag}"));
    let picked = cx.listener(move |view: &mut Pages, _: &(), _, cx| view.read_in(tag.clone(), cx));
    let choice = design::picker_choice(id, called, move |window, app| picked(&(), window, app));
    match caption.is_empty() {
        true => choice,
        false => choice.caption(caption.join(" · ")),
    }
}

/// What the line says: of whom, in a sentence and a quieter one after it, and what it offers to do
/// beside going back.
struct Told {
    of: Option<AccountNumber>,
    says: String,
    beside: Option<String>,
    asks: Option<Words>,
}

impl Told {
    fn saying(says: String) -> Self {
        Self {
            of: None,
            says,
            beside: None,
            asks: None,
        }
    }

    fn of_agent(agent: AccountNumber, says: String, view: &Pages) -> Self {
        let parts = view.open_page.language.parts();
        let beside = parts.map(|(done, of)| words::parts_translated(done, of));
        Self {
            of: Some(agent),
            beside,
            ..Self::saying(says)
        }
    }

    fn asking(self, asks: Words) -> Self {
        Self {
            asks: Some(asks),
            ..self
        }
    }
}

fn written(view: &Pages, language: &str, beside: String, k: &Kit) -> Told {
    let writers = view.open_page.language.writers();
    let names: Vec<String> = writers.iter().map(|by| view.name_of(*by)).collect();
    let says = words::translated_by(language, &design::listed(&names), k.ladder.touch);
    Told {
        of: writers.first().copied(),
        beside: Some(beside),
        ..Told::saying(says)
    }
}

fn told(view: &Pages, cx: &App, k: &Kit) -> Option<Told> {
    let language = language_names::called(view.open_page.language.tag()?);
    let name = |agent| view.name_of(agent);
    let of = |agent, says| Told::of_agent(agent, says, view);
    Some(match view.open_page.language.stands()? {
        Stands::Unread => Told::saying(language.to_owned()),
        Stands::Asking => Told::saying(words::asking_to_translate(language)),
        Stands::NobodyAnswers => Told::saying(words::NO_AGENT_TO_TRANSLATE.to_owned()),
        Stands::Refused(why) => Told::saying(why).asking(words::ASK_AGAIN),
        Stands::Unmade => {
            Told::saying(words::not_in_language_yet(language)).asking(words::TRANSLATE_IT)
        }
        Stands::NothingToTranslate => Told::saying(words::NOTHING_TO_TRANSLATE.to_owned()),
        Stands::WasAsked {
            agent,
            is_just_asked,
        } => {
            let told = of(agent, words::was_asked_to_translate(&name(agent), language));
            match is_just_asked {
                true => told,
                false => told.asking(words::ASK_AGAIN),
            }
        }
        Stands::AtWork(agent) => of(agent, words::is_translating(&name(agent), language)),
        Stands::WaitsForAnAccount(agent, until) => {
            let time = until.map(|until| time_of(until, cx));
            of(
                agent,
                words::goes_on_translating(&name(agent), time.as_deref()),
            )
        }
        Stands::Waits(agent) => of(agent, words::goes_on_translating_later(&name(agent))),
        Stands::Stopped(agent) => {
            of(agent, words::stopped_translating(&name(agent))).asking(words::ASK_AGAIN)
        }
        Stands::Whole => written(view, language, words::TO_EDIT_SHOW_ORIGINAL.to_owned(), k),
        Stands::Behind(parts) => written(view, language, words::parts_changed_since(parts), k)
            .asking(words::TRANSLATE_IT),
    })
}

pub(super) fn line(view: &Pages, cx: Cx, k: &Kit) -> Option<AnyElement> {
    let told = told(view, cx, k)?;
    let (ladder, theme) = (&k.ladder, &k.theme);
    let face = told.of.map(|by| {
        let face = design::face(view.faces().of(by), ladder.avatar, theme);
        div().flex_none().child(face)
    });
    let beside = told.beside.map(|beside| design::quiet(beside, theme));
    let says = div()
        .flex_1()
        .min_w_0()
        .flex()
        .map(|says| match ladder.touch {
            true => says.flex_col().min_w(WORDS_LEAST),
            false => says.flex_wrap().items_baseline().gap(space::SM),
        })
        .child(div().min_w_0().child(told.says))
        .children(beside);
    let asks = told.asks.map(|asks| {
        let press =
            cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.ask_for_what_is_left(cx));
        small("pages-language-ask", asks, press, k)
    });
    let back = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.read_as_written(cx));
    let buttons = div()
        .flex_none()
        .flex()
        .gap(space::SM)
        .children(asks)
        .child(small(
            "pages-language-original",
            words::SHOW_ORIGINAL,
            back,
            k,
        ));
    let line = div()
        .id("pages-language")
        .px(space::BLOCK)
        .py(space::SM)
        .flex()
        .when(ladder.touch, |line| line.flex_wrap())
        .items_center()
        .gap(space::SM)
        .border_b_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .children(face)
        .child(says)
        .child(buttons);
    Some(line.into_any_element())
}

fn small(
    id: &'static str,
    label: Words,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    k: &Kit,
) -> Div {
    let button = design::button(id, label, &k.ladder, &k.theme, press)
        .kind(design::Kind::Outline)
        .small();
    div().flex_none().child(button)
}
