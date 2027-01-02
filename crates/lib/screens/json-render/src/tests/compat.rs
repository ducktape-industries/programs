use super::*;

const SHOWN_SPEC: &str = r#"{"root":"page","elements":{
    "page":{"type":"Stack","children":["pin","rate","rated","sales","trend","revenue","picks","picked","one","chosen","plan","team","go","deck","many"]},
    "pin":{"type":"Icon","props":{"name":"MapPin","color":"primary"}},
    "rate":{"type":"Rating","props":{"label":"Score","value":{"$bindState":"/stars"}}},
    "rated":{"type":"Text","props":{"text":{"$concat":["stars=",{"$state":"/stars"}]}}},
    "sales":{"type":"BarGraph","props":{"title":"Sales","data":[{"label":"Mon","value":12},{"label":"Tue","value":24}]}},
    "trend":{"type":"LineGraph","props":{"data":[{"label":"Jan","value":3},{"label":"Feb","value":5},{"label":"Mar","value":4}]}},
    "revenue":{"type":"Metric","props":{"label":"Revenue","value":"125,000","prefix":"$","change":"+12.5%","changeType":"positive"}},
    "picks":{"type":"ToggleGroup","props":{"type":"multiple","items":[{"label":"Ay","value":"a"},{"label":"Bee","value":"b"}],"value":{"$bindState":"/picks"}}},
    "picked":{"type":"Text","props":{"text":{"$concat":["picks=",{"$state":"/picks"}]}}},
    "one":{"type":"ToggleGroup","props":{"items":[{"label":"Ex","value":"x"},{"label":"Why","value":"y"}],"value":{"$bindState":"/one"}}},
    "chosen":{"type":"Text","props":{"text":{"$concat":["one=",{"$state":"/one"}]}}},
    "plan":{"type":"Radio","props":{"label":"Plan","name":"plan","options":["Free","Pro"],"direction":"horizontal"}},
    "team":{"type":"Select","props":{"label":"Team","name":"team","options":["Core","App"]}},
    "go":{"type":"Link","props":{"label":"Docs","href":"https://json-render.dev","target":"_blank"}},
    "deck":{"type":"Carousel"},
    "many":{"type":"Rating","props":{"value":2,"max":1e12}}
},"state":{"stars":3,"picks":"","one":"x"}}"#;

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Shown {
    #[serde(skip)]
    surfaces: Surfaces,
}

impl View for Shown {
    const NAME: &'static str = "Shown";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host];
}

impl Render for Shown {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<view::Theme>();
        let surface = self.surfaces.get("shown", cx);
        crate::render(
            &surface,
            "doc",
            SHOWN_SPEC,
            &design::POINTER,
            &theme,
            &Hooks::default(),
            cx,
        )
    }
}

fn opened() -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.open::<Shown>();
    cx.run_until_parked();
    cx
}

fn shows(cx: &TestAppContext, text: &str) -> bool {
    cx.texts().iter().any(|shown| shown == text)
}

fn pressed(cx: &mut TestAppContext, name: &str) {
    cx.simulate_click(name);
    cx.run_until_parked();
}

#[test]
fn the_catalog_takes_the_playground_components_and_upstreams_props() {
    assert_eq!(crate::validate(&spec_of(SHOWN_SPEC)), Vec::new());
}

#[test]
fn the_playground_components_draw_as_upstream_draws_them() {
    let cx = opened();
    assert!(cx.find("doc-pin").is_some(), "the icon draws");
    assert!(shows(&cx, "Score"));
    assert!(shows(&cx, "Mon") & shows(&cx, "24"));
    let half = Some(gpui::Length::from(gpui::relative(0.5)));
    assert_eq!(cx.style("doc-sales-fill-0").size.height, half);
    assert!(cx.find("doc-trend-plot").is_some());
    assert!(shows(&cx, "Feb"));
    assert!(shows(&cx, "$125,000"));
    assert!(shows(&cx, "+12.5%"));
    assert!(shows(&cx, "Select..."));
    assert_eq!(
        cx.style("doc-plan-group").flex_direction,
        Some(gpui::FlexDirection::Row)
    );
}

#[test]
fn a_rating_sets_the_star_pressed_and_pressing_the_set_star_clears_it() {
    let mut cx = opened();
    assert!(shows(&cx, "stars=3"));
    pressed(&mut cx, "doc-rate-star-3");
    assert!(shows(&cx, "stars=0"));
    pressed(&mut cx, "doc-rate-star-5");
    assert!(shows(&cx, "stars=5"));
}

#[test]
fn a_toggle_group_keeps_upstreams_value_shape() {
    let mut cx = opened();
    pressed(&mut cx, "doc-picks-0");
    assert!(shows(&cx, "picks=a"));
    pressed(&mut cx, "doc-picks-1");
    assert!(shows(&cx, "picks=a,b"));
    pressed(&mut cx, "doc-picks-0");
    assert!(shows(&cx, "picks=b"));
    pressed(&mut cx, "doc-one-0");
    assert!(shows(&cx, "one=x"), "pressing the selected item keeps it");
    pressed(&mut cx, "doc-one-1");
    assert!(shows(&cx, "one=y"));
}

#[test]
fn directives_match_upstreams_edge_cases() {
    let state = json!({"flag": true, "word": "abc"});
    let noon = 1_797_681_600_000_u64;
    let props = json!({
        "cut": {"$truncate": "Hello, world!", "length": 10, "suffix": "..."},
        "kept": {"$truncate": "hello", "length": 10},
        "tight": {"$truncate": "abcdef", "length": 2, "suffix": "..."},
        "none": {"$truncate": "abcdef", "length": 0},
        "faces": {"$truncate": "\u{1F600}\u{1F600}", "length": 2},
        "flagged": {"$math": "add", "a": {"$state": "/flag"}, "b": 1},
        "unknown": {"$math": "power", "a": 7, "b": 2},
        "lone": {"$join": {"$state": "/word"}},
        "wide": {"$count": "\u{1F600}"},
        "ago": {"$format": "date", "value": "2026-12-19T09:00:00Z", "style": "relative", "now": noon},
        "ahead": {"$format": "date", "value": "2026-12-21", "style": "relative", "now": noon},
        "just": {"$format": "date", "value": noon, "style": "relative", "now": noon},
        "written": {"$format": "date", "value": "2026-08-28", "style": "medium"},
        "nowhen": {"$format": "date", "value": "", "style": "medium"},
        "offset": {"$format": "date", "value": "2026-12-18T23:30:00-05:00"},
        "missing": {"$format": "date", "value": "2026-02-30"}
    });
    let resolved = expr::resolve(&props, &state, &Scope::default());
    assert_eq!(resolved["written"], json!("28 Aug 2026"));
    assert_eq!(resolved["nowhen"], json!(""));
    assert_eq!(resolved["cut"], json!("Hello, ..."));
    assert_eq!(resolved["kept"], json!("hello"));
    assert_eq!(resolved["tight"], json!(".."));
    assert_eq!(resolved["none"], json!(""));
    assert_eq!(resolved["faces"], json!("\u{1F600}\u{1F600}"));
    assert_eq!(resolved["flagged"], json!(2));
    assert_eq!(resolved["unknown"], json!(7));
    assert_eq!(resolved["lone"], json!("abc"));
    assert_eq!(resolved["wide"], json!(2));
    assert_eq!(resolved["ago"], json!("3h ago"));
    assert_eq!(resolved["ahead"], json!("1d from now"));
    assert_eq!(resolved["just"], json!("just now"));
    assert_eq!(resolved["offset"], json!("12/19/2026"));
    assert_eq!(resolved["missing"], json!("2026-02-30"));
}

#[test]
fn a_link_opens_only_an_address_upstream_would_open() {
    let safe = |href: &str| crate::url::safe(href);
    assert_eq!(
        safe("  https://json-render.dev "),
        Some("https://json-render.dev".to_owned())
    );
    assert_eq!(safe("/files/a"), Some("/files/a".to_owned()));
    assert_eq!(
        safe("duck://pond/chat"),
        Some("duck://pond/chat".to_owned())
    );
    assert_eq!(safe("javascript:alert(1)"), None);
    assert_eq!(safe("java&#115;cript:alert(1)"), None);
    assert_eq!(safe("java\tscript:alert(1)"), None);
    assert_eq!(safe("   "), None);
}

#[test]
fn a_ratings_max_never_sets_how_much_the_view_builds() {
    let cx = opened();
    assert!(cx.find("doc-many-star-10").is_some());
    assert!(cx.find("doc-many-star-11").is_none());
}
