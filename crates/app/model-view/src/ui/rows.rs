//! The accounts: one row each under its provider, in fixed columns for a pointer and stacked under a
//! finger. A row that comes to stand another way is lit once, one that moves slides to its place, and
//! one at work says whom it answers in a part of its own, which alone is drawn as its calls come and go.
use view::design::{Ladder, Tone, space, width};
use view::prelude::*;
use view::{Div, FontWeight, Memo, Rems, Stateful};

use super::caption;
use super::controls::opens;
use crate::at_work::Working;
use crate::login::Shown;
use crate::sifted::{Sort, same_provider};
use crate::words::{Stand, Told};
use crate::{MenuOf, Models, key, login, registered, words};

/// The faces of those answered that are shown; the rest are counted.
const FACES: usize = 4;

const NAME_AT_LEAST: Rems = design::rem(160.);
const NAME_AT_MOST: Rems = design::rem(240.);

/// Room for how many answers are on the way beside three faces.
const STANDING: Rems = design::rem(200.);

fn identity(
    view: &Models,
    told: &Told,
    ordinal: Option<Div>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let account = registered(told);
    let slug = key(&account);
    let names_login = view.is_mine(told) && told.account.kind == model_contract::Kind::Grant;
    let shown = view.login_of(&account).filter(|_| names_login);
    let who = match shown {
        Some(shown) => login::words(shown),
        None => view.added_by(Some(told.account.owner)),
    };
    let line = std::iter::once(who).chain(words::key_name(told).map(str::to_owned));
    let colour = match shown {
        Some(Shown::Failed(_)) => theme.danger,
        _ => theme.muted,
    };
    let said = div()
        .id(SharedString::from(format!("account-login-{slug}")))
        .text_type(ladder.caption)
        .text_color(colour)
        .child(line.collect::<Vec<_>>().join(" · "));
    let said = match shown {
        Some(Shown::Asking) => design::spinner_after(said, theme),
        _ => said,
    };
    let title = words::title(told);
    let name = div().font_weight(FontWeight::MEDIUM).child(title);
    let name = match ordinal {
        Some(ordinal) => {
            let line = div().flex().gap(space::SM).child(ordinal);
            line.child(name.flex_1().min_w_0())
        }
        None => name,
    };
    let on_row = view.on_row(&account).map(|row| {
        let line = div()
            .id(SharedString::from(format!("account-said-{slug}")))
            .text_type(ladder.caption);
        match &row.refused {
            Some(why) => line.text_color(theme.danger).child(why.clone()),
            None => design::spinner_after(line.text_color(theme.muted).child(say!(sending)), theme),
        }
    });
    div()
        .id(SharedString::from(format!("account-who-{slug}")))
        .flex()
        .flex_col()
        .gap(space::HAIR)
        .min_w_0()
        .child(name)
        .child(said)
        .children(on_row)
}

fn state(
    view: &Models,
    told: &Told,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let slug = key(&registered(told));
    let stand = told.standing.stand;
    let colour = match stand.tone() {
        Tone::Quiet => theme.muted,
        tone => tone.colour(theme),
    };
    let word = div()
        .id(SharedString::from(format!("account-state-{slug}")))
        .text_color(colour)
        .child(stand.word());
    let is_anothers_to_mend = stand.is_out_of_use() && !view.is_mine(told);
    let mended_by = words::mended_by(told, view.owners.names());
    let mended_by = mended_by.filter(|_| is_anothers_to_mend);
    let says_it_all = mended_by.is_some() && stand != Stand::NotRunning;
    let note = told.standing.note.clone().filter(|_| !says_it_all);
    let notes = note.into_iter().chain(mended_by);
    let notes = notes.map(|note| caption(note, theme, ladder));
    let line = div().flex().gap_x(space::SM).child(word);
    let line = match ladder.touch {
        true => line.flex_wrap().items_center().justify_between(),
        false => line.flex_col(),
    };
    let cell = div()
        .flex()
        .flex_col()
        .gap(space::HAIR)
        .min_w_0()
        .child(line.children(at_work(view, told, cx)))
        .children(notes);
    let moved = view.stood.row(slug.clone(), stand, cx);
    let times = moved.as_ref().map_or(0, |moved| moved.times);
    let id = SharedString::from(format!("account-standing-{slug}-{times}"));
    match moved {
        Some(_) => design::lit(cell, id, colour, theme.foreground, design::LIT),
        None => cell.id(id),
    }
}

fn at_work(view: &Models, told: &Told, cx: &mut Context<Models>) -> Option<Memo> {
    let at_work = view.at_work.clone()?;
    let account = registered(told);
    let id = SharedString::from(format!("account-at-work-{}", key(&account)));
    Some(cx.part(id.clone(), move |view, window, cx| {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let account = account.clone();
        let working = at_work.tells(move |at_work| at_work.of(&account.provider, &account.name));
        at_work_mark(view, div().id(id.clone()), &working, &theme, &ladder)
    }))
}

/// Whom an account answers and how many calls at once. The light over the words says that it goes on; the
/// count turns as calls begin and end.
fn at_work_mark(
    view: &Models,
    mark: Stateful<Div>,
    working: &Working,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    if working.calls == 0 {
        return mark;
    }
    let words = say!(answers_on_the_way, calls = working.calls);
    let count = working.calls.to_string();
    let lit = |id: &'static str, words: &str| {
        let words = (!words.is_empty()).then(|| div().id(id).child(words.to_owned()));
        words.map(|words| design::gleams(words, theme.foreground, theme))
    };
    let said = div().flex().flex_none().text_type(ladder.caption);
    let said = match words.split_once(&count) {
        Some((before, after)) => said
            .children(lit("before", before))
            .child(design::rolling("count", count.clone(), ladder.caption))
            .children(lit("after", after)),
        None => said.children(lit("after", &words)),
    };
    let faces = working.askers.iter().take(FACES).map(|asker| {
        let wearer = view.owners.faces().of(*asker);
        design::face(wearer, ladder.avatar_inline, theme)
    });
    let more = working.askers.len().saturating_sub(FACES);
    let more = (more > 0).then(|| caption(format!("+{more}"), theme, ladder));
    let faces = div().flex().items_center().gap(space::XXS).children(faces);
    let names = working.askers.iter().filter_map(|asker| {
        let asker = view::accounts::Principal::Account(*asker);
        view.owners.names().name(&asker).map(str::to_owned)
    });
    let heard = std::iter::once(words.clone()).chain(names);
    let heard: Vec<String> = heard.collect();
    mark.role(Role::Group)
        .aria_label(heard.join(", "))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::XS)
        .when(!ladder.touch, |mark| mark.pt(space::HAIR))
        .child(said)
        .child(faces.children(more))
}

fn usage(
    view: &Models,
    told: &Told,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let account = registered(told);
    let slug = key(&account);
    let asks_again = told.is_read_again_by_asking && view.me.is_some();
    let again = asks_again.then(|| {
        let again = cx.listener(move |view: &mut Models, _: &ClickEvent, _, cx| {
            view.ask_usage(account.clone(), cx);
        });
        let id = SharedString::from(format!("account-reread-{slug}"));
        design::button(id, say!(read_again), ladder, theme, again)
            .named(say!(read_usage_again_told, told = words::title(told)))
            .kind(design::Kind::Quiet)
            .flush()
    });
    let is_unread = told.bars.is_empty() && told.past.is_empty();
    let is_small_beside_the_name = !ladder.touch && !is_unread;
    let unknown = is_unread.then(|| {
        div()
            .id(SharedString::from(format!("account-unread-{slug}")))
            .flex()
            .flex_col()
            .child(say!(usage_unknown))
            .child(caption(told.unread.clone(), theme, ladder))
            .child(div().flex().children(again))
    });
    let takes_calls = told.standing.stand.takes_calls();
    let last = told.bars.len().checked_sub(1);
    let says_when = last.filter(|last| !ladder.touch | (*last == 0));
    let meters = told.bars.iter().enumerate().map(|(at, bar)| {
        let id = SharedString::from(format!("account-usage-{slug}-{}", bar.window));
        let (label, reading) = (bar.label.clone(), bar.reading.clone());
        let meter = design::meter(id, label, reading, bar.share, ladder, theme)
            .note(bar.note.clone())
            .rests(!takes_calls);
        let meter = match told.read_at.clone().filter(|_| says_when == Some(at)) {
            Some(read_at) => meter.beside_the_note(read_at),
            None => meter,
        };
        match ladder.touch {
            true => div()
                .flex_1()
                .flex_basis(design::rem(width::LABEL))
                .min_w_0()
                .child(meter)
                .into_any_element(),
            false => meter.in_a_line().into_any_element(),
        }
    });
    let meters = match ladder.touch {
        true => div().flex().flex_wrap().gap(space::LG).children(meters),
        false => div().flex().flex_col().gap(space::XXS).children(meters),
    };
    let read_at = told.read_at.iter().filter(|_| says_when.is_none());
    let lines = told.past.iter().chain(read_at);
    div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .min_w_0()
        .when(is_small_beside_the_name, |cell| cell.pt(space::HAIR))
        .children(unknown)
        .children((!told.bars.is_empty()).then_some(meters))
        .children(lines.map(|line| caption(line.clone(), theme, ladder)))
}

fn sign_in_again(
    view: &Models,
    told: &Told,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let held = &told.account;
    let slug = key(&registered(told));
    let word = match held.kind {
        model_contract::Kind::Grant => say!(sign_in_again),
        model_contract::Kind::Key => say!(enter_new_key),
        model_contract::Kind::None => return None,
    };
    view.puts_back(told).then(|| {
        let account = held.clone();
        let again = cx.listener(move |view: &mut Models, _: &ClickEvent, _, cx| {
            view.sign_in_again(account.clone(), cx);
        });
        design::button(
            SharedString::from(format!("account-again-{slug}")),
            word,
            ladder,
            theme,
            again,
        )
        .named(format!("{word}, {}", words::title(told)))
        .kind(design::Kind::Outline)
        .into_any_element()
    })
}

fn menu(
    view: &Models,
    told: &Told,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Div> {
    let of = MenuOf::Row(registered(told));
    if view.items(&of).is_empty() {
        return None;
    }
    let opened = of.clone();
    let open = cx.listener(move |view: &mut Models, _: &ClickEvent, _, cx| {
        view.open_menu(opened.clone(), cx);
    });
    let glyph = design::icon("ellipsis", ladder.icon);
    let name = say!(more_actions_told, told = words::title(told));
    let button = design::icon_button(of.opener(), glyph, name, ladder, theme, open);
    Some(opens(view, &of, button, cx, ladder))
}

/// `place` is where the account stands among its provider's in the order calls use them, which only that
/// order numbers.
fn row(
    view: &Models,
    told: &Told,
    (place, of): (usize, usize),
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let slug = key(&registered(told));
    let is_numbered = view.sifted.sort == Sort::Use;
    let ordinal = is_numbered.then(|| {
        let ordinal = div().flex_none().text_color(theme.muted);
        ordinal.child(place.to_string())
    });
    let state = state(view, told, cx, theme, ladder);
    let usage = usage(view, told, cx, theme, ladder);
    let again = sign_in_again(view, told, cx, theme, ladder);
    let menu = menu(view, told, cx, theme, ladder);
    let title = words::title(told);
    let heard = match is_numbered {
        true => say!(told_place_of_of, told = title, place, of),
        false => title,
    };
    let frame = div()
        .id(SharedString::from(format!("account-{slug}")))
        .role(Role::Group)
        .aria_label(heard)
        .motion(design::reorders())
        .border_b_1()
        .border_color(theme.border);
    match ladder.touch {
        true => {
            let identity = identity(view, told, ordinal, theme, ladder);
            let head = design::wraps(div().flex().gap(space::SM), ladder)
                .items_start()
                .child(design::beside(identity))
                .children(menu.map(|menu| menu.flex_none()));
            frame
                .flex()
                .flex_col()
                .gap(space::SM)
                .p(space::BLOCK)
                .child(head)
                .child(state)
                .child(usage)
                .children(again.map(|button| div().flex().flex_col().child(button)))
        }
        false => frame
            .flex()
            .flex_wrap()
            .items_start()
            .gap(space::LG)
            .py(space::MD)
            .children(ordinal.map(|ordinal| ordinal.w(space::XL)))
            .child(
                identity(view, told, None, theme, ladder)
                    .flex_1()
                    .flex_basis(NAME_AT_LEAST)
                    .max_w(NAME_AT_MOST),
            )
            .child(
                div()
                    .flex_none()
                    .w(STANDING)
                    .flex()
                    .flex_col()
                    .gap(space::XS)
                    .child(state)
                    .children(again.map(|button| div().flex().child(button))),
            )
            .child(
                usage
                    .flex_1()
                    .flex_basis(design::rem(width::SIDE))
                    .min_w_0(),
            )
            .child(div().flex_none().ml_auto().min_w(ladder.hit).children(menu)),
    }
}

/// How many of one provider's accounts are ready, and when the next one is. It is said of all there are,
/// whichever are shown, since what matters is whether that provider answers.
fn how_they_stand(same: &[Told]) -> Option<String> {
    let of = same.len();
    let ready = same
        .iter()
        .filter(|told| told.standing.stand == Stand::Ready);
    let ready = say!(ready_of_all, ready = ready.count(), of);
    let backs = same.iter().filter_map(|told| told.left.back.as_ref());
    let next = backs.min_by_key(|back| back.at);
    let next = next.map(|back| say!(next_back_at, at = back.said));
    let said: Vec<String> = std::iter::once(ready).chain(next).collect();
    (of > 1).then(|| said.join(" · "))
}

fn none_shown(cx: &mut Context<Models>, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let show_all = cx.listener(|view: &mut Models, _: &ClickEvent, _, cx| view.show_all(cx));
    let show_all = design::button(
        "accounts-show-all",
        say!(show_all_accounts),
        ladder,
        theme,
        show_all,
    );
    div()
        .id("accounts-none-shown")
        .flex()
        .flex_col()
        .items_start()
        .gap(space::SM)
        .child(caption(say!(no_account_matches), theme, ladder))
        .child(show_all.kind(design::Kind::Outline))
}

pub(super) fn list(
    view: &Models,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let message = |line: Stateful<Div>| {
        let line = line.py(space::BLOCK);
        line.when(ladder.touch, |line| line.px(space::BLOCK))
            .into_any_element()
    };
    let held = match &*view.served.held {
        Loadable::Ready(held) | Loadable::Reloading(held, _) => held,
        Loadable::Failed(refusal) => {
            let again = cx.listener(|view: &mut Models, _: &ClickEvent, _, cx| view.read_held(cx));
            let refusal = design::sentence(refusal);
            let line = design::refused("accounts", refusal, ladder, theme, again);
            return line.into_any_element();
        }
        Loadable::Idle | Loadable::Loading(_) => {
            let accounts = design::coming(
                "accounts-loading",
                say!(reading_model_accounts),
                ladder,
                theme,
            );
            let accounts = match ladder.touch {
                true => accounts,
                false => accounts.inset(),
            };
            let accounts = accounts.rows(design::Lead::Icon, design::placeholder::PAGE);
            return accounts.build().into_any_element();
        }
    };
    if held.accounts.is_empty() {
        let about = caption(say!(model_accounts_agents_run_on), theme, ladder);
        let nothing = div()
            .id("accounts-empty")
            .flex()
            .flex_col()
            .gap(space::XS)
            .child(say!(no_model_account_yet))
            .children(ladder.touch.then_some(about));
        return message(nothing);
    }
    let mut body = div().flex().flex_col();
    let mut is_any_shown = false;
    for same in held.accounts.chunk_by(same_provider) {
        let shown = view.shown(same);
        if shown.is_empty() {
            continue;
        }
        is_any_shown = true;
        let provider = &same[0].account.provider;
        let id = SharedString::from(format!("accounts-of-{provider}"));
        let head = design::section_head(
            id,
            words::provider(provider, view.served.ways()),
            ladder,
            theme,
        );
        let head = head.children(how_they_stand(same));
        body = body.child(head.when(!ladder.touch, |head| head.px_0()));
        for told in shown {
            let place = same.iter().position(|one| std::ptr::eq(one, told));
            let place = place.map_or(0, |place| place + 1);
            body = body.child(row(view, told, (place, same.len()), cx, theme, ladder));
        }
    }
    match is_any_shown {
        true => body.into_any_element(),
        false => message(none_shown(cx, theme, ladder)),
    }
}
