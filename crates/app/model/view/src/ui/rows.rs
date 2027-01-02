//! The accounts: one row each under its provider, headed by the face of whoever added it, with how much of it
//! is left on a bar. A row that comes to stand another way is lit once, one that moves slides to its place, and
//! one at work says whom it answers in a part of its own, which alone is drawn as its calls come and go.
use view::design::{Face, Ladder, Tone, space};
use view::prelude::*;
use view::{Div, FontWeight, Memo, Rems, Stateful, relative};

use super::caption;
use super::controls::opens;
use super::tanks::ink;
use crate::at_work::Working;
use crate::login::Shown;
use crate::sifted::{Sort, same_provider};
use crate::words::{OneLimit, Stand, Told};
use crate::{MenuOf, Models, key, login, registered, words};

/// The faces of those answered that are shown; the rest are counted.
const FACES: usize = 4;

const FACE: Face = Face::of(28.);
const BAR: Rems = design::rem(6.);

fn identity(
    view: &Models,
    told: &Told,
    place: Option<usize>,
    theme: &Theme,
    ladder: &Ladder,
) -> (Stateful<Div>, Option<Div>) {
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
        .max_w_full()
        .text_type(ladder.secondary)
        .text_color(colour)
        .child(line.collect::<Vec<_>>().join(" · "));
    let said = match shown {
        Some(Shown::Asking) => design::spinner_after(said, theme),
        _ => said,
    };
    let place = place.map(|place| {
        let place = div().child(place.to_string());
        place.flex_none().text_color(theme.muted)
    });
    let title = div()
        .min_w_0()
        .font_weight(FontWeight::SEMIBOLD)
        .child(words::title(told));
    let name = div().max_w_full().flex().gap(space::SM);
    let name = name.children(place).child(title);
    let on_row = view.on_row(&account).map(|row| {
        let line = div()
            .id(SharedString::from(format!("account-said-{slug}")))
            .w_full()
            .text_type(ladder.secondary);
        match &row.refused {
            Some(why) => line.text_color(theme.danger).child(why.clone()),
            None => design::spinner_after(line.text_color(theme.muted).child(say!(sending)), theme),
        }
    });
    let identity = div()
        .id(SharedString::from(format!("account-who-{slug}")))
        .flex()
        .min_w_0()
        .child(name);
    if ladder.touch {
        let below = div()
            .flex()
            .flex_col()
            .gap(space::HAIR)
            .child(said)
            .children(on_row);
        return (identity, Some(below));
    }
    let identity = identity
        .flex_wrap()
        .items_baseline()
        .gap_x(space::MD)
        .child(said)
        .children(on_row);
    (identity, None)
}

/// How an account stands: whom it answers now, or one word with what goes with it.
fn standing(
    view: &Models,
    told: &Told,
    working: &Working,
    cx: &App,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let slug = key(&registered(told));
    let stand = told.standing.stand;
    let tone = stand.tone().colour(theme);
    let word = div()
        .id(SharedString::from(format!("account-state-{slug}")))
        .font_weight(FontWeight::MEDIUM)
        .text_color(match stand.tone() {
            Tone::Good | Tone::Quiet => theme.muted,
            Tone::Warning | Tone::Danger => tone,
        })
        .child(stand.word());
    let is_told_by_its_work = stand == Stand::Ready && working.calls > 0;
    let word = (!is_told_by_its_work).then_some(word);
    let back = told
        .left
        .back
        .as_ref()
        .filter(|back| !told.usage.shows_reset(back));
    let back = back.map(|back| div().child(say!(back_at, at = back.said)));
    let is_anothers_to_mend = stand.is_out_of_use() && !view.is_mine(told);
    let mended_by = words::mended_by(told, view.owners.names());
    let mended_by = mended_by.filter(|_| is_anothers_to_mend);
    let says_it_all = mended_by.is_some() && stand != Stand::NotRunning;
    let note = told.standing.note.clone().filter(|_| !says_it_all);
    let notes = note.into_iter().chain(mended_by);
    let notes = notes.map(|note| caption(note, theme, ladder).max_w_full());
    let cell = div()
        .min_w_0()
        .min_h(ladder.avatar_inline.side)
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(space::SM)
        .text_type(ladder.secondary)
        .children(at_work(view, working, theme, ladder))
        .children(word)
        .children(back)
        .children(notes);
    let moved = view.stood.row(slug.clone(), stand, cx);
    let times = moved.as_ref().map_or(0, |moved| moved.times);
    let id = SharedString::from(format!("account-standing-{slug}-{times}"));
    match moved {
        Some(_) => design::lit(cell, id, tone, theme.foreground, design::LIT),
        None => cell.id(id),
    }
}

fn answers(working: &Working) -> String {
    say!(answers_on_the_way, calls = working.calls)
}

/// Whom an account answers and how many calls at once. The light over the words says that it goes on; the
/// count turns as calls begin and end.
fn at_work(view: &Models, working: &Working, theme: &Theme, ladder: &Ladder) -> Option<Div> {
    if working.calls == 0 {
        return None;
    }
    let words = answers(working);
    let count = working.calls.to_string();
    let lit = |id: &'static str, words: &str| {
        let words = (!words.is_empty()).then(|| div().id(id).child(words.to_owned()));
        words.map(|words| design::gleams(words, theme.highlight, theme))
    };
    let said = div()
        .flex()
        .flex_none()
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.highlight);
    let said = match words.split_once(&count) {
        Some((before, after)) => said
            .children(lit("before", before))
            .child(design::rolling("count", count.clone(), ladder.secondary))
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
    let line = div().flex().flex_wrap().items_center().gap_x(space::SM);
    Some(line.child(faces.children(more)).child(said))
}

fn heard(view: &Models, working: &Working) -> String {
    let names = working.askers.iter().filter_map(|asker| {
        let asker = view::accounts::Principal::Account(*asker);
        view.owners.names().name(&asker).map(str::to_owned)
    });
    let heard: Vec<String> = std::iter::once(answers(working)).chain(names).collect();
    heard.join(", ")
}

/// What is known to be left of an account that somebody can still use.
fn part_of(told: &Told) -> Option<u32> {
    let part = told.left.part;
    part.filter(|_| !told.standing.stand.is_out_of_use())
}

fn bar(told: &Told, part: u32, is_at_work: bool, theme: &Theme) -> Stateful<Div> {
    let share = part as f32 / words::ALL_OF_IT as f32;
    let slug = key(&registered(told));
    let first = on_bar(told);
    let label = first.map_or_else(|| words::title(told), |first| first.called.clone());
    div()
        .id(SharedString::from(format!("account-usage-{slug}")))
        .role(Role::Meter)
        .aria_label(label)
        .aria_value(words::part_left(part))
        .aria_numeric_value(f64::from(share))
        .aria_min_numeric_value(0.)
        .aria_max_numeric_value(1.)
        .w_full()
        .h(BAR)
        .bg(theme.surface_raised)
        .child(
            div()
                .id("fill")
                .h_full()
                .w(relative(share))
                .bg(ink(told, is_at_work, theme))
                .motion(design::changes()),
        )
}

/// An account's bar and the line under it, which move with its calls.
fn gauge(view: &Models, told: &Told, cx: &mut Context<Models>) -> Option<Memo> {
    let at_work = view.at_work.clone()?;
    let account = registered(told);
    let id = SharedString::from(format!("account-at-work-{}", key(&account)));
    Some(cx.part(id.clone(), move |view, window, cx| {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let gauge = div().id(id.clone()).flex().flex_col().gap(space::XS);
        let asked = account.clone();
        let working = at_work.tells(move |at_work| at_work.of(&asked.provider, &asked.name));
        let Some(told) = view.told(&account) else {
            return gauge;
        };
        let is_at_work = working.calls > 0;
        let heard = is_at_work.then(|| heard(view, &working));
        let part = part_of(told);
        let bar = part.map(|part| bar(told, part, is_at_work, &theme));
        let first = on_bar(told);
        let first = first.map(|first| caption(first.named(), &theme, &ladder));
        let standing = standing(view, told, &working, cx, &theme, &ladder);
        gauge
            .when_some(heard, |gauge, heard| {
                gauge.role(Role::Group).aria_label(heard)
            })
            .children(bar)
            .child(two_ends(standing, first, &ladder))
    }))
}

/// Two things said on one line, one at each end, and one under the other under a finger.
fn two_ends(one: impl IntoElement, other: Option<impl IntoElement>, ladder: &Ladder) -> Div {
    let line = div().flex();
    let line = match ladder.touch {
        true => line.flex_col(),
        false => line.flex_wrap().justify_between().gap_x(space::LG),
    };
    line.child(one).children(other)
}

fn on_bar(told: &Told) -> Option<&OneLimit> {
    let part = part_of(told)?;
    let first = told.usage.first.as_ref()?;
    (first.left == part).then_some(first)
}

/// What else was read of the account, or why nothing was.
fn usage(
    view: &Models,
    told: &Told,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let account = registered(told);
    let slug = key(&account);
    let read = &told.usage;
    if read.is_empty() {
        let asks_again = told.is_read_again_by_asking && view.me.is_some();
        let again = asks_again.then(|| read_again(told, account, cx, theme, ladder));
        let why = format!("{} · {}", say!(usage_unknown), told.unread);
        let line =
            caption(why, theme, ladder).id(SharedString::from(format!("account-unread-{slug}")));
        return div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(space::SM)
            .child(line.max_w_full())
            .children(again);
    }
    let first = read.first.iter().filter(|_| on_bar(told).is_none());
    let others = first.chain(&read.others).map(OneLimit::told);
    let others: Vec<String> = others.collect();
    let others = others.join(" · ");
    let others = (!others.is_empty()).then(|| caption(others, theme, ladder).max_w_full());
    let read_at = read.read_at.clone();
    let read_at = read_at.map(|read_at| caption(read_at, theme, ladder).max_w_full());
    let past = read.past.iter();
    let past = past.map(|line| caption(line.clone(), theme, ladder));
    div().flex().flex_col().children(past).child(two_ends(
        div().max_w_full().children(others),
        read_at,
        ladder,
    ))
}

fn read_again(
    told: &Told,
    account: model_contract::Registered,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let id = SharedString::from(format!("account-reread-{}", key(&account)));
    let again = cx.listener(move |view: &mut Models, _: &ClickEvent, _, cx| {
        view.ask_usage(account.clone(), cx);
    });
    design::button(id, say!(read_again), ladder, theme, again)
        .named(say!(read_usage_again_told, told = words::title(told)))
        .kind(design::Kind::Quiet)
        .small()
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
    let trigger = opens(view, &of, button, cx, ladder).flex_none();
    if !ladder.touch {
        return Some(trigger);
    }
    let reach = design::hit_reach(ladder.icon, ladder);
    let trigger = trigger.ml_auto().mr(-reach);
    Some(trigger.when(!ladder.narrow, |trigger| trigger.my(-space::MD)))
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
    let title = words::title(told);
    let heard = match is_numbered {
        true => say!(told_place_of_of, told = title, place, of),
        false => title,
    };
    let size = match ladder.touch {
        true => ladder.avatar,
        false => FACE,
    };
    let owner = view.owners.faces().of(told.account.owner);
    let left = part_of(told).map(|part| {
        let left = div().id(SharedString::from(format!("account-left-{slug}")));
        let is_empty = part == 0;
        left.flex_none()
            .font_weight(FontWeight::SEMIBOLD)
            .when(is_empty, |left| left.text_color(theme.muted))
            .child(words::part_left(part))
    });
    let again = sign_in_again(view, told, cx, theme, ladder);
    let (beside, under) = match ladder.touch {
        true => (None, again),
        false => (again, None),
    };
    let (identity, below) = identity(view, told, is_numbered.then_some(place), theme, ladder);
    let head = design::wraps(div().flex(), ladder)
        .items_start()
        .when(!ladder.touch, |head| head.gap_x(space::LG))
        .child(design::beside(identity))
        .children(left.map(|left| left.when(ladder.touch, |left| left.ml(space::LG))))
        .children(beside)
        .children(menu(view, told, cx, theme, ladder));
    let head = div()
        .flex()
        .flex_col()
        .gap(space::HAIR)
        .child(head)
        .children(below);
    let body = div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .child(head)
        .children(gauge(view, told, cx))
        .child(usage(view, told, cx, theme, ladder))
        .children(under.map(|button| div().pt(space::XS).flex().flex_col().child(button)));
    let row = div()
        .id(SharedString::from(format!("account-{slug}")))
        .role(Role::Group)
        .aria_label(heard)
        .motion(design::reorders())
        .w_full()
        .flex()
        .items_start()
        .gap_x(space::MD)
        .py(space::MD);
    design::wraps(row, ladder)
        .child(div().flex_none().child(design::face(owner, size, theme)))
        .child(design::beside(body))
}

/// How many of one provider's accounts are ready and when the next one is, where the page's own first line
/// counts others beside them. It is said of all there are, whichever are shown, since what matters is whether
/// that provider answers.
fn how_they_stand(same: &[Told], every: usize) -> Option<String> {
    let of = same.len();
    let is_told_already = of == every || of < 2;
    if is_told_already {
        return None;
    }
    let ready = say!(ready_of_all, ready = words::ready(same), of);
    let next = words::next_back(same);
    let next = next.map(|back| say!(next_back_at, at = back.said));
    let said: Vec<String> = std::iter::once(ready).chain(next).collect();
    Some(said.join(" · "))
}

fn provider(view: &Models, same: &[Told], every: usize, theme: &Theme, ladder: &Ladder) -> Div {
    let provider = &same[0].account.provider;
    let called = words::provider(provider, view.served.ways());
    let name = div()
        .id(SharedString::from(format!("accounts-of-{provider}")))
        .role(Role::Heading)
        .aria_level(2)
        .text_type(ladder.title)
        .font_weight(FontWeight::SEMIBOLD)
        .child(called);
    let stand = how_they_stand(same, every);
    div()
        .flex()
        .flex_wrap()
        .items_baseline()
        .justify_between()
        .gap_x(space::LG)
        .pt(space::LG)
        .pb(space::XS)
        .border_b_1()
        .border_color(theme.border)
        .child(name)
        .children(stand.map(|stand| caption(stand, theme, ladder)))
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
        .py(space::BLOCK)
        .flex()
        .flex_col()
        .items_start()
        .gap(space::SM)
        .child(caption(say!(no_account_matches), theme, ladder))
        .child(show_all.kind(design::Kind::Outline))
}

pub(super) fn list(
    view: &Models,
    held: &[Told],
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let mut body = div().flex().flex_col();
    let mut is_any_shown = false;
    for same in held.chunk_by(same_provider) {
        let shown = view.shown(same);
        if shown.is_empty() {
            continue;
        }
        is_any_shown = true;
        body = body.child(provider(view, same, held.len(), theme, ladder));
        for told in shown {
            let place = same.iter().position(|one| std::ptr::eq(one, told));
            let place = place.map_or(0, |place| place + 1);
            body = body.child(row(view, told, (place, same.len()), cx, theme, ladder));
        }
    }
    match is_any_shown {
        true => body.into_any_element(),
        false => none_shown(cx, theme, ladder).into_any_element(),
    }
}
