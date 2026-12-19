use super::*;

const ROW_SPEC: &str = r#"{"root":"pane","elements":{
    "pane":{"type":"Stack","props":{"gap":"md"},"children":["add","row","agree"]},
    "add":{"type":"Stack","props":{"direction":"horizontal","gap":"sm","align":"end"},"children":["draft","push"]},
    "draft":{"type":"Input","props":{"label":"New task","name":"draft","placeholder":"Write a task","value":{"$bindState":"/draft"}}},
    "push":{"type":"Button","props":{"label":"Add"}},
    "row":{"type":"Stack","props":{"direction":"horizontal","align":"center","justify":"between"},"children":["done","state"]},
    "done":{"type":"Checkbox","props":{"label":"Read the spec","name":"done","checked":{"$bindState":"/done"}}},
    "state":{"type":"Badge","props":{"text":"Done"}},
    "agree":{"type":"Switch","props":{"label":"I agree","name":"agree","checked":{"$bindState":"/agree"}}}
},"state":{"draft":"","done":true,"agree":false}}"#;

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Laid {
    #[serde(skip)]
    surfaces: Surfaces,
}

impl View for Laid {
    const NAME: &'static str = "Laid";
}

impl Render for Laid {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<view::Theme>();
        let surface = self.surfaces.get("laid");
        crate::render(
            &surface,
            "doc",
            ROW_SPEC,
            &design::POINTER,
            &theme,
            &Hooks::default(),
            cx,
        )
    }
}

fn shown(cx: &TestAppContext, text: &str) -> usize {
    cx.texts().iter().filter(|shown| *shown == text).count()
}

#[test]
fn a_checkbox_and_a_switch_show_their_label_once() {
    let mut cx = TestAppContext::new();
    cx.open::<Laid>();
    cx.run_until_parked();
    assert_eq!(shown(&cx, "Read the spec"), 1);
    assert_eq!(shown(&cx, "I agree"), 1);
}

#[test]
fn a_row_spans_its_column_and_its_field_takes_the_room_left() {
    let mut cx = TestAppContext::new();
    cx.open::<Laid>();
    cx.run_until_parked();
    let whole = Some(gpui::Length::from(gpui::relative(1.)));
    assert_eq!(cx.style("doc-add").size.width, whole);
    assert_eq!(cx.style("doc-row").size.width, whole);
    assert_eq!(cx.style("doc-draft-room").flex_grow, Some(1.));
    assert!(
        cx.find("doc-push-room").is_none(),
        "a button keeps its own width"
    );
    assert!(
        cx.find("doc-done-room").is_none(),
        "a checkbox keeps its own width"
    );
    assert_eq!(cx.style("doc-done-field").size.width, None);
}
