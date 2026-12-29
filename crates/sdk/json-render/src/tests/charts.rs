use super::*;
use identity_contract::Contract as Identity;
use view::methods::Query as Ask;
use view::wire;

const PEOPLE: &str = r#"{"root":"page","elements":{
    "page":{"type":"Stack","children":["people","split","days","hours"]},
    "people":{"type":"BarGraph","props":{"title":"Closed","direction":"horizontal","data":[{"label":"Bartholomew Featherstone","value":18},{"label":"Ada","value":9}]}},
    "split":{"type":"DonutGraph","props":{"total":"60h","caption":"this week","data":[{"label":"Building","value":45},{"label":"Review","value":15}]}},
    "days":{"type":"LineGraph","props":{"series":["Ada","Rae"],"data":[{"label":"Mon","Ada":4,"Rae":5},{"label":"Tue","Ada":6,"Rae":3}]}},
    "hours":{"type":"HeatMap","props":{"title":"Busy hours","rows":["Mon","Tue"],"columns":["00","01","02"],"values":[[0,1,0],[2,8,1]]}}
}}"#;

const NOTHING: &str =
    r#"{"root":"page","elements":{"page":{"type":"Text","props":{"text":"Elsewhere"}}}}"#;

const TABLE: &str = r#"{"root":"team","elements":{
    "team":{"type":"Table","props":{"columns":["Agent","Hours"],"bars":{"Hours":[7,18,4]},"rows":[["Rae","7h"],["Tess","18h"],["Ada","4h"]]}}
}}"#;

const NAMED: &str = r#"{"root":"page","elements":{
    "page":{"type":"Stack","children":["people","team"]},
    "people":{"type":"BarGraph","props":{"direction":"horizontal","data":[{"label":"Rae","value":18,"account":7},{"label":"Others","value":9}]}},
    "team":{"type":"Table","props":{"columns":["Agent","Hours"],"bars":{"Hours":[18,4]},"accounts":[8],"rows":[["Tess","18h"],["Others","4h"]]}}
}}"#;

const BOTH_WAYS: &str = r#"{"root":"page","elements":{
    "page":{"type":"Stack","children":["stands","lies"]},
    "stands":{"type":"BarGraph","props":{"data":[{"label":"Mon","value":12},{"label":"Tue","value":24}]}},
    "lies":{"type":"BarGraph","props":{"direction":"horizontal","data":[{"label":"Rae","value":18},{"label":"Ada","value":9}]}}
}}"#;

const SHORTENED: &str = r#"{"root":"team","elements":{
    "team":{"type":"Table","props":{"columns":["Agent","Tokens"],"bars":{"Tokens":[900000,1200000,null]},"rows":[["Rae","900K"],["Tess","1.2M"],["Ada","2h 30m"]]}}
}}"#;

const QUIET: &str = r#"{"root":"page","elements":{
    "page":{"type":"Stack","children":["hours","split"]},
    "hours":{"type":"HeatMap","props":{"title":"Busy hours","rows":["Mon","Tue"],"columns":["00","01"],"values":[[0,0],[0,0]]}},
    "split":{"type":"DonutGraph","props":{"data":[{"label":"Building","value":0}]}}
}}"#;

const LATER: &str = r#"{"root":"page","elements":{
    "page":{"type":"Stack","children":["next","old"]},
    "next":{"type":"RadarGraph","props":{"title":"Skills","data":[{"label":"Review","value":7}]}},
    "old":{"type":"Text","props":{"text":"Still here"}}
}}"#;

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Charts {
    #[serde(skip)]
    surfaces: Surfaces,
    #[serde(skip)]
    accounts: view::accounts::Accounts,
    source: String,
    in_a_row_that_lights: bool,
}

impl View for Charts {
    const NAME: &'static str = "Charts";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Blob,
        Capability::Chain,
        Capability::Host,
        Capability::Program,
    ];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts = view::accounts::Accounts::follow_then(
            cx,
            |charts| &mut charts.accounts,
            |charts, cx| charts.surfaces.wear(charts.accounts.faces(), cx),
        );
    }
}

impl Render for Charts {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<view::Theme>();
        let theme = match self.in_a_row_that_lights {
            true => theme.on_any_ground(),
            false => theme,
        };
        let ladder = design::POINTER;
        self.surfaces.draw("doc", &self.source, &ladder, &theme, cx)
    }
}

struct Shown {
    cx: TestAppContext,
    charts: Entity<Charts>,
}

impl Shown {
    fn new(source: &str) -> Self {
        let mut cx = TestAppContext::new();
        let charts = cx.open::<Charts>();
        cx.run_until_parked();
        let mut shown = Self { cx, charts };
        shown.reads(source);
        shown
    }

    fn reads(&mut self, source: &str) {
        self.cx.update(&self.charts, |charts, _, cx| {
            charts.source = source.to_owned();
            cx.notify();
        });
        self.cx.run_until_parked();
    }

    fn enters(&self, id: &str) -> bool {
        let motion = self.motion(id);
        motion.is_some_and(|motion| motion.enter.is_some())
    }

    fn motion(&self, id: &str) -> Option<&wire::Motion> {
        self.cx.node(id).interactivity()?.motion.as_deref()
    }

    fn holds(&self, text: &str) -> bool {
        self.cx.texts().iter().any(|shown| shown == text)
    }

    fn told(&self, id: &str) -> String {
        let node = self.cx.node(id).interactivity();
        let label = node.and_then(|node| node.aria.label.as_ref());
        label.map(ToString::to_string).unwrap_or_default()
    }

    fn agents(&self) -> Vec<String> {
        let texts = self.cx.texts().into_iter();
        let agent = |text: &String| ["Rae", "Tess", "Ada"].contains(&text.as_str());
        texts.filter(agent).collect()
    }
}

fn person(number: u64) -> identity_contract::Account {
    identity_contract::Account {
        number,
        card: identity_contract::Card {
            name: format!("person {number}"),
            avatar: None,
            bio: None,
            updated_at: 0,
        },
        control: identity_contract::mock::user(number),
    }
}

fn pictures(node: &wire::Node) -> usize {
    let its_own = usize::from(matches!(node, wire::Node::Svg { .. }));
    its_own + node.children().iter().map(pictures).sum::<usize>()
}

#[test]
fn a_chart_grows_the_first_time_it_is_shown_and_stands_when_it_is_shown_again() {
    let mut shown = Shown::new(PEOPLE);
    let parts = [
        "doc-people-fill-0",
        "doc-people-fill-1",
        "doc-split-share-0",
    ];
    assert_eq!(parts.map(|part| shown.enters(part)), [true; 3]);
    let half = Some(gpui::Length::from(gpui::relative(0.5)));
    assert_eq!(shown.cx.style("doc-people-fill-1").size.width, half);
    shown.reads(NOTHING);
    shown.reads(PEOPLE);
    assert_eq!(parts.map(|part| shown.enters(part)), [false; 3]);
    assert_eq!(shown.cx.style("doc-people-fill-1").size.width, half);
}

#[test]
fn a_chart_says_every_name_in_full_and_what_it_reads_to_someone_who_does_not_see_it() {
    let shown = Shown::new(PEOPLE);
    assert!(shown.holds("Bartholomew Featherstone"));
    assert!(shown.holds("Building") & shown.holds("this week"));
    let people = shown.told("doc-people-plot");
    assert_eq!(people, "Closed: Bartholomew Featherstone 18, Ada 9");
    let hours = "Busy hours: Tue 01. Mon most at 01, 1. Tue most at 01, 8";
    assert_eq!(shown.told("doc-hours-plot"), hours);
    assert!(shown.holds("Tue 01"), "the deepest cell is named");
    let split = shown.told("doc-split-plot");
    assert_eq!(split, "60h this week, Building 75%, Review 25%");
    let days = shown.told("doc-days-read");
    assert_eq!(days, "Ada: Mon 4, Tue 6. Rae: Mon 5, Tue 3");
    let shown = Shown::new(BOTH_WAYS);
    assert_eq!(shown.told("doc-stands-plot"), "Mon 12, Tue 24");
}

#[test]
fn a_cell_says_the_head_it_stands_under_and_a_pressed_head_says_the_new_order() {
    let mut shown = Shown::new(TABLE);
    assert_eq!(shown.told("doc-team-cell-1-1"), "Hours: 18h");
    assert_eq!(shown.told("doc-team-cell-1-0"), "", "a name needs no head");
    let quiet = shown.cx.heard();
    for order in ["greatest first", "least first"] {
        shown.cx.simulate_focus("doc-team-by-1");
        shown.cx.simulate_click("Order by Hours");
        shown.cx.run_until_parked();
        let said = shown.cx.heard();
        let news = said.iter().filter(|said| !quiet.contains(said));
        let news: Vec<&String> = news.collect();
        assert_eq!(news, [&format!("Ordered by Hours, {order}")]);
        let head = shown.cx.interactivity("doc-team-by-1");
        assert_eq!(head.aria.description.as_deref(), Some(order));
    }
    let plain = TABLE.replace(r#""bars":{"Hours":[7,18,4]},"#, "");
    let shown = Shown::new(&plain);
    assert_eq!(shown.told("doc-team-cell-2-1"), "Hours: 18h");
    assert_eq!(shown.told("doc-team-cell-2-0"), "");
}

#[test]
fn pressing_a_head_orders_the_rows_by_it_and_pressing_it_again_turns_them_round() {
    let mut shown = Shown::new(TABLE);
    assert_eq!(shown.agents(), ["Rae", "Tess", "Ada"]);
    let mut press = |name: &str| {
        shown.cx.simulate_click(name);
        shown.cx.run_until_parked();
        shown.agents()
    };
    assert_eq!(press("Order by Hours"), ["Tess", "Rae", "Ada"]);
    assert_eq!(press("Order by Hours"), ["Ada", "Rae", "Tess"]);
    assert_eq!(press("Order by Agent"), ["Ada", "Rae", "Tess"]);
    assert_eq!(press("Order by Agent"), ["Tess", "Rae", "Ada"]);
    let slides = shown
        .motion("doc-team-row-0")
        .and_then(|row| row.moves.clone());
    assert!(slides.is_some(), "a row slides to the place it takes");
}

#[test]
fn a_chart_still_being_written_holds_its_place_and_its_data_fades_in_there() {
    let (before, _) = PEOPLE.split_once(r#"{"label""#).unwrap();
    let mut shown = Shown::new(before);
    let breathes = shown.motion("doc-people-to-come");
    assert!(breathes.is_some_and(|motion| motion.repeat.is_some()));
    assert!(shown.holds("Closed"), "the title stands over the frame");
    shown.reads(PEOPLE);
    assert!(shown.enters("doc-people-came"));
    let leaves = shown.motion("doc-people-to-come");
    assert!(leaves.is_some_and(|motion| motion.repeat.is_none()));
    shown.reads(NOTHING);
    shown.reads(PEOPLE);
    assert!(shown.cx.find("doc-people-to-come").is_none());
}

#[test]
fn a_whole_spec_whose_chart_has_no_data_holds_a_frame_that_does_not_move() {
    let empty = r#"{"root":"days","elements":{"days":{"type":"LineGraph","props":{"data":[]}}}}"#;
    let shown = Shown::new(empty);
    let motion = shown.motion("doc-days-to-come");
    assert!(motion.is_none_or(|motion| motion.repeat.is_none()));
}

#[test]
fn a_component_this_screen_does_not_know_says_what_it_holds_beside_the_rest() {
    let shown = Shown::new(LATER);
    assert!(shown.holds("Skills") & shown.holds("Review 7"));
    assert!(shown.holds("RadarGraph needs a newer version of this screen"));
    assert!(shown.holds("Still here"));
}

#[test]
fn a_bar_and_a_row_wear_the_face_of_the_account_they_name_once_it_is_read() {
    let mut shown = Shown::new(NOTHING);
    let says = |shown: &Shown, account: fn(u64) -> Option<identity_contract::Account>| {
        (shown.cx.host()).handle::<Ask<Identity>>(move |query| match query {
            identity_contract::Query::Faces { accounts } => {
                let faces = accounts.into_iter().map(account);
                let faces = faces.map(|account| account.map(|account| account.face().into()));
                Ok(identity_contract::Reply::Faces(faces.collect()))
            }
            query => panic!("{query:?}"),
        });
    };
    says(&shown, |_| None);
    shown.reads(NAMED);
    let before = pictures(shown.cx.root());
    let faces = |shown: &Shown| pictures(shown.cx.root()) - before;
    assert!(shown.holds("Rae"), "a name waits for no face");

    says(&shown, |number| Some(person(number)));
    shown.cx.host().stand::<Identity>().moved();
    shown.cx.run_until_parked();
    assert_eq!(
        faces(&shown),
        2,
        "one before the bar's name, one before the row's"
    );

    shown.reads(NOTHING);
    shown.reads(NAMED);
    assert_eq!(faces(&shown), 2, "a face read once stands at once");
}

#[test]
fn a_bar_and_its_order_come_from_the_number_and_never_from_the_words() {
    let mut shown = Shown::new(SHORTENED);
    let wide = |shown: &Shown, row: usize| {
        let bar = format!("doc-team-bar-{row}-1");
        shown.cx.style(&bar).size.width
    };
    let share = |share: f32| Some(gpui::Length::from(gpui::relative(share)));
    assert_eq!(wide(&shown, 0), share(0.75));
    assert_eq!(wide(&shown, 1), share(1.));
    let unknown = shown.cx.find("doc-team-bar-2-1");
    assert!(unknown.is_none(), "no number, no bar");
    for order in [["Tess", "Rae", "Ada"], ["Rae", "Tess", "Ada"]] {
        shown.cx.simulate_click("Order by Tokens");
        shown.cx.run_until_parked();
        assert_eq!(shown.agents(), order, "one with no number comes last");
    }
}

#[test]
fn a_chart_of_nothing_names_no_busiest_cell_and_no_share() {
    let shown = Shown::new(QUIET);
    assert!(shown.cx.find("most").is_none());
    let hours = shown.told("doc-hours-plot");
    assert_eq!(hours, "Busy hours: nothing in any cell");
    assert_eq!(shown.told("doc-split-percent-0"), "0%");
    assert!(shown.cx.find("doc-split-to-come").is_none());
}

#[test]
fn a_row_with_fewer_cells_than_the_longest_leaves_their_place_empty() {
    let today = r#"{"root":"hours","elements":{"hours":{"type":"HeatMap","props":{
        "rows":["Mon","Tue"],"columns":["00","01","02","03"],"values":[[1,2,3,4],[5]]}}}}"#;
    let shown = Shown::new(today);
    let three_of_four = Some(gpui::Length::from(gpui::relative(0.75)));
    assert_eq!(shown.cx.style("rest").size.width, three_of_four);
    let read = "Tue 00. Mon most at 03, 4. Tue most at 00, 5";
    assert_eq!(shown.told("doc-hours-plot"), read);
}

fn cells(node: &wire::Node) -> Vec<wire::StyleId> {
    let its_own = match node.identity() {
        Some(wire::ElementIdWire::NamedInteger(name, _)) if name == "cell" => node.style(),
        _ => None,
    };
    let under = node.children().iter().flat_map(cells);
    its_own.into_iter().chain(under).collect()
}

#[test]
fn a_cell_of_a_heat_map_is_as_deep_in_a_row_that_lights_as_anywhere() {
    let hours = r#"{"root":"hours","elements":{"hours":{"type":"HeatMap","props":{
        "rows":["Mon"],"columns":["00","01","02"],"values":[[0,2,8]]}}}}"#;
    let mut shown = Shown::new(hours);
    let page = (shown.cx).update(&shown.charts, |_, _, cx| {
        cx.global::<view::Theme>().background
    });
    let colours = |shown: &Shown| -> Vec<gpui::Rgba> {
        let seen = cells(shown.cx.root()).into_iter().map(|cell| {
            let fill = shown.cx.styles()[cell].background.as_ref();
            let fill = fill.and_then(|fill| fill.color()?.as_solid());
            gpui::Rgba::from(page.blend(fill.expect("a cell's colour")))
        });
        seen.collect()
    };
    let anywhere = colours(&shown);
    assert_eq!(anywhere.len(), 3);
    shown.cx.update(&shown.charts, |charts, _, cx| {
        charts.in_a_row_that_lights = true;
        cx.notify();
    });
    shown.cx.run_until_parked();
    for (cell, seen) in colours(&shown).into_iter().zip(anywhere) {
        let off = [cell.r - seen.r, cell.g - seen.g, cell.b - seen.b].map(f32::abs);
        assert!(
            off.into_iter().all(|off| off < 0.01),
            "{cell:?} for {seen:?}"
        );
    }
}

#[test]
fn a_bar_is_square_whichever_way_it_grows() {
    let shown = Shown::new(BOTH_WAYS);
    for bar in ["doc-stands-fill-0", "doc-lies-fill-0"] {
        let corners = &shown.cx.style(bar).corner_radii;
        let round = [
            corners.top_left,
            corners.top_right,
            corners.bottom_left,
            corners.bottom_right,
        ];
        assert_eq!(round, [None; 4], "{bar}");
    }
}
