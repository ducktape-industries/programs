//! What `Moves` remembers for parts kept apart: a row is seen while the lowering that asked for it
//! last stands, so one part drawn again forgets nothing of another's, a mark that goes to another part
//! moves as it goes, and a row that was taken away starts afresh.
use std::collections::BTreeMap;

use super::*;
use crate::design::Moves;

#[derive(Default)]
struct Works {
    doing: BTreeMap<u64, u32>,
    crowned: u64,
}

#[derive(Default, Serialize, Deserialize)]
struct Desks {
    rows: Vec<u64>,
    #[serde(skip)]
    works: Option<Entity<Works>>,
    #[serde(skip)]
    moves: Moves<u64, u32>,
    #[serde(skip)]
    crown: Moves<(), u64>,
}

impl View for Desks {
    const NAME: &'static str = "Desks";
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.works = Some(cx.new(|_| Works {
            doing: BTreeMap::from([(1, 10), (2, 20), (3, 30)]),
            crowned: 1,
        }));
        self.rows = vec![1, 2, 3];
    }
}

impl Desks {
    fn row(&self, row: u64, cx: &App) -> AnyElement {
        let works = self.works.as_ref().expect("attached");
        let doing = works.tells(move |works| works.doing[&row]);
        let is_crowned = works.tells(move |works| works.crowned == row);
        let moved = self.moves.row(row, doing, cx);
        let crown = is_crowned.then(|| self.crown.row((), row, cx)).flatten();
        div()
            .id(format!("desk-{row}"))
            .children(moved.map(|moved| format!("{row} was {}, moved {}", moved.from, moved.times)))
            .children(crown.map(|moved| format!("{row} took the crown of {}", moved.from)))
            .into_any_element()
    }
}

impl Render for Desks {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.rows.iter().map(|&row| {
            cx.memo(format!("desk-{row}"), row, move |desks, _, cx| {
                desks.row(row, cx)
            })
        });
        div().id("desks").children(rows)
    }
}

struct Opened {
    cx: TestAppContext,
    desks: Entity<Desks>,
    works: Entity<Works>,
}

impl Opened {
    fn new() -> Self {
        let mut cx = TestAppContext::new();
        let desks = cx.open::<Desks>();
        cx.run_until_parked();
        let works = desks.read(|desks| desks.works.clone().expect("attached"));
        Self { cx, desks, works }
    }

    fn hears<R>(&mut self, news: impl FnOnce(&mut Works) -> R) -> Vec<String> {
        self.cx.update(&self.works, |works, _, cx| {
            news(works);
            cx.notify();
        });
        self.cx.run_until_parked();
        self.cx.texts()
    }

    fn shows(&mut self, rows: &[u64]) -> Vec<String> {
        let rows = rows.to_vec();
        self.cx.update(&self.desks, |desks, _, cx| {
            desks.rows = rows;
            cx.notify();
        });
        self.cx.run_until_parked();
        self.cx.texts()
    }
}

#[test]
fn a_part_drawn_again_forgets_no_move_of_the_parts_that_stand() {
    let mut at = Opened::new();
    assert!(at.cx.texts().is_empty());
    let first = "1 was 10, moved 1";
    assert_eq!(at.hears(|works| works.doing.insert(1, 11)), [first]);
    for doing in [21, 22, 23] {
        at.hears(|works| works.doing.insert(2, doing));
    }
    assert_eq!(at.cx.texts(), [first, "2 was 22, moved 3"]);
    at.hears(|works| works.doing.insert(1, 12));
    assert_eq!(at.cx.texts(), ["1 was 11, moved 2", "2 was 22, moved 3"]);
}

#[test]
fn a_mark_that_goes_to_another_part_moves_as_it_goes() {
    let mut at = Opened::new();
    for doing in [31, 32] {
        at.hears(|works| works.doing.insert(3, doing));
    }
    let said = at.hears(|works| works.crowned = 2);
    assert!(
        said.contains(&"2 took the crown of 1".to_owned()),
        "{said:?}"
    );
}

#[test]
fn a_row_taken_away_starts_afresh_as_it_is_shown_again() {
    let mut at = Opened::new();
    at.hears(|works| works.doing.insert(1, 11));
    at.shows(&[2, 3]);
    at.hears(|works| works.doing.insert(1, 12));
    at.hears(|works| works.doing.insert(2, 21));
    assert_eq!(at.shows(&[1, 2, 3]), ["2 was 20, moved 1"]);
}
