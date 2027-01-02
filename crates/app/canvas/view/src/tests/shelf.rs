//! The shelf over a test host: canvases that files lists two a page and says the time of, and the first
//! screens that Canvas's program has of them.
use view::methods::{ChainHeads, Head, HostReturn};

use super::*;
use crate::shelf::{GALLERY, LIST};

const NOON: u64 = 1_700_000_000_000;

const HOUR: u64 = 3_600_000;

const PLAN: &str = "/shared/grida/plan.grida";
const TILL: &str = "/shared/design/till.grida";
const LUNCH: &str = "/shared/design/menu/lunch.grida";
const DINNER: &str = "/shared/design/menu/dinner.grida";
const NORTH: &str = "/home/river/north.grida";

const DESIGN: &str = "/shared/design/";
const MENU: &str = "/shared/design/menu/";

#[derive(Clone)]
struct Held {
    path: String,
    file: BlobId,
    changed: Option<u64>,
}

#[derive(Clone, Default)]
struct Files(Rc<RefCell<Vec<Held>>>);

impl Files {
    fn some() -> Files {
        let files = Files::default();
        for (place, path) in [NORTH, DINNER, LUNCH, TILL, PLAN].into_iter().enumerate() {
            files.has(path, 1, Some(NOON + place as u64 * HOUR));
        }
        files
    }

    fn has(&self, path: &str, file: u8, changed: Option<u64>) {
        self.lacks(path);
        self.0.borrow_mut().push(Held {
            path: path.to_owned(),
            file: BlobId::Sha256([file; 32]),
            changed,
        });
    }

    fn lacks(&self, path: &str) {
        self.0.borrow_mut().retain(|held| held.path != path);
    }

    fn answers(&self, query: files_trait::Query) -> Reply {
        let held = self.0.borrow();
        match query {
            files_trait::Query::List { which, page, .. } => {
                assert_eq!(which, Which::WithExtension(EXTENSION.to_owned()));
                let from = page.after.map_or(0, |after| usize::from(after[0]));
                let items = held.iter().skip(from).take(2).map(|held| EntryInfo {
                    path: held.path.clone(),
                    node: Node::File {
                        file: held.file,
                        size: 2,
                        exec: false,
                    },
                    meta: Default::default(),
                });
                Reply::Listed(PageResponse {
                    height: 1,
                    items: items.collect(),
                    next: (from + 2 < held.len()).then(|| vec![from as u8 + 2]),
                })
            }
            files_trait::Query::Records { paths } => {
                let of = |path: &String| held.iter().find(|held| held.path == *path);
                let records = paths.iter().map(|path| {
                    Open::of(&files_trait::Record {
                        maker: None,
                        changed_at: of(path).and_then(|held| held.changed),
                    })
                });
                Reply::Records(records.collect())
            }
            other => answered(other, "", None),
        }
    }
}

struct Shelved {
    cx: TestAppContext,
    files: Files,
    routes: StreamSender<HostRoute>,
}

fn shelved(files: &Files, wide: Option<f32>) -> Shelved {
    let mut cx = TestAppContext::new();
    shows_covers(&cx);
    let held = files.clone();
    cx.host()
        .handle::<Query<files_trait::Asked>>(move |query| Ok(held.answers(query)));
    let heads = cx.host().stream::<ChainHeads>();
    let routes = cx.host().stream::<HostRoute>();
    cx.simulate_touch(wide.is_none());
    cx.simulate_resize(wide.unwrap_or(390.), 844.);
    cx.open::<Canvas>();
    cx.run_until_parked();
    heads.send(Head {
        time: NOON + 5 * HOUR,
        ..Head::default()
    });
    cx.run_until_parked();
    let files = files.clone();
    Shelved { cx, files, routes }
}

fn shows_covers(cx: &TestAppContext) {
    cx.host()
        .handle::<Query<canvas_contract::Contract>>(|query| match query {
            canvas_contract::Query::Cover { .. } => {
                Ok(canvas_contract::Reply::Cover(Some(framed().to_vec())))
            }
            _ => Ok(no_edits()),
        });
}

fn on_a_desk() -> Shelved {
    shelved(&Files::some(), Some(1120.))
}

fn on_a_phone() -> Shelved {
    shelved(&Files::some(), None)
}

fn at(path: &str) -> String {
    format!("canvas/at:{path}")
}

fn card(path: &str) -> String {
    format!("canvas/card:{path}")
}

fn within(folder: &str) -> String {
    format!("canvas/in:{folder}")
}

impl Shelved {
    fn presses(&mut self, key: &str) {
        self.cx.simulate_click(key);
        self.cx.run_until_parked();
    }

    fn types(&mut self, text: &str) {
        self.cx.simulate_input("canvas/find", text);
        self.cx.run_until_parked();
    }

    fn keys(&mut self, at: &str, keys: &[&str]) {
        for key in keys {
            self.cx.simulate_key_down(at, key);
            self.cx.run_until_parked();
        }
    }

    fn files_moved(&mut self) {
        self.cx.host().stand::<files_trait::Asked>().moved();
        self.cx.run_until_parked();
    }

    fn reconnects(&mut self) {
        self.cx.host().stream::<HostSession>().send(Session {
            connected: true,
            ..Session::default()
        });
        self.cx.run_until_parked();
    }

    fn lines(&self, id: &str) -> Vec<String> {
        let Some(node) = self.cx.find(id) else {
            return Vec::new();
        };
        let tree = format!("{node:?}");
        let mut lines: Vec<String> = Vec::new();
        for part in tree.split("\"canvas/").skip(1) {
            let id = part.split('"').next().unwrap();
            let kinds = ["at:", "in:", "card:"];
            let Some(path) = kinds.iter().find_map(|kind| id.strip_prefix(kind)) else {
                continue;
            };
            let path = path.to_owned();
            if lines.last() != Some(&path) {
                lines.push(path);
            }
        }
        lines
    }

    fn covers_asked(&self) -> Vec<String> {
        let asked = self
            .cx
            .host()
            .requests::<Query<canvas_contract::Contract>>();
        let covers = asked.into_iter().filter_map(|query| match query {
            canvas_contract::Query::Cover {
                canvas,
                on: Some(_),
            } => Some(canvas),
            _ => None,
        });
        covers.collect()
    }

    fn sees(&mut self, lanes: std::ops::Range<usize>) {
        self.cx.simulate_range("canvas/lanes", lanes);
        self.cx.run_until_parked();
    }

    fn last_step(&self) -> Navigation {
        self.cx.host().requests::<HostNavigate>().pop().unwrap()
    }
}

#[test]
fn a_desk_has_the_canvases_that_changed_last_and_the_folders_beside_the_gallery_of_them_all() {
    let shelf = on_a_desk();
    let newest_first = [PLAN, TILL, LUNCH, DINNER, NORTH];
    assert_eq!(shelf.lines(GALLERY), newest_first);
    let folders = [DESIGN, "/shared/grida/", "/home/river/"];
    let beside: Vec<&str> = [""]
        .into_iter()
        .chain(newest_first)
        .chain(folders)
        .collect();
    assert_eq!(shelf.lines(LIST), beside);
    assert_eq!(heard(&shelf.cx, &within("")), "All canvases. 5 canvases");
    assert_eq!(heard(&shelf.cx, &within(DESIGN)), "design. 3 canvases");
    assert_eq!(heard(&shelf.cx, &card(PLAN)), "plan. grida. 1 hour ago");
}

#[test]
fn a_folder_pressed_beside_the_gallery_shows_all_in_it_and_opens_the_folders_in_it() {
    let mut shelf = on_a_desk();
    shelf.presses(&within(DESIGN));
    assert_eq!(shelf.lines(GALLERY), [TILL, LUNCH, DINNER]);
    assert!(shelf.lines(LIST).contains(&MENU.to_owned()));
    let visited = Navigation::Visit(b"folder/shared/design".to_vec());
    assert_eq!(shelf.last_step(), visited);
    shelf.presses(&within(MENU));
    assert_eq!(shelf.lines(GALLERY), [LUNCH, DINNER]);
    let chosen = |shelf: &Shelved, folder: &str| {
        let row = shelf.cx.interactivity(&within(folder));
        row.aria.selected
    };
    assert_eq!(chosen(&shelf, MENU), Some(true));
    assert_eq!(chosen(&shelf, DESIGN), Some(false));
    shelf.presses(&within(""));
    assert_eq!(shelf.lines(GALLERY).len(), 5);
    assert!(!shelf.lines(LIST).contains(&MENU.to_owned()));
}

#[test]
fn a_card_opens_its_canvas_and_the_way_back_leads_to_the_folder_it_was_in() {
    let mut shelf = on_a_desk();
    shelf.presses(&within(DESIGN));
    shelf.presses(&card(DINNER));
    assert_eq!(shelf.last_step(), Navigation::Visit(DINNER.into()));
    assert!(shelf.cx.find("canvas/viewer").is_some());
    assert!(shelf.cx.find(GALLERY).is_none());
    shelf.presses("canvas/list");
    assert!(shelf.cx.find("canvas/viewer").is_none());
    assert_eq!(shelf.lines(GALLERY), [TILL, LUNCH, DINNER]);
}

#[test]
fn a_canvas_drawn_on_again_goes_to_the_top_and_one_removed_is_gone() {
    let mut shelf = on_a_desk();
    shelf.files.has(NORTH, 2, Some(NOON + 9 * HOUR));
    shelf.files.lacks(TILL);
    shelf.files_moved();
    assert_eq!(shelf.lines(GALLERY), [NORTH, PLAN, LUNCH, DINNER]);
    assert!(!shelf.lines(LIST).contains(&TILL.to_owned()));
}

#[test]
fn files_that_does_not_say_when_a_canvas_changed_lists_them_as_they_were_made() {
    let files = Files::some();
    let held = files.clone();
    let mut shelf = shelved(&files, Some(1120.));
    shelf
        .cx
        .host()
        .handle::<Query<files_trait::Asked>>(move |query| match query {
            files_trait::Query::Records { .. } => {
                let refused = "unknown variant".to_owned();
                Err(Error::new("invalid_input", refused))
            }
            query => Ok(held.answers(query)),
        });
    shelf.files_moved();
    assert_eq!(shelf.lines(GALLERY), [NORTH, DINNER, LUNCH, TILL, PLAN]);
    assert_eq!(heard(&shelf.cx, &card(PLAN)), "plan. grida");
}

#[test]
fn typing_the_first_letter_and_clearing_keep_the_search_box_in_place() {
    for (mut shelf, width) in [(on_a_phone(), 390.), (on_a_desk(), 1120.)] {
        let drawn = |cx: &TestAppContext| {
            view::testing::laid::laid_within(cx.root(), cx.styles(), (width, 844.))
        };
        let field = "canvas/find";
        let clear = "canvas/find-clear";
        shelf.cx.simulate_focus(field);
        let before = drawn(&shelf.cx).place(field).unwrap();
        assert!(shelf.cx.find(clear).is_none());
        for text in ["주", "주문"] {
            shelf.types(text);
            let laid = drawn(&shelf.cx);
            assert_eq!(laid.place(field), Some(before));
            assert_eq!(laid.place(clear).unwrap().right, before.right);
            assert_eq!(focused(&shelf.cx), Some(field));
            assert_eq!(heard(&shelf.cx, clear), "Clear the search");
            assert!(shelf.cx.interactivity(clear).occlude);
        }
        shelf.presses(clear);
        assert!(shelf.cx.find(clear).is_none());
        assert_eq!(drawn(&shelf.cx).place(field), Some(before));
    }
}

#[test]
fn a_search_finds_canvases_in_every_folder_and_clearing_it_shows_the_chosen_one() {
    let mut shelf = on_a_desk();
    shelf.presses(&within(DESIGN));
    shelf.types("PLAN");
    assert_eq!(shelf.lines(GALLERY), [PLAN]);
    shelf.types("menu");
    assert_eq!(shelf.lines(GALLERY), [LUNCH, DINNER], "by their folder");
    shelf.types("nothing like it");
    assert!(shelf.cx.has_text("No results for “nothing like it”"));
    shelf.presses("canvas/find-clear");
    assert_eq!(shelf.lines(GALLERY), [TILL, LUNCH, DINNER]);
    assert_eq!(focused(&shelf.cx), Some("canvas/find"));
}

#[test]
fn what_was_typed_is_there_still_on_the_way_back_from_a_canvas_it_found() {
    let mut shelf = on_a_desk();
    shelf.types("menu");
    shelf.presses(&card(LUNCH));
    shelf.cx.host().stream::<HostReturn>().send(Vec::new());
    shelf.cx.run_until_parked();
    assert_eq!(shelf.lines(GALLERY), [LUNCH, DINNER]);
}

#[test]
fn the_keys_walk_the_gallery_across_and_down_and_come_back_to_the_card_they_opened() {
    let mut shelf = on_a_desk();
    shelf.types("i");
    shelf.cx.simulate_submit("canvas/find");
    shelf.cx.run_until_parked();
    assert_eq!(focused(&shelf.cx), Some(GALLERY));
    shelf.presses("canvas/find-clear");
    shelf.cx.simulate_focus(GALLERY);
    let stands = |shelf: &Shelved, path: &str| {
        let card = shelf.cx.interactivity(&card(path));
        card.aria.active_descendant
    };
    shelf.keys(GALLERY, &["home", "down"]);
    assert!(stands(&shelf, NORTH), "under the first of four");
    shelf.keys(GALLERY, &["up", "right"]);
    assert!(stands(&shelf, TILL));
    shelf.keys(GALLERY, &["enter"]);
    assert_eq!(focused(&shelf.cx), Some(aloud::DRAWN));
    assert_eq!(heard(&shelf.cx, aloud::DRAWN), "till.grida");
    shelf.keys(aloud::DRAWN, &["escape"]);
    assert_eq!(focused(&shelf.cx), Some(GALLERY));
    assert!(stands(&shelf, TILL));
}

#[test]
fn the_keys_choose_a_folder_beside_the_gallery_and_stay_on_it() {
    let mut shelf = on_a_desk();
    shelf.cx.simulate_focus(LIST);
    shelf.keys(LIST, &["end", "up", "up", "enter"]);
    assert_eq!(shelf.lines(GALLERY), [TILL, LUNCH, DINNER]);
    assert!(
        shelf
            .cx
            .interactivity(&within(DESIGN))
            .aria
            .active_descendant
    );
    shelf.keys(LIST, &["down", "enter"]);
    assert_eq!(shelf.lines(GALLERY), [LUNCH, DINNER]);
}

#[test]
fn only_the_cards_in_sight_have_their_first_screens_asked_for_and_once() {
    let mut shelf = shelved(&Files::some(), Some(480.));
    assert_eq!(
        shelf.covers_asked(),
        [""; 0],
        "nobody said what is in sight"
    );
    shelf.sees(0..2);
    assert_eq!(shelf.covers_asked(), [PLAN, TILL]);
    shelf.sees(1..3);
    assert_eq!(shelf.covers_asked(), [PLAN, TILL, LUNCH]);
    shelf.sees(0..2);
    assert_eq!(shelf.covers_asked().len(), 3, "they are kept");
    shelf.files.has(TILL, 2, Some(NOON + 9 * HOUR));
    shelf.files_moved();
    assert_eq!(shelf.covers_asked().last().unwrap(), TILL);
    assert_eq!(
        shelf.covers_asked().len(),
        4,
        "only the one that is another"
    );
}

#[test]
fn a_card_never_shows_an_older_version_when_the_new_one_is_refused() {
    let mut shelf = on_a_desk();
    let pictured = |shelf: &Shelved| {
        let shown = format!("{:?}", shelf.cx.node(&card(PLAN)));
        shown.contains("Welcome")
    };
    assert!(!pictured(&shelf));
    shelf.sees(0..2);
    assert!(pictured(&shelf));
    shelf
        .cx
        .host()
        .handle::<Query<canvas_contract::Contract>>(|query| match query {
            canvas_contract::Query::Cover { .. } => {
                Err(Error::new("internal", "no node".to_owned()))
            }
            _ => Ok(no_edits()),
        });
    shelf.files.has(PLAN, 2, Some(NOON + 9 * HOUR));
    shelf.files_moved();
    assert!(!pictured(&shelf), "the old screen is no longer the cover");
    let asked = shelf.covers_asked().len();
    shows_covers(&shelf.cx);
    shelf.reconnects();
    assert_eq!(
        shelf.covers_asked().len(),
        asked + 1,
        "and it is asked again"
    );
    assert!(pictured(&shelf));
    shelf.presses(&at(PLAN));
    assert!(shelf.cx.find("canvas/viewer").is_some());
}

#[test]
fn a_narrower_window_has_fewer_cards_beside_each_other() {
    let mut shelf = on_a_desk();
    for (wide, across) in [(1120., 4), (900., 3), (680., 2), (480., 1)] {
        shelf.cx.simulate_resize(wide, 844.);
        shelf.cx.run_until_parked();
        let gallery = format!("{:?}", shelf.cx.node(GALLERY));
        let first = gallery.split("\"canvas/lane\"").nth(1).unwrap();
        assert_eq!(first.matches("\"canvas/card:").count(), across, "{wide}");
        assert_eq!(shelf.lines(GALLERY).len(), 5);
    }
}

#[test]
fn a_phone_has_the_list_alone_and_asks_for_no_first_screen() {
    let mut shelf = on_a_phone();
    assert!(shelf.cx.find(GALLERY).is_none());
    let recent = [PLAN, TILL, LUNCH, DINNER, NORTH];
    let folders = [DESIGN, "/shared/grida/", "/home/river/"];
    let all: Vec<&str> = recent.into_iter().chain(folders).collect();
    assert_eq!(shelf.lines(LIST), all);
    assert_eq!(heard(&shelf.cx, &at(PLAN)), "plan. grida. 1 hour ago");
    shelf.presses(&within(DESIGN));
    assert!(shelf.cx.has_text("design"));
    assert_eq!(shelf.lines(LIST), [MENU, TILL]);
    shelf.types("lunch");
    assert_eq!(shelf.lines(LIST), [LUNCH]);
    shelf.types("plan");
    assert!(
        shelf.cx.has_text("No results for “plan”"),
        "it is not in design"
    );
    assert_eq!(shelf.covers_asked(), [""; 0]);
}

#[test]
fn a_loose_canvas_on_a_phone_is_listed_once_even_where_it_is_recent() {
    let files = Files::some();
    let now = "/shared/new.grida";
    let old = "/shared/old.grida";
    files.has(old, 1, None);
    files.has(now, 2, Some(NOON + 5 * HOUR));
    let mut shelf = shelved(&files, None);
    let recent = [now, PLAN, TILL, LUNCH, DINNER, NORTH];
    let below = [DESIGN, "/shared/grida/", "/home/river/", old];
    let all: Vec<&str> = recent.into_iter().chain(below).collect();
    assert_eq!(shelf.lines(LIST), all);
    shelf.presses(&at(old));
    assert!(shelf.cx.find("canvas/viewer").is_some());
}

#[test]
fn back_on_a_phone_leads_from_a_folder_to_the_list_it_stood_in() {
    let mut shelf = on_a_phone();
    shelf.presses(&within(DESIGN));
    shelf.presses(&within(MENU));
    assert_eq!(shelf.lines(LIST), [LUNCH, DINNER]);
    shelf.presses("canvas/page-back");
    assert_eq!(shelf.lines(LIST), [MENU, TILL]);
    shelf.presses("canvas/page-back");
    assert!(shelf.cx.has_text("Canvases"));
    assert!(shelf.cx.find("canvas/recent").is_some());
    // The first screen is the phone's root, so the phone slides a folder over it and back.
    assert!(shelf.cx.find("canvas/page-account").is_some());
    shelf.presses(&within(DESIGN));
    assert!(shelf.cx.find("canvas/page-account").is_none());
}

#[test]
fn a_phones_back_climbs_one_level_from_a_canvas_to_its_folder_and_to_the_first_screen() {
    // The app draws the page under this one as a finger draws it off only while the view takes the
    // Back itself: left to the window's history it draws an empty screen over a folder.
    let mut shelf = on_a_phone();
    assert!(
        shelf.cx.back_handler().is_none(),
        "the program is the phone's to leave"
    );
    view::testing::sweep(&mut shelf.cx, |cx| {
        // The app finds the screen under a swipe one below: `design` is one screen down, though its
        // path has two parts.
        let over = |cx: &TestAppContext| cx.interactivity("canvas/page").page;
        assert_eq!(over(cx), Some(0));
        for (screen, press) in [within(DESIGN), within(MENU), at(LUNCH)].iter().enumerate() {
            cx.simulate_click(press);
            cx.run_until_parked();
            assert_eq!(over(cx), Some(screen as u32 + 1), "{press}");
        }
        assert!(cx.find("canvas/viewer").is_some());
        for (screen, stands) in [(2, at(LUNCH)), (1, within(MENU)), (0, within(DESIGN))] {
            cx.simulate_back();
            cx.run_until_parked();
            assert_eq!(over(cx), Some(screen), "{stands}");
            assert!(cx.find(&stands).is_some(), "{stands}");
        }
        assert!(cx.back_handler().is_none());
    });
}

#[test]
fn a_long_folder_keeps_the_folder_it_ends_in_in_a_part_of_its_own() {
    let files = Files::default();
    files.has(
        "/home/river/a/long/way/down/to/sketches/one.grida",
        1,
        Some(NOON),
    );
    for wide in [None, Some(1200.)] {
        let shelf = shelved(&files, wide);
        let texts = shelf.cx.texts();
        assert!(texts.iter().any(|text| text == "/sketches"), "{texts:?}");
    }
}

#[test]
fn a_link_opens_a_folder_or_a_canvas_wherever_it_lies() {
    for touch in [false, true] {
        let mut shelf = match touch {
            true => on_a_phone(),
            false => on_a_desk(),
        };
        let shown = match touch {
            true => LIST,
            false => GALLERY,
        };
        shelf.routes.send("folder/shared/design/menu".to_owned());
        shelf.cx.run_until_parked();
        assert_eq!(shelf.lines(shown), [LUNCH, DINNER]);
        for route in [
            "home/river/north.grida",
            "home/river/north.grida/f1",
            "folder/drafts/north.grida/f1",
            NORTH,
        ] {
            shelf.routes.send(route.to_owned());
            shelf.cx.run_until_parked();
            assert!(shelf.cx.find("canvas/viewer").is_some(), "{route}");
            assert!(shelf.cx.find(design::OPENS_NOTHING).is_none(), "{route}");
        }
        shelf.routes.send(String::new());
        shelf.cx.run_until_parked();
        assert!(shelf.lines(shown).len() >= 5, "touch {touch}");
    }
}

#[test]
fn a_folder_named_like_a_canvas_has_a_link_of_its_own() {
    let folder = "shared/a%2E.grida/drafts";
    let route = folder_route(folder);
    let Some(Place::Folder(parsed)) = place_of(&route) else {
        panic!()
    };
    assert_eq!(parsed, format!("/{folder}/"));
}

#[test]
fn a_link_that_names_no_canvas_says_so_over_the_list_until_one_is_opened() {
    for mut shelf in [on_a_desk(), on_a_phone()] {
        shelf.routes.send(PLAN.to_owned());
        shelf.cx.simulate_link_to_nothing("nowhere");
        assert!(shelf.cx.find("canvas/viewer").is_none());
        shelf.presses(&at(PLAN));
        assert!(shelf.cx.find(design::OPENS_NOTHING).is_none());
    }
}

#[test]
fn an_opened_canvas_follows_no_list() {
    let mut shelf = on_a_desk();
    shelf.presses(&at(PLAN));
    let listed = |shelf: &Shelved| {
        let asked = shelf.cx.host().requests::<Query<files_trait::Asked>>();
        let lists = |query: &files_trait::Query| matches!(query, files_trait::Query::List { .. });
        asked.iter().filter(|query| lists(query)).count()
    };
    let before = listed(&shelf);
    shelf.files_moved();
    assert_eq!(listed(&shelf), before);
}

#[test]
fn no_canvases_and_a_refused_list_each_say_so() {
    for wide in [Some(1120.), None] {
        let shelf = shelved(&Files::default(), wide);
        assert!(shelf.cx.find("canvas/none").is_some());
        assert!(shelf.cx.find("canvas/find").is_none());
        let mut cx = TestAppContext::new();
        cx.host().handle::<Query<files_trait::Asked>>(|_| {
            Err(view::host::malformed("no files".to_owned()))
        });
        cx.simulate_touch(wide.is_none());
        cx.open::<Canvas>();
        cx.run_until_parked();
        assert!(cx.find("canvas/refused-refused").is_some());
    }
}

#[test]
fn a_finger_only_looks_and_the_title_row_leads_back() {
    let Shelved { mut cx, routes, .. } = on_a_phone();
    routes.send(PLAN.to_owned());
    cx.run_until_parked();
    assert!(cx.find("canvas/edit").is_none(), "a finger only views");
    let next = cx.interactivity("canvas/next");
    assert_eq!(next.aria.disabled, Some(true), "it holds no frame yet");
    assert!(
        cx.find("canvas/list").is_none(),
        "the title row leads to them"
    );
    assert!(cx.has_text("plan.grida"), "{:?}", cx.texts());
    assert!(cx.find("canvas/page-title").is_some());
    cx.simulate_click("canvas/page-back");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<HostNavigate>().last(),
        Some(&Navigation::Back),
        "the canvas a link landed on is the phone's to leave"
    );
    cx.simulate_click("canvas/page-list");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<HostNavigate>().last(),
        Some(&Navigation::Replace(Vec::new())),
        "and the canvases are one press away"
    );
    assert!(cx.has_text("Canvases"), "{:?}", cx.texts());
}
