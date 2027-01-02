use super::*;
use view::wire;

const WAITS_SPEC: &str = r#"{"root":"pane","elements":{
    "pane":{"type":"Stack","children":["small","plain","large","line","face"]},
    "small":{"type":"Spinner","props":{"size":"sm"}},
    "plain":{"type":"Spinner","props":{"label":"Reading the logs"}},
    "large":{"type":"Spinner","props":{"size":"lg"}},
    "line":{"type":"Skeleton","props":{"height":"16px"}},
    "face":{"type":"Skeleton","props":{"width":"40px","height":"40px","rounded":true}}
}}"#;

const HIDDEN_SPEC: &str = r#"{"root":"pane","elements":{
    "pane":{"type":"Text","props":{"text":"Later"},"visible":false}
}}"#;

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Told {
    #[serde(skip)]
    surfaces: Surfaces,
    source: String,
}

impl View for Told {
    const NAME: &'static str = "Told";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host];
}

impl Render for Told {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<view::Theme>();
        let surface = self.surfaces.get("told", cx);
        crate::render(
            &surface,
            "doc",
            &self.source,
            &design::POINTER,
            &theme,
            &Hooks::default(),
            cx,
        )
    }
}

fn told(source: &str) -> TestAppContext {
    let mut cx = TestAppContext::new();
    let doc = cx.open::<Told>();
    cx.update(&doc, |doc, _, cx| {
        doc.source = source.to_owned();
        cx.notify();
    });
    cx.run_until_parked();
    cx
}

fn repeat(node: &wire::Node) -> Option<&wire::Repeat> {
    let motion = node.interactivity()?.motion.as_ref()?;
    motion.repeat.as_ref()
}

fn is_the_loading_circle(node: &wire::Node) -> bool {
    let wire::Node::Svg {
        source: wire::SvgSource::Asset(path),
        ..
    } = node
    else {
        return false;
    };
    *path == format!("icons/{}.svg", design::LOADING_CIRCLE)
}

fn what_holds_a_loading_circle<'a>(node: &'a wire::Node, out: &mut Vec<&'a wire::Node>) {
    for child in node.children() {
        if is_the_loading_circle(child) {
            out.push(node);
        }
        what_holds_a_loading_circle(child, out);
    }
}

fn loading_circles_all_turning(cx: &TestAppContext) -> usize {
    let mut holders = Vec::new();
    what_holds_a_loading_circle(cx.root(), &mut holders);
    for holder in &holders {
        let turn = repeat(holder).expect("a loading circle that turns");
        assert_eq!(turn.pose.rotate_turns, Some(1.));
    }
    holders.len()
}

#[test]
fn every_spinner_turns_at_the_size_it_names_and_every_skeleton_pulses() {
    let cx = told(WAITS_SPEC);
    assert_eq!(loading_circles_all_turning(&cx), 3);
    let two_rems = Some(gpui::Length::from(gpui::rems(2.)));
    assert_eq!(cx.style("doc-large-circle").size.width, two_rems);
    assert!(cx.has_text("Reading the logs"));
    for block in ["doc-line", "doc-face"] {
        let pulse = repeat(cx.node(block)).expect("a placeholder that pulses");
        assert!(pulse.alternate, "{block} fades and comes back");
    }
}

#[test]
fn an_op_on_its_way_turns_the_loading_circle_after_its_word() {
    let mut cx = TestAppContext::new();
    cx.open::<Doc>();
    cx.run_until_parked();
    assert_eq!(loading_circles_all_turning(&cx), 0);
    cx.simulate_click("doc-send");
    cx.simulate_click("doc-approval-approve");
    cx.run_until_parked();
    assert!(cx.has_text("Sending…"));
    assert_eq!(loading_circles_all_turning(&cx), 1);
}

#[test]
fn a_spec_nothing_draws_of_says_why_and_shows_no_wait() {
    let rootless = told(r#"{"elements":{}}"#);
    assert_eq!(rootless.texts(), ["the JSON names no root"]);
    let missing = told(r#"{"root":"pane","elements":{}}"#);
    assert_eq!(missing.texts(), ["the root pane is not an element"]);
    let cut = told(r#"{"root":"pane","elements":{"pane":{"type":"Te"#);
    assert!(cut.texts()[0].starts_with("the JSON is not whole"));
    assert!(told(HIDDEN_SPEC).texts().is_empty());
}
