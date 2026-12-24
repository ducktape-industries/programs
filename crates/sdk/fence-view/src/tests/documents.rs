//! One document drawn under two names at once, as a file is in two panes: its screen is the same one
//! in both, and each pane has its own drawing of its diagram.
use std::rc::Rc;

use super::*;

const PLAN: [(&str, &str); 2] = [
    ("mermaid", "flowchart LR\n  A[Start] --> B[End]"),
    (
        "json-render",
        r#"{"root":"card","elements":{
    "card":{"type":"Card","props":{"title":"Greeter"},"children":["line","go"]},
    "line":{"type":"Text","props":{"text":{"$template":"Said: ${/said}"}}},
    "go":{"type":"Button","props":{"label":"Wave"},"on":{"press":{"action":"setState","params":{"statePath":"/said","value":"hi"}}}}
},"state":{"said":"nothing"}}"#,
    ),
];

#[derive(Default, Serialize, Deserialize)]
struct Panes {
    #[serde(skip)]
    fences: Fences,
}

impl View for Panes {
    const NAME: &'static str = "Panes";
    const CAPABILITIES: &'static [Capability] = &[Capability::Text];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.fences = Fences::new(cx);
    }
}

impl Render for Panes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<view::Theme>();
        let plan = PLAN.map(|(lang, text)| markdown::Block::Code(lang.into(), text.into()));
        let on_link: markdown::OnLink = Rc::new(|_, _, _| {});
        let panes = ["left", "right"].map(|name| {
            let fences = &self.fences;
            let mut fence = fences.in_document("plan".into(), name, &design::POINTER, &theme, cx);
            markdown::desktop::render_blocks(name, &plan, &theme, &on_link, &mut fence)
        });
        div().children(panes)
    }
}

#[test]
fn a_documents_screen_is_one_in_both_panes_and_its_diagrams_stand_apart() {
    let mut cx = TestAppContext::new();
    cx.host().measure_text();
    let _panes = cx.open::<Panes>();
    cx.run_until_parked();
    clicked(&mut cx, "plan-1-go");
    let said = cx.texts().into_iter().filter(|text| text == "Said: hi");
    assert_eq!(said.count(), 2, "{:?}", cx.texts());
    for pane in ["left", "right"] {
        cx.simulate_bounds(&format!("plan-{pane}-0-room"), (0., 0.), (100_000., 400.));
        cx.run_until_parked();
    }
    clicked(&mut cx, "plan-left-0-switch");
    assert!(!stands(&cx, "plan-left-0-drawing"));
    assert!(stands(&cx, "plan-right-0-drawing"));
}
