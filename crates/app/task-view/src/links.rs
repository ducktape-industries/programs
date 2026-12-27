//! What the opened task links: its pages and files a card each, read in place, its code changes in one
//! line that says how many are merged, and everything else in another, each opening onto its cards.
use store::standings::Stage;
use view::design::{LinkCard, LinkShows, space};
use view::prelude::*;
use view::{Div, Stateful};

use crate::Tasks;
use crate::facts::{self, heading};
use crate::measures::OpenedLook;
use crate::ui::count;

const CHANGES: &str = "changes";
const OTHERS: &str = "others";
const MERGED: &str = "merged";

type Linked = (usize, String, Option<String>);

#[derive(Default)]
struct Sorted {
    seen: Vec<Linked>,
    changes: Vec<Linked>,
    others: Vec<Linked>,
}

fn sorted(links: &[(String, Option<String>)]) -> Sorted {
    let mut sorted = Sorted::default();
    for (index, (link, kind)) in links.iter().enumerate() {
        let linked = (index, link.clone(), kind.clone());
        let named = ducklink::Link::parse(link).ok();
        let program = named.as_ref().map(program);
        let is_a_change =
            (named.as_ref()).is_some_and(|link| forge_contract::change_link(&link.tail).is_some());
        match program {
            Some("pages" | "files") => sorted.seen.push(linked),
            Some("forge") if is_a_change => sorted.changes.push(linked),
            _ => sorted.others.push(linked),
        }
    }
    sorted
}

/// A program by the last part of its name, which a link kept from before it had a namespace says alone.
fn program(link: &ducklink::Link) -> &str {
    let last = link.program.rsplit('/').next();
    last.unwrap_or(&link.program)
}

fn merged(view: &Tasks, changes: &[Linked]) -> usize {
    let is_merged = |link: &str| {
        let standing = view.open.standings.answer(link);
        let stage = standing.map(|standing| &standing.stage);
        matches!(stage, Some(Stage::Over { word, .. }) if word.eq_ignore_ascii_case(MERGED))
    };
    changes
        .iter()
        .filter(|(_, link, _)| is_merged(link))
        .count()
}

fn changes_said(count: usize, merged: usize) -> String {
    let changes = says!(
        design::plural(count as u64, "code change", "code changes"),
        format!("코드 변경안 {count}개")
    );
    match merged {
        0 => says!(
            format!("{changes}, none merged yet"),
            format!("{changes}, 아직 병합된 항목 없음")
        ),
        1 if count == 1 => says!(format!("{changes}, merged"), format!("{changes}, 병합됨")),
        all if all == count => says!(
            format!("{changes}, all merged"),
            format!("{changes}, 모두 병합됨")
        ),
        some => says!(
            format!("{changes}, {some} merged"),
            format!("{changes}, {some}개 병합됨")
        ),
    }
}

pub(crate) fn section(view: &Tasks, look: &OpenedLook, cx: &mut Context<Tasks>) -> Option<Div> {
    let OpenedLook { ladder, theme, .. } = look;
    let links = view.open.links.as_ref()?;
    let read_on = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.more_links(cx));
    if let Some(refusal) = links.failed() {
        let said = design::sentence(refusal);
        let refused = design::refused("task-links", said, ladder, theme, read_on);
        let heading = heading("task-links", says!("Links", "링크"), look);
        return Some(div().flex().flex_col().child(heading).child(refused));
    }
    let Sorted {
        seen,
        changes,
        others,
    } = sorted(links.rows());
    let has_none = seen.is_empty() && changes.is_empty() && others.is_empty();
    if has_none {
        return None;
    }
    let heading = heading("task-links", says!("Links", "링크"), look);
    let seen: Vec<_> = seen.iter().map(|one| card(view, one, look, cx)).collect();
    let said = changes_said(changes.len(), merged(view, &changes));
    let changes = held(
        view,
        (CHANGES, "git-pull-request", said),
        &changes,
        look,
        cx,
    );
    let more = count(others.len(), links.goes_on());
    let said = match seen.is_empty() && changes.is_none() {
        true => says!(format!("{more} linked"), format!("링크 {more}개")),
        false => says!(format!("{more} more"), format!("{more}개 더")),
    };
    let others = held(view, (OTHERS, "link", said), &others, look, cx);
    let more = facts::more(
        links.further(),
        ("more-links", says!("links", "링크")),
        look,
        read_on,
    );
    Some(
        div()
            .flex()
            .flex_col()
            .gap(space::SM)
            .child(heading)
            .children(seen)
            .children(changes)
            .children(others)
            .children(more),
    )
}

fn held(
    view: &Tasks,
    (id, icon, said): (&'static str, &'static str, String),
    links: &[Linked],
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> Option<Div> {
    if links.is_empty() {
        return None;
    }
    let is_open = view.open.unfolded.contains(id);
    let line = line((id, icon, said), is_open, look, cx);
    let cards = is_open.then(|| {
        let cards: Vec<_> = links.iter().map(|one| card(view, one, look, cx)).collect();
        div()
            .flex()
            .flex_col()
            .gap(space::SM)
            .pt(space::SM)
            .children(cards)
    });
    let held = design::unfolded(format!("task-links-{id}-held"), cards);
    Some(div().flex().flex_col().child(line).child(held))
}

fn line(
    (id, icon, said): (&'static str, &'static str, String),
    is_open: bool,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let OpenedLook {
        sizes,
        ladder,
        theme,
    } = look;
    let toggle = cx.listener(move |view: &mut Tasks, _: &ClickEvent, _, cx| {
        view.toggle_card(id, cx);
    });
    let line = div()
        .id(format!("task-links-{id}"))
        .min_h(sizes.row)
        .flex()
        .items_center()
        .gap(space::SM)
        .px(space::MD)
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border)
        .text_type(sizes.said)
        .child(design::icon(icon, ladder.icon_row).text_color(theme.muted))
        .child(div().flex_1().min_w_0().truncate().child(said.clone()))
        .child(design::fold_mark(is_open, ladder.icon_row));
    design::pressed_row(line, ladder)
        .role(Role::Button)
        .aria_label(said)
        .aria_expanded(is_open)
        .focusable()
        .on_click(toggle)
}

fn card(
    view: &Tasks,
    (index, link, kind): &Linked,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> AnyElement {
    let toggled = link.clone();
    let toggle =
        cx.listener(move |view: &mut Tasks, _: &ClickEvent, _, cx| view.toggle_card(&toggled, cx));
    let paned = link.clone();
    let open =
        cx.listener(move |_: &mut Tasks, _: &ClickEvent, _, cx| cx.host().open_link_beside(&paned));
    let place = view.open.labels.place(link);
    let title = view.open.labels.title(link);
    let card = LinkCard {
        link,
        label: title.as_deref(),
        caption: Some(kind.as_deref().unwrap_or(&place)),
        standing: None,
        unfolded: view.open.unfolded.contains(link),
        shows: shows(link),
        arriving: false,
        slim: false,
    };
    let id = format!("link-{index}");
    design::link_card(&id, card, &look.ladder, &look.theme, toggle, open).into_any_element()
}

fn shows(link: &str) -> LinkShows {
    let named = ducklink::Link::parse(link);
    match named.is_ok_and(|link| program(&link) == "task") {
        true => LinkShows::Drawn(None),
        false => LinkShows::Framed(frame_h),
    }
}

fn frame_h(size: Size<Pixels>) -> Pixels {
    size.height / 3.
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_stands_alone_and_changes_and_the_rest_stand_together() {
        let at = "duck://duckpond-725bcad1/@ducktape-industries";
        let links = [
            "pages/1",
            "forge/app/change/7",
            "forge/app",
            "chat/qa/9",
            "task/4",
        ];
        let links = links.map(|tail| (format!("{at}/{tail}"), None));
        let sorted = sorted(&links);
        let of = |linked: &[Linked]| linked.iter().map(|(at, ..)| *at).collect::<Vec<_>>();
        assert_eq!(of(&sorted.seen), [0]);
        assert_eq!(of(&sorted.changes), [1]);
        assert_eq!(of(&sorted.others), [2, 3, 4]);
    }

    #[test]
    fn changes_say_how_many_of_them_are_merged() {
        assert_eq!(changes_said(1, 1), "1 code change, merged");
        assert_eq!(changes_said(10, 10), "10 code changes, all merged");
        assert_eq!(changes_said(3, 1), "3 code changes, 1 merged");
        assert_eq!(changes_said(2, 0), "2 code changes, none merged yet");
    }
}
