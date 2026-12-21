//! How Apps reads on screen: on a desktop the shelf (update all, search, filter, the apps grouped)
//! beside the picked app; on a phone the shelf on its page and each app on one of its own.
use view::design::{Kind, Ladder, Nav, Tone};
use view::methods::catalog::Offered;
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::{Adds, Apps, Filter, Plan, Shelf, Stands, Update, Way};

const AT_FOUNDING: &str = "A new name without a namespace has to name its owner, so it is added when a network is founded.";
const NOT_YOURS: &str = "Apps are added by whoever holds the network's names or a validator's vote. You hold neither here.";
const UPDATES_NOT_YOURS: &str = "Updates are applied by the account the release channel tells, or by whoever holds release's name.";

fn id(prefix: &str, app: &str) -> ElementId {
    ElementId::Name(format!("{prefix}-{app}").into())
}

fn running(shelf: &Shelf, app: &str) -> bool {
    shelf.running.iter().any(|name| name == app)
}

fn landing(shelf: &Shelf, app: &str) -> Option<u64> {
    shelf
        .landing
        .iter()
        .find(|(name, _)| name == app)
        .map(|(_, height)| *height)
}

fn update<'a>(shelf: &'a Shelf, app: &str) -> Option<&'a Update> {
    shelf.updates.iter().find(|update| update.app == app)
}

fn update_state(stands: &Stands) -> (&'static str, Tone) {
    match stands {
        Stands::Waits => ("Update", Tone::Warning),
        Stands::Failed(_) => ("Update failed", Tone::Danger),
        Stands::Fetching | Stands::Setting | Stands::Lands(_) => ("Updating", Tone::Warning),
        Stands::Refused(_) => ("Update refused", Tone::Danger),
        Stands::ReadyToSet => ("Update ready", Tone::Warning),
        Stands::Review(_) => ("In review", Tone::Warning),
    }
}

fn stands_words(stands: &Stands) -> String {
    match stands {
        Stands::Waits => "waits for a go".to_owned(),
        Stands::Failed(why) => format!("fetching it failed: {why}"),
        Stands::Fetching => "its code is being fetched".to_owned(),
        Stands::Setting => "its Set is being scheduled".to_owned(),
        Stands::Lands(at) => format!("lands at block {}", design::grouped(*at)),
        Stands::Refused(why) => format!("programs refused its Set: {why}"),
        Stands::ReadyToSet => "fetched; whoever holds its name sets it".to_owned(),
        Stands::Review(why) => format!("held for an agent's review, not applied: {why}"),
    }
}

fn state(shelf: &Shelf, app: &str) -> (&'static str, Tone) {
    if let Some(update) = update(shelf, app) {
        return update_state(&update.stands);
    }
    if running(shelf, app) {
        return ("Running", Tone::Good);
    }
    match landing(shelf, app) {
        Some(_) => ("Adding", Tone::Warning),
        None => ("Not added", Tone::Quiet),
    }
}

fn title<'a>(shelf: &'a Shelf, app: &'a str) -> &'a str {
    shelf
        .offered
        .iter()
        .find(|offered| offered.id == app)
        .map_or(app, |offered| offered.title.as_str())
}

fn joined(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn caption(shelf: &Shelf) -> String {
    let on = shelf
        .offered
        .iter()
        .filter(|app| running(shelf, &app.id))
        .count() as u64;
    let off = shelf.offered.len() as u64 - on;
    let state = format!(
        "{} running · {} to add",
        design::grouped(on),
        design::grouped(off)
    );
    let state = match shelf.updates.len() as u64 {
        0 => state,
        1 => format!("{state} · 1 update"),
        many => format!("{state} · {} updates", design::grouped(many)),
    };
    match shelf.voice {
        true => format!("{state} · you hold a validator vote"),
        false => state,
    }
}

fn updates_bar(
    view: &Apps,
    shelf: &Shelf,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Apps>,
) -> Option<Div> {
    if shelf.updates.is_empty() {
        return None;
    }
    let goes = shelf
        .updates
        .iter()
        .filter(|update| update.goes_by_update_all())
        .count() as u64;
    let waits_on_others = shelf
        .updates
        .iter()
        .any(|update| update.waits && !update.yours);
    let in_review = shelf
        .updates
        .iter()
        .filter(|update| matches!(update.stands, Stands::Review(_)))
        .count() as u64;
    let mut bar = div().flex().flex_col().gap(design::space::SM);
    if goes > 0 {
        let pressed = cx.listener(|view: &mut Apps, _: &ClickEvent, _, cx| view.update_all(cx));
        let verb = design::button(
            "apps-update-all",
            format!("Update all · {}", design::grouped(goes)),
            ladder,
            theme,
            pressed,
        )
        .kind(Kind::Primary)
        .enabled(!view.updating)
        .busy(view.updating);
        bar = bar.child(div().flex().child(verb));
    }
    if waits_on_others {
        bar = bar.child(design::quiet(UPDATES_NOT_YOURS, theme));
    }
    if in_review > 0 {
        let words = match in_review {
            1 => "1 update breaks what runs now, so an agent reviews it first.".to_owned(),
            many => format!(
                "{} updates break what runs now, so an agent reviews them first.",
                design::grouped(many)
            ),
        };
        bar = bar.child(design::quiet(words, theme));
    }
    let problem = view.update_problem.clone();
    Some(bar.children(problem.map(|problem| {
        div()
            .text_type(ladder.secondary)
            .text_color(theme.danger)
            .child(problem)
    })))
}

fn update_section(shelf: &Shelf, app: &Offered, ladder: &Ladder, theme: &Theme) -> Option<Div> {
    let update = update(shelf, &app.id)?;
    let head = design::section_bar(
        div()
            .text_type(ladder.body)
            .font_weight(FontWeight::MEDIUM)
            .child(format!("Updating {}", app.title)),
        div(),
    );
    let from = format!(
        "{} · release {}",
        update.channel,
        design::grouped(update.release)
    );
    Some(
        design::section(theme)
            .child(head)
            .child(design::fact(
                "Release".to_owned(),
                update.note.clone(),
                ladder,
                theme,
            ))
            .child(design::fact("From".to_owned(), from, ladder, theme))
            .child(design::fact(
                "Stands".to_owned(),
                stands_words(&update.stands),
                ladder,
                theme,
            )),
    )
}

fn picked<'a>(view: &Apps, shelf: &'a Shelf) -> Option<&'a Offered> {
    let id = view
        .selected
        .as_deref()
        .or(shelf.plan.as_ref().map(|plan| plan.id.as_str()))?;
    shelf.offered.iter().find(|app| app.id == id)
}

fn group(shelf: &Shelf, app: &Offered) -> &'static str {
    match (running(shelf, &app.id), app.view) {
        (true, _) => "Running",
        (false, false) => "To add",
        (false, true) => "Views",
    }
}

fn app_row(
    app: &Offered,
    shelf: &Shelf,
    is_picked: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Apps>,
) -> Stateful<Div> {
    let (word, tone) = state(shelf, &app.id);
    let words = design::row_words(design::row_title(app.title.clone(), ladder, theme))
        .child(design::row_caption(app.summary.clone(), ladder, theme));
    let row = design::row(id("app", &app.id), ladder, theme)
        .min_h(ladder.row_tall)
        .flex_shrink_0()
        .child(words)
        .child(design::status(id("app-state", &app.id), word, tone, theme));
    let row = match is_picked {
        true => row.bg(theme.accent_soft),
        false => row,
    };
    let chosen = app.id.clone();
    let pressed =
        cx.listener(move |view: &mut Apps, _: &ClickEvent, _, cx| view.select(chosen.clone(), cx));
    design::pressed(row, ladder)
        .role(Role::Button)
        .aria_label(format!("Show {}", app.title))
        .aria_toggled(if is_picked {
            view::Toggled::True
        } else {
            view::Toggled::False
        })
        .focusable()
        .on_click(pressed)
}

fn filters(
    view: &Apps,
    shelf: &Shelf,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Apps>,
) -> Stateful<Div> {
    let on = shelf
        .offered
        .iter()
        .filter(|app| running(shelf, &app.id))
        .count() as u64;
    let all = shelf.offered.len() as u64;
    let choices = [
        ("apps-all", format!("All {}", design::grouped(all))),
        ("apps-running", format!("Running {}", design::grouped(on))),
        (
            "apps-to-add",
            format!("To add {}", design::grouped(all - on)),
        ),
    ]
    .map(|(id, label)| (ElementId::Name(id.into()), SharedString::from(label)));
    let picked = match view.filter {
        Filter::All => 0,
        Filter::Running => 1,
        Filter::ToAdd => 2,
    };
    let pick = cx.processor(|view: &mut Apps, index: usize, _, cx| {
        let filter = match index {
            1 => Filter::Running,
            2 => Filter::ToAdd,
            _ => Filter::All,
        };
        view.set_filter(filter, cx)
    });
    design::segmented(
        "apps-filter",
        "Show",
        ladder,
        theme,
        Some(picked),
        choices,
        pick,
    )
}

fn shelf_side(
    view: &Apps,
    shelf: &Shelf,
    chosen: Option<&str>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Apps>,
) -> Stateful<Div> {
    let query = view.search.text().trim().to_lowercase();
    let changed = cx.listener(|_: &mut Apps, _: &view::wire::TextChange, _, cx| cx.notify());
    let input = Input::new("apps-search", &view.search, "Search apps").on_change(changed);
    let mut find = div()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .child(
            design::field(input, ladder, theme)
                .lead("search")
                .into_element(),
        );
    if query.is_empty() {
        find = find.children(updates_bar(view, shelf, ladder, theme, cx));
        find = find.child(filters(view, shelf, ladder, theme, cx));
    }
    let mut side = div()
        .id("apps-shelf")
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .child(find);
    let hit = |app: &&Offered| {
        query.is_empty()
            || format!("{} {}", app.title, app.summary)
                .to_lowercase()
                .contains(&query)
    };
    let shown = |app: &&Offered| {
        !query.is_empty()
            || match view.filter {
                Filter::All => true,
                Filter::Running => running(shelf, &app.id),
                Filter::ToAdd => !running(shelf, &app.id),
            }
    };
    for name in ["Running", "To add", "Views"] {
        let listed: Vec<&Offered> = shelf
            .offered
            .iter()
            .filter(|app| group(shelf, app) == name)
            .filter(hit)
            .filter(shown)
            .collect();
        if listed.is_empty() {
            continue;
        }
        side = side.child(
            div()
                .flex_shrink_0()
                .flex()
                .justify_between()
                .px(design::space::BLOCK)
                .py(design::space::SM)
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(name)
                .child(design::grouped(listed.len() as u64)),
        );
        for app in listed {
            let is_picked = chosen == Some(app.id.as_str());
            side = side.child(app_row(app, shelf, is_picked, ladder, theme, cx));
        }
    }
    side
}

fn who(plan: &Plan) -> (&'static str, &'static str) {
    let adds: Vec<Adds> = plan.adds.iter().map(|(_, adds)| *adds).collect();
    if adds.contains(&Adds::AtFounding) {
        return ("Nobody now", "a new name comes only at founding");
    }
    if adds.contains(&Adds::NotYours) {
        return ("Not you", "its holder, or the validators' vote");
    }
    match adds.iter().all(|adds| *adds == Adds::By(Way::Held)) {
        true => ("You", "you hold its name"),
        false => ("You", "by your validator vote"),
    }
}

fn way_words(shelf: &Shelf, app: &str, way: Adds) -> String {
    let roles = shelf
        .offered
        .iter()
        .find(|offered| offered.id == app)
        .is_some_and(|offered| !offered.roles.is_empty());
    match (way, roles) {
        (Adds::By(Way::Held), _) => "set by you, as you hold its name".to_owned(),
        (Adds::By(Way::Vote), true) => {
            "published by your validator vote, since it fills a role".to_owned()
        }
        (Adds::By(Way::Vote), false) => "set by your validator vote".to_owned(),
        (Adds::NotYours, _) => {
            "not yours to add: its holder or the validators' vote adds it".to_owned()
        }
        (Adds::AtFounding, _) => {
            "added only when a network is founded: a new name has to name its owner".to_owned()
        }
    }
}

fn adding_section(
    view: &Apps,
    shelf: &Shelf,
    app: &Offered,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Apps>,
) -> Div {
    let head = design::section_bar(
        div()
            .text_type(ladder.body)
            .font_weight(FontWeight::MEDIUM)
            .child(format!("Adding {}", app.title)),
        div(),
    );
    let section = design::section(theme).child(head);
    if running(shelf, &app.id) {
        return section.child(design::quiet("Running on this network.", theme));
    }
    let plan = shelf.plan.as_ref().filter(|plan| plan.id == app.id);
    let Some(plan) = plan else {
        return section.child(design::waiting("apps-reading", "Reading", theme));
    };
    if let Some(refused) = &plan.refused {
        return section.child(
            div()
                .text_type(ladder.secondary)
                .text_color(theme.danger)
                .child(refused.clone()),
        );
    }
    let waiting: Vec<(&str, u64)> = plan
        .adds
        .iter()
        .filter_map(|(id, _)| landing(shelf, id).map(|height| (title(shelf, id), height)))
        .collect();
    if !waiting.is_empty() {
        let mut list = section;
        for (name, height) in waiting {
            let to_go = height.saturating_sub(shelf.height);
            let words = format!(
                "lands at block {} · {} blocks to go",
                design::grouped(height),
                design::grouped(to_go)
            );
            list = list.child(design::fact(name.to_owned(), words, ladder, theme));
        }
        return list;
    }
    let mut section = section;
    for (id, way) in &plan.adds {
        let words = way_words(shelf, id, *way);
        section = section.child(design::fact(
            title(shelf, id).to_owned(),
            words,
            ladder,
            theme,
        ));
    }
    if plan.adds.iter().any(|(_, way)| *way == Adds::AtFounding) {
        return section.child(design::quiet(AT_FOUNDING, theme));
    }
    let mine = plan.adds.iter().all(|(_, way)| matches!(way, Adds::By(_)));
    if !mine {
        return section.child(design::quiet(NOT_YOURS, theme));
    }
    let names: Vec<&str> = plan.adds.iter().map(|(id, _)| title(shelf, id)).collect();
    let add = cx.listener(|view: &mut Apps, _: &ClickEvent, _, cx| view.add(cx));
    let busy = view.adding.as_deref() == Some(app.id.as_str());
    let verb = design::button(
        "apps-add",
        format!("Add {}", joined(&names)),
        ladder,
        theme,
        add,
    )
    .kind(Kind::Primary)
    .enabled(view.adding.is_none())
    .busy(busy);
    section
        .children(view.problem.clone().map(|problem| {
            div()
                .text_type(ladder.secondary)
                .text_color(theme.danger)
                .child(problem)
        }))
        .child(div().flex().child(verb))
}

fn detail(
    view: &Apps,
    shelf: &Shelf,
    app: &Offered,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Apps>,
) -> Stateful<Div> {
    let (word, tone) = state(shelf, &app.id);
    let line = design::status_line(
        design::row_title(app.title.clone(), ladder, theme).font_weight(FontWeight::MEDIUM),
        Some(design::status("app-detail-state", word, tone, theme).into_any_element()),
        None,
        Some(app.id.clone().into()),
        ladder,
        theme,
    );
    let missing: Vec<&str> = app
        .needs
        .iter()
        .filter(|need| !running(shelf, need))
        .map(|need| title(shelf, need))
        .collect();
    let needs = match missing.is_empty() {
        true => design::figure("app-needs", "Needs", "Nothing more", ladder, theme),
        false => design::figure("app-needs", "Needs", joined(&missing), ladder, theme)
            .note("not running yet"),
    };
    let mut cells = vec![needs.into_any_element()];
    if let Some(plan) = shelf
        .plan
        .as_ref()
        .filter(|plan| plan.id == app.id && plan.refused.is_none())
    {
        let names: Vec<&str> = plan.adds.iter().map(|(id, _)| title(shelf, id)).collect();
        let count = match names.len() {
            1 => "1 app".to_owned(),
            many => format!("{} apps", design::grouped(many as u64)),
        };
        cells.push(
            design::figure("app-adds", "Adds", count, ladder, theme)
                .note(joined(&names))
                .into_any_element(),
        );
        let (whom, why) = who(plan);
        cells.push(
            design::figure("app-who", "Who adds it", whom, ladder, theme)
                .note(why)
                .into_any_element(),
        );
        let runs = match plan.adds.iter().all(|(_, way)| *way == Adds::By(Way::Held)) {
            true => format!("{} blocks", programs::NOTICE),
            false => "Next block".to_owned(),
        };
        cells.push(
            design::figure("app-runs", "Runs", runs, ladder, theme)
                .note("after the change that adds it")
                .into_any_element(),
        );
    }
    let top = design::section(theme)
        .child(line)
        .child(design::figures(cells, ladder));
    let about = design::section(theme)
        .child(
            div()
                .text_type(ladder.body)
                .font_weight(FontWeight::MEDIUM)
                .child("About"),
        )
        .child(div().text_type(ladder.secondary).child(app.summary.clone()));
    div()
        .id("apps-detail")
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .overflow_y_scroll()
        .child(top)
        .child(about)
        .children(update_section(shelf, app, ladder, theme))
        .child(adding_section(view, shelf, app, ladder, theme, cx))
}

fn back(cx: &mut Context<Apps>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let entity = cx.entity().downgrade();
    move |_, _, cx| {
        let _ = entity.update(cx, Apps::back);
    }
}

impl Render for Apps {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let touch = window.touch();
        let ladder = &design::ladder(touch);
        let shelf = self.shelf.ready().cloned();
        let page = match &shelf {
            Some(shelf) if shelf.offered.is_empty() => {
                design::page("apps-page", "Apps", Nav::Child, ladder, &theme).child(
                    design::empty_state(
                        "apps-empty",
                        "package",
                        "No catalog here",
                        "The node this app is connected to offers no apps to add.",
                        ladder,
                        &theme,
                    ),
                )
            }
            Some(shelf) => {
                let app = picked(self, shelf).cloned();
                match (touch, app) {
                    (true, Some(app)) if self.opened => design::page(
                        "apps-app-page",
                        app.title.clone(),
                        Nav::back(1, back(cx)),
                        ladder,
                        &theme,
                    )
                    .caption(app.id.clone())
                    .child(detail(self, shelf, &app, ladder, &theme, cx)),
                    (true, _) => design::page("apps-page", "Apps", Nav::Child, ladder, &theme)
                        .caption(caption(shelf))
                        .child(shelf_side(self, shelf, None, ladder, &theme, cx).flex_1()),
                    (false, app) => {
                        let chosen = app.as_ref().map(|app| app.id.as_str());
                        let side = shelf_side(self, shelf, chosen, ladder, &theme, cx)
                            .w(design::widths::SIDE)
                            .flex_none()
                            .border_r_1()
                            .border_color(theme.border);
                        let mut body = div().flex().flex_1().min_h(px(0.)).child(side);
                        if let Some(app) = &app {
                            body = body.child(detail(self, shelf, app, ladder, &theme, cx));
                        }
                        design::page("apps-page", "Apps", Nav::Child, ladder, &theme)
                            .caption(caption(shelf))
                            .child(body)
                    }
                }
            }
            None => {
                let page = design::page("apps-page", "Apps", Nav::Child, ladder, &theme);
                match &*self.shelf {
                    Loadable::Failed(refusal) => {
                        let retry =
                            cx.listener(|view: &mut Apps, _: &ClickEvent, _, cx| view.reread(cx));
                        page.child(design::refused(
                            "apps",
                            design::sentence(refusal),
                            ladder,
                            &theme,
                            retry,
                        ))
                    }
                    _ => page.child(div().p(design::space::BLOCK).child(design::waiting(
                        "apps-detail-reading",
                        "Reading",
                        &theme,
                    ))),
                }
            }
        };
        let deeper = touch && shelf.is_some() && self.opened;
        div()
            .id("apps")
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .when(deeper, |root| {
                root.on_back(cx.listener(|view: &mut Apps, _: &BackEvent, _, cx| view.back(cx)))
            })
            .child(page)
    }
}
