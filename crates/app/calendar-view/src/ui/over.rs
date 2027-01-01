//! Sheets over the days: the actions on an event, how the days are shown, where something moves to,
//! which clock to go by, whose days stand here and the event form.
use calendar_contract::{List, Shift, Step};
use view::Div;
use view::design::{self, space};
use view::prelude::*;
use view::wire::TextChange;

use super::{Look, block, find, form, here, pasting, picks};
use crate::days::At;
use crate::moves::Moving;
use crate::offers::{Menu, Offer, Over};
use crate::places::{self, City};
use crate::{Calendar, words};

/// How many places, or people, a search shows.
const FOUND: usize = 40;

pub(super) fn sheet(view: &Calendar, look: Look, cx: &Context<Calendar>) -> Option<AnyElement> {
    match &view.over {
        Some(Over::Menu(menu)) => {
            let offers = view.offers(*menu);
            Some(offered(menu_name(view, *menu), offers, look, cx))
        }
        Some(Over::Here(of)) if look.ladder.touch => Some(here::sheet(view, of, look, cx)),
        Some(Over::Move(moving)) if !moving.is_dropped => Some(moves(view, moving, look, cx)),
        Some(Over::Clock(typed)) => Some(clock(view, typed, look, cx)),
        Some(Over::Whose(typed)) => Some(whose(view, typed, look, cx)),
        Some(Over::Find(finding)) => Some(find::sheet(view, finding, look, cx)),
        Some(Over::Address) => Some(pasting::sheet(view, look, cx)),
        _ if !look.alone => view
            .form
            .as_ref()
            .map(|form| form::sheet(view, form, look, cx)),
        _ => None,
    }
}

fn menu_name(view: &Calendar, menu: Menu) -> String {
    match menu {
        Menu::Event => view.open_title(),
        Menu::Days => say!(how_the_days_are_shown).to_owned(),
    }
}

/// The lines of a menu, as a sheet.
pub(super) fn offered(
    name: String,
    offers: Vec<Offer>,
    look: Look,
    cx: &Context<Calendar>,
) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let rows = offers.into_iter().enumerate().map(|(place, offer)| {
        let does = offer.does;
        let click = cx.listener(move |view: &mut Calendar, _: &ClickEvent, window, cx| {
            view.does(does.clone(), window, cx);
        });
        let id = SharedString::from(format!("calendar-menu-{place}"));
        let row = design::sheet_row(id, offer.words, ladder, theme, click).icon(offer.icon);
        let row = if offer.is_danger { row.danger() } else { row };
        if offer.is_picked {
            row.hint(say!(shown_now))
        } else {
            row
        }
    });
    let rows: Vec<_> = rows.collect();
    let closes = cx.listener(|view: &mut Calendar, _: &(), _, cx| view.closes_over(cx));
    design::sheet("calendar-menu", name.clone(), ladder, theme)
        .on_dismiss(closes)
        .child(design::sheet_title(
            "calendar-menu-head",
            name,
            ladder,
            theme,
        ))
        .children(rows)
        .into_any_element()
}

/// A sheet with what it asks, scrolled where there is more than fits, and its buttons at its foot.
pub(super) struct Asks {
    pub(super) id: &'static str,
    pub(super) title: String,
    /// What stays in reach however far the rest is scrolled.
    pub(super) stays: Option<AnyElement>,
    pub(super) body: Vec<AnyElement>,
    pub(super) foot: Option<AnyElement>,
}

impl Asks {
    pub(super) fn drawn(self, look: Look, cx: &Context<Calendar>) -> AnyElement {
        let Look { ladder, theme, .. } = look;
        let is_form = self.id == form::SHEET;
        let closes = cx.listener(move |view: &mut Calendar, _: &(), _, cx| match is_form {
            true => view.step_back(cx),
            false => view.closes_over(cx),
        });
        let id = |part: &str| SharedString::from(format!("{}-{part}", self.id));
        let head = design::sheet_title(id("head"), self.title.clone(), ladder, theme);
        let fields = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(space::MD)
            .px(space::BLOCK)
            .py(space::MD)
            .children(self.body);
        let inside = div().id(id("body")).flex_1().min_h_0().overflow_y_scroll();
        let (over, inside) = match self.stays {
            Some(stays) => {
                let stays = div().px(space::BLOCK).pt(space::MD).child(stays);
                let over = div().flex_none().child(head).child(stays);
                (Some(over), inside.child(fields))
            }
            None => (None, inside.child(head).child(fields)),
        };
        let foot = self.foot.map(|foot| {
            div()
                .flex_none()
                .px(space::BLOCK)
                .pt(space::SM)
                .pb(space::MD)
                .child(foot)
        });
        design::changing_sheet(self.id, self.title, ladder, theme)
            .on_dismiss(closes)
            .children(over)
            .child(inside)
            .children(foot)
            .into_any_element()
    }
}

pub(super) fn problem(why: String, look: Look) -> AnyElement {
    div()
        .id("calendar-problem")
        .role(Role::Alert)
        .aria_live(view::accesskit::Live::Polite)
        .text_type(look.ladder.secondary)
        .text_color(look.theme.danger)
        .child(why)
        .into_any_element()
}

fn head(words: impl Into<SharedString>, look: Look) -> AnyElement {
    let words = div().font_weight(look.theme.strong).child(words.into());
    words.into_any_element()
}

/// Where something goes, and what comes too early once it is there.
fn moves(view: &Calendar, moving: &Moving, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let days = picks::Days {
        id: "calendar-move-days",
        label: say!(move_it_to),
        shown: moving.month,
        picked: Some(moving.to.0.day),
        least: None,
        by_week: look.alone,
        takes: |view, day, cx| {
            if let Some(moving) = view.moving_mut() {
                moving.takes_the_day(day);
            }
            view.asks_of_the_move(cx);
            cx.notify();
        },
        turns: |view, day, cx| {
            if let Some(moving) = view.moving_mut() {
                moving.month = day;
            }
            cx.notify();
        },
    };
    let mut body = vec![days.drawn(view, look, cx)];
    if moving.to.0.minute.is_some() {
        let changed = cx.listener(|view: &mut Calendar, _: &TextChange, _, cx| {
            if let Some(moving) = view.moving_mut() {
                moving.takes_the_clock();
            }
            view.asks_of_the_move(cx);
            cx.notify();
        });
        let input = Input::new("calendar-move-clock", &moving.clock, say!(at_what_time))
            .placeholder(say!(at_what_time))
            .autocorrect(false)
            .on_change(changed);
        let field = design::field(input, ladder, theme).label(say!(at_what_time));
        body.push(field.into_any_element());
    }
    // the month beside it may be another one than the day that is picked
    let when = words::when(moving.to.0, moving.to.1, view.today);
    body.push(head(when, look));
    let shifts = view.shifts();
    let count = |shifts: &[Shift]| {
        shifts
            .iter()
            .filter(|shift| shift.kept_by.is_none())
            .count()
    };
    let others = shifts.as_deref().map(count).unwrap_or_default() as u64;
    match &shifts {
        Some(shifts) if !shifts.is_empty() => {
            let things = shifts.len() as u64;
            body.push(head(say!(would_come_too_early, things), look));
            body.extend(shifts.iter().map(|shift| shifted(view, shift, look)));
            body.extend(stays(view, look));
        }
        Some(_) => {}
        None => {
            let words = match view.why_no_shifts() {
                Some(refused) => problem(design::sentence(refused), look),
                None => design::quiet(say!(looking_at_what_comes_after), theme).into_any_element(),
            };
            body.push(words);
        }
    }
    body.extend(moving.refused.clone().map(|why| problem(why, look)));
    let foot = verbs(moving, others, shifts.is_some(), look, cx);
    let name = moving.title.clone();
    let title = match moving.proposed_to {
        Some(_) => say!(another_time_for, name),
        None => say!(move_name_to, name),
    };
    let asks = Asks {
        id: "calendar-move",
        title,
        stays: None,
        body,
        foot: Some(foot),
    };
    asks.drawn(look, cx)
}

/// What comes too early: where it is, where it would go, and whether its people can.
fn shifted(view: &Calendar, shift: &Shift, look: Look) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let title = view.name_of(shift.to.event, &shift.title);
    let was = At::read(&shift.starts)
        .map(|at| words::day_beside(at.day))
        .unwrap_or_default();
    let to = At::read(&shift.to.starts)
        .map(|at| words::at(at, view.today))
        .unwrap_or_default();
    let agent = shift
        .people
        .first()
        .filter(|first| view.everybody.is_agent(**first));
    let about = match (shift.kept_by, agent, shift.busy.is_empty()) {
        (Some(agent), ..) => say!(it_stays_since, name = view.named(agent)),
        (_, Some(agent), _) => say!(does_it_then, name = view.named(*agent)),
        (_, None, false) => {
            let names = view.all_named(&shift.busy, shift.busy.len());
            say!(are_busy_then, names, n = shift.busy.len() as u64)
        }
        (_, None, true) if shift.people.is_empty() => String::new(),
        _ => {
            let names = view.all_named(&shift.people, shift.people.len());
            say!(are_free_then, names, n = shift.people.len() as u64)
        }
    };
    let goes = shift.kept_by.is_none().then(|| {
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(space::XS)
            .child(div().text_color(theme.muted).child(was))
            .child(design::icon("arrow-right", ladder.icon_row).text_color(theme.muted))
            .child(div().font_weight(theme.strong).child(to))
    });
    let lead = shift
        .people
        .first()
        .map(|first| block::face(view, *first, look));
    let name = div().min_w_0().flex_1().whitespace_normal().child(title);
    let line = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::SM)
        .child(name)
        .children(goes);
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(space::HAIR)
        .child(line)
        .child(
            div()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(about),
        );
    div()
        .flex()
        .gap(space::SM)
        .pb(space::SM)
        .border_b_1()
        .border_color(theme.border)
        .children(lead)
        .child(words)
        .into_any_element()
}

/// What comes before it, which no move of it changes.
fn stays(view: &Calendar, look: Look) -> Option<AnyElement> {
    let whole = view.answers.whole.ready()?.as_ref()?;
    let steps: Vec<Step> = whole.before.iter().filter_map(|step| step.read()).collect();
    if steps.is_empty() {
        return None;
    }
    let lines = steps.into_iter().map(|step| {
        let day = At::read(&step.starts)
            .map(|at| words::day_beside(at.day))
            .unwrap_or_default();
        div().child(say!(name_and_day, name = step.title, day))
    });
    let head = design::quiet(say!(before_it_so_they_stay), look.theme);
    let all = div()
        .flex()
        .flex_col()
        .gap(space::XXS)
        .child(head)
        .children(lines);
    Some(all.into_any_element())
}

fn verbs(
    moving: &Moving,
    others: u64,
    is_answered: bool,
    look: Look,
    cx: &Context<Calendar>,
) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let may = moving.has_moved() & is_answered;
    let alone = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| view.moves(false, cx));
    if moving.proposed_to.is_some() {
        let proposes = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| view.proposes(cx));
        let words = say!(propose_it);
        let button = design::button("calendar-propose-it", words, ladder, theme, proposes)
            .kind(design::Kind::Primary)
            .busy(moving.out.is_some())
            .enabled(may);
        return foot(look).child(button).into_any_element();
    }
    let button = |id: &'static str, words: String| (id, words);
    let (first, second) = match (moving.repeats(), others) {
        (true, _) => {
            let once = button("calendar-move-once", say!(only_this_time).to_owned());
            let every = button(
                "calendar-move-every",
                say!(every_time_from_then_on).to_owned(),
            );
            (once, Some(every))
        }
        (false, 0) => (button("calendar-move-it", say!(move_it).to_owned()), None),
        (false, others) => {
            let all = button("calendar-move-all", say!(move_all, things = others + 1));
            let words = say!(only_name, name = moving.title.clone());
            (all, Some(button("calendar-move-alone", words)))
        }
    };
    let is_with_others = !moving.repeats() & (others > 0);
    let moves = cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| {
        view.moves(is_with_others, cx);
    });
    let first = design::button(first.0, first.1, ladder, theme, moves)
        .kind(design::Kind::Primary)
        .busy(moving.out.is_some())
        .enabled(may);
    let second = second.map(|(id, words)| match is_with_others {
        true => design::button(id, words, ladder, theme, alone)
            .enabled(may & moving.out.is_none())
            .into_any_element(),
        false => {
            let every = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| {
                view.moves_every_time(cx);
            });
            design::button(id, words, ladder, theme, every)
                .enabled(may & moving.out.is_none())
                .into_any_element()
        }
    });
    foot(look).child(first).children(second).into_any_element()
}

fn foot(look: Look) -> Div {
    let foot = div().flex().gap(space::SM);
    if look.alone {
        foot.flex_col()
    } else {
        foot.flex_wrap()
    }
}

pub(super) fn search(
    id: &'static str,
    typed: &TextField,
    words: &'static str,
    looks: fn(&mut Calendar, &mut Context<Calendar>),
    cx: &Context<Calendar>,
) -> Input {
    let changed = cx.listener(move |view: &mut Calendar, _: &TextChange, _, cx| looks(view, cx));
    Input::new(id, typed, words)
        .placeholder(words)
        .autocorrect(false)
        .on_change(changed)
}

pub(super) fn searched(input: Input, look: Look) -> AnyElement {
    let field = design::field(input, look.ladder, look.theme);
    field.lead("search").into_any_element()
}

/// A clock the reader can go by.
struct Choice {
    /// The place they say, none for wherever their device is.
    says: Option<&'static str>,
    name: SharedString,
    about: String,
    /// Whose hour stands beside it.
    zone: Option<&'static str>,
    is_picked: bool,
}

impl Choice {
    fn device(view: &Calendar) -> Choice {
        let zone = view.zone_here();
        Choice {
            says: None,
            name: say!(same_as_this_device).into(),
            about: zone.map(words::place).unwrap_or_default(),
            zone,
            is_picked: view.goes_by_the_device(),
        }
    }

    /// Many cities go by one clock, and only the one it is called by stands for it.
    fn city(view: &Calendar, city: City) -> Choice {
        let is_said = !view.goes_by_the_device() & (view.zone() == Some(city.zone));
        Choice {
            says: Some(city.zone),
            name: city.name.into(),
            about: city.country.to_owned(),
            zone: Some(city.zone),
            is_picked: is_said && places::name(city.zone) == Some(city.name),
        }
    }

    fn drawn(self, view: &Calendar, look: Look, cx: &Context<Calendar>) -> AnyElement {
        let says = self.says;
        let picks = cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| {
            view.goes_by(says, cx);
        });
        let id = match says {
            Some(zone) => format!("calendar-zone-{zone}-{}", self.name),
            None => "calendar-zone-here".to_owned(),
        };
        let id = SharedString::from(id);
        let hour = self.zone.and_then(|zone| view.hour_in(zone));
        design::sheet_row(id, self.name, look.ladder, look.theme, picks)
            .picked(self.is_picked)
            .about(self.about)
            .when_some(hour, |row, minute| row.hint(words::clock(minute)))
            .into_any_element()
    }
}

/// Which place's clock the reader goes by: their device's, or that of any city they look for.
fn clock(view: &Calendar, typed: &TextField, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let found = places::found(&typed.text(), FOUND);
    let first = found.first().map(|city| city.zone);
    let takes_the_first = cx.listener(move |view: &mut Calendar, _: &(), _, cx| {
        if first.is_some() {
            view.goes_by(first, cx);
        }
    });
    let field = search(
        "calendar-look-for-place",
        typed,
        say!(look_for_a_place),
        |_, cx| cx.notify(),
        cx,
    );
    let field = field.on_submit(takes_the_first);
    let choices: Vec<Choice> = match typed.is_blank() {
        true => {
            let said = view.zone().filter(|_| !view.goes_by_the_device());
            let said = said.map(|zone| Choice::city(view, places::head_of(zone)));
            std::iter::once(Choice::device(view)).chain(said).collect()
        }
        false => {
            let cities = found.into_iter();
            cities.map(|city| Choice::city(view, city)).collect()
        }
    };
    let rows = choices.into_iter().map(|one| one.drawn(view, look, cx));
    let rows: Vec<AnyElement> = rows.collect();
    let nothing = rows
        .is_empty()
        .then(|| design::quiet(say!(no_such_place), theme));
    let rows = div()
        .id("calendar-zones")
        .role(Role::RadioGroup)
        .aria_label(say!(which_clock))
        .flex()
        .flex_col()
        .children(rows)
        .children(nothing);
    let tells = view.zone().filter(|_| view.may_write()).map(|zone| {
        let tells = view.told_zone().is_some_and(|told| told == zone);
        let turns = cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| {
            view.tells_the_clock(!tells, cx);
        });
        let is_free = !view.sends.is_out();
        let words = say!(tell_others_my_clock);
        let switch = design::checkbox(
            "calendar-tells",
            words,
            tells,
            is_free,
            ladder,
            theme,
            turns,
        );
        let about = design::quiet(say!(what_others_see_of_my_clock), theme);
        div()
            .flex()
            .flex_col()
            .gap(space::XXS)
            .child(switch)
            .child(about)
            .into_any_element()
    });
    let mut body = vec![rows.into_any_element()];
    body.extend(tells);
    let asks = Asks {
        id: "calendar-clock-sheet",
        title: say!(which_clock).to_owned(),
        stays: Some(searched(field, look)),
        body,
        foot: None,
    };
    asks.drawn(look, cx)
}

/// Everybody's days, or the reader's alone.
fn narrows(
    view: &Calendar,
    look: Look,
    cx: &Context<Calendar>,
) -> Option<impl IntoElement + use<>> {
    let me = view.account?;
    let picked = match view.only.is_everybody() {
        true => Some(0),
        false => view.only.is_alone(me).then_some(1),
    };
    let choices = [
        ("calendar-of-everybody", say!(everybody)),
        ("calendar-of-mine", say!(only_me)),
    ];
    let choices = choices.map(|(id, words)| (ElementId::Name(id.into()), words.into()));
    let picks = cx.processor(move |view: &mut Calendar, at: usize, _, cx| {
        view.narrows_to(Some(me).filter(|_| at == 1), cx);
    });
    let (ladder, theme) = (look.ladder, look.theme);
    let id = "calendar-of";
    let of = design::segmented(id, say!(whose_days), ladder, theme, picked, choices, picks);
    Some(div().flex().child(of.when(ladder.touch, Styled::w_full)))
}

/// Whose days stand here for this reader, and which lists of other apps for everybody.
fn whose(view: &Calendar, typed: &TextField, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let whom = view
        .kept
        .as_ref()
        .map(|kept| kept.whom.clone())
        .unwrap_or_default();
    let field = search(
        "calendar-look-for-whom",
        typed,
        say!(look_for_somebody),
        |_, cx| cx.notify(),
        cx,
    );
    let stays = div().flex().flex_col().gap(space::SM);
    let stays = stays
        .child(searched(field, look))
        .children(narrows(view, look, cx));
    let mut body = Vec::new();
    let found = view.finds(typed);
    let everybody: Vec<u64> = match typed.is_blank() {
        true => view.everybody.all().take(FOUND).collect(),
        false => found.iter().take(FOUND).map(|known| known.number).collect(),
    };
    let asked = whom.asked(&view.only, &view.everybody, view.account);
    let people = everybody.into_iter().map(|account| {
        let is_on = asked.contains(&account);
        let turns = cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| {
            if !view.only.is_everybody() {
                view.presses_person(account, cx);
                return;
            }
            view.keeps(
                |kept| match is_on {
                    true => kept.whom.turns(account),
                    false => kept.whom.adds(account),
                },
                cx,
            );
            view.read_days(cx);
            cx.notify();
        });
        let id = SharedString::from(format!("calendar-shows-{account}"));
        let name = view.named(account);
        let tick = design::checkbox(id, name, is_on, true, ladder, theme, turns);
        div()
            .flex()
            .items_center()
            .gap(space::SM)
            .child(block::face(view, account, look))
            .child(design::beside(div().child(tick)))
    });
    let people: Vec<_> = people.collect();
    let ready = match typed.is_blank() {
        true => view.everybody.is_known(),
        false => !view.people.is_loading(),
    };
    let nobody =
        (ready & people.is_empty()).then(|| design::quiet(say!(nobody_by_that_name), theme));
    let people = div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .children(people)
        .children(nobody);
    body.push(people.into_any_element());
    if typed.is_blank() {
        let lists = view.lists().iter().filter(|list| !list.is_somebodys);
        let lists: Vec<AnyElement> = lists.map(|one| list(view, one, look, cx)).collect();
        if !lists.is_empty() {
            body.push(head(say!(from_other_apps), look));
            body.extend(lists);
        }
        let asks = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| {
            view.asks_for_an_address(cx);
        });
        let words = say!(add_by_its_address);
        let adds = design::button("calendar-by-address", words, ladder, theme, asks);
        let adds = view.may_write().then(|| div().flex().child(adds));
        body.extend(adds.map(IntoElement::into_any_element));
    }
    let asks = Asks {
        id: "calendar-whose-sheet",
        title: say!(what_stands_here).to_owned(),
        stays: Some(stays.into_any_element()),
        body,
        foot: None,
    };
    asks.drawn(look, cx)
}

/// A table's dates or a public calendar: whether it stands on everybody's calendar, and on the
/// reader's.
fn list(view: &Calendar, list: &List, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let whom = view
        .kept
        .as_ref()
        .map(|kept| kept.whom.clone())
        .unwrap_or_default();
    let is_shown = list.shown.is_some();
    let icon = design::icon(&view.icon_of(&list.address), ladder.icon).text_color(theme.muted);
    let name = match is_shown {
        true => {
            let address = list.address.clone();
            let turns = cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| {
                view.keeps(|kept| kept.whom.turns_list(&address), cx);
                view.read_days(cx);
                cx.notify();
            });
            let id = SharedString::from(format!("calendar-shows-{}", list.address));
            let is_on = whom.is_list_on(list);
            design::checkbox(id, list.name.clone(), is_on, true, ladder, theme, turns)
                .into_any_element()
        }
        false => div()
            .min_w_0()
            .whitespace_normal()
            .child(list.name.clone())
            .into_any_element(),
    };
    let shown = list.shown.as_ref();
    let who = shown.map(|shown| say!(who_put_it_here, who = view.named(shown.by)));
    let told = list.silent.0.clone().or(who).map(|told| {
        div()
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(told)
    });
    let does = view.may_write().then(|| {
        let address = list.address.clone();
        let words = if is_shown {
            say!(take_it_off)
        } else {
            say!(show_it_to_all)
        };
        let shows = cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| {
            view.shows_a_list(address.clone(), !is_shown, cx);
        });
        let id = SharedString::from(format!("calendar-puts-{}", list.address));
        design::button(id, words, ladder, theme, shows)
            .small()
            .enabled(!view.sends.is_out())
    });
    div()
        .flex()
        .items_center()
        .gap(space::SM)
        .child(div().flex_none().child(icon))
        .child(
            design::beside(div())
                .flex()
                .flex_col()
                .child(name)
                .children(told),
        )
        .children(does)
        .into_any_element()
}
