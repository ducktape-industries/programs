//! One screen drawn at each stance: what it says stays, and a ruled one stands between two rules, in no box.
use super::*;
use crate::{Setting, Stance};

const CLOSED: &str = r#"{"root":"closed","elements":{
    "closed":{"type":"Card","props":{"title":"Closed","description":"this week"},"children":["people"]},
    "people":{"type":"BarGraph","props":{"direction":"horizontal","data":[{"label":"Ada","value":9}]}}
}}"#;

const OF_CARDS: &str = r#"{"root":"week","elements":{
    "week":{"type":"Stack","props":{},"children":["opened","merged"]},
    "opened":{"type":"Card","props":{"title":"Opened"},"children":[]},
    "merged":{"type":"Card","props":{"title":"Merged"},"children":[]}
}}"#;

const COUNTS: &str = r#"{"root":"all","elements":{
    "all":{"type":"Stack","props":{},"children":["days","table"]},
    "days":{"type":"BarGraph","props":{"data":[{"label":"Mon","value":9},{"label":"Tue","value":9}]}},
    "table":{"type":"Table","props":{"columns":["What","Before"],"rows":[["a key to its letter","25.7ms"],["short"]]}}
}}"#;

const PLAN: &str = r#"{"root":"table","elements":{
    "table":{"type":"Table","props":{"columns":["Where it runs today","Where it runs next","Who moves it there","What it costs a month"],"rows":[["on one computer"]]}}
}}"#;

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Stands {
    #[serde(skip)]
    surfaces: Surfaces,
}

impl View for Stands {
    const NAME: &'static str = "Stands";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host];
}

impl Render for Stands {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<view::Theme>();
        let ladder = design::POINTER;
        let screens = [
            ("boxed", Stance::Boxed, CLOSED),
            ("ruled", Stance::Ruled, CLOSED),
            ("cards", Stance::Ruled, OF_CARDS),
            ("boxed-counts", Stance::Boxed, COUNTS),
            ("ruled-counts", Stance::Ruled, COUNTS),
            ("boxed-plan", Stance::Boxed, PLAN),
            ("ruled-plan", Stance::Ruled, PLAN),
        ]
        .map(|(key, stance, source)| {
            let setting = Setting {
                stance,
                ..Setting::default()
            };
            (self.surfaces).draw_as(setting, key, source, &ladder, &theme, cx)
        });
        div().children(screens)
    }
}

#[test]
fn a_ruled_screen_stands_between_two_rules_its_cards_bare_and_its_lying_bars_thinner() {
    let mut cx = TestAppContext::new();
    let _stands = cx.open::<Stands>();
    cx.run_until_parked();
    let rules = |key: &str| {
        let lines = &cx.style(key).border_widths;
        [lines.top, lines.bottom, lines.left].map(|line| line.is_some())
    };
    assert_eq!(rules("boxed-spec"), [false; 3]);
    assert_eq!(rules("ruled-spec"), [true, true, false]);
    let boxed = |key: &str| {
        let card = cx.style(key);
        (card.background.is_some(), card.border_widths.left.is_some())
    };
    assert_eq!(boxed("boxed-closed"), (true, true));
    for bare in ["ruled-spec", "ruled-closed", "cards-opened", "cards-merged"] {
        assert_eq!(boxed(bare), (false, false), "{bare}");
    }
    let bar = |key: &str| {
        let bar = cx.style(&format!("{key}-people-fill-0")).size.height;
        view::testing::drawn_px(bar).expect("a bar's height")
    };
    assert!(bar("ruled") < bar("boxed"));
    for said in ["Closed", "this week", "Ada"] {
        let times = cx.texts().iter().filter(|text| *text == said).count();
        assert_eq!(times, 2, "{said}, on both");
    }
}

#[test]
fn a_ruled_screens_bars_are_of_one_tone_and_its_tables_columns_share_its_width() {
    let mut cx = TestAppContext::new();
    let _stands = cx.open::<Stands>();
    cx.run_until_parked();
    let tones = |key: &str| {
        let bar = |at: usize| cx.style(&format!("{key}-days-fill-{at}"));
        bar(0).background == bar(1).background
    };
    assert_eq!(["boxed-counts", "ruled-counts"].map(tones), [false, true]);
    let ruled = cx.node("ruled-counts-table-grid");
    let rows = ruled.children()[0].children();
    let shares = rows.iter().map(|row| {
        let cells = row.children().iter();
        let share = |cell: &view::wire::Node| {
            let style = cell.style().expect("a cell's style");
            cx.styles()[style].flex_grow
        };
        cells.map(share).collect::<Vec<_>>()
    });
    for shares in shares {
        assert_eq!(
            shares,
            [Some(19.), Some(6.)],
            "in every row, the short one too"
        );
    }
}

#[test]
fn a_table_at_either_stance_is_never_so_narrow_that_a_column_leaves_words_no_room() {
    let mut cx = TestAppContext::new();
    let _stands = cx.open::<Stands>();
    cx.run_until_parked();
    let four = |words: design::Type| 4. * design::least_column(words).0;
    let px = |rems: f32| view::testing::drawn_px(Some(view::Rems(rems).into()));
    let boxed = cx.style("boxed-plan-table-grid").min_size.width;
    assert_eq!(
        view::testing::drawn_px(boxed),
        px(four(design::POINTER.small))
    );
    let stands = cx.style("boxed-plan-table-grid").align_self;
    assert!(stands.is_some(), "its box ends where its columns do");
    let ruled = cx.node("ruled-plan-table-grid").children()[0].style();
    let ruled = cx.styles()[ruled.expect("a style")].min_size.width;
    let less_the_last_gap = four(design::POINTER.secondary) - design::space::MD.0;
    assert_eq!(view::testing::drawn_px(ruled), px(less_the_last_gap));
}

#[test]
fn a_ruled_table_says_how_much_it_holds_and_a_cell_its_columns_name() {
    let mut cx = TestAppContext::new();
    cx.open::<Stands>();
    cx.run_until_parked();
    let heard = |key: &str| {
        let at = cx.interactivity(&format!("ruled-counts-table-grid{key}"));
        (
            at.role.unwrap(),
            at.aria.label.as_deref().map(str::to_owned),
        )
    };
    let said = |words: &str| Some(words.to_owned());
    assert_eq!(heard(""), (Role::Table, said("What, Before")));
    assert_eq!(heard("-0-1-cell").0, Role::ColumnHeader);
    assert_eq!(heard("-1-1-cell"), (Role::Cell, said("Before: 25.7ms")));
    assert_eq!(heard("-2-1-cell"), (Role::Cell, said("Before: empty")));
    assert!(cx.interactivity("ruled-counts-table").role.is_none());
}
