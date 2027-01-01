//! A screen for someone who hears it or has only the keys: where a press leaves the keys, what is
//! said of what it changed, and what the eye alone was told before.
use super::*;
use crate::{PropKind, Setting};
use view::accesskit::Action;

const SCREEN: &str = r#"{"root":"page","elements":{
    "page":{"type":"Stack","children":["note","fill","send","ask","rules","pick","volume","stars","cost"]},
    "note":{"type":"Alert","props":{"type":"warning","title":"Disk nearly full","message":"Two gigabytes are left"},"visible":{"$state":"/full"}},
    "fill":{"type":"Button","props":{"label":"Fill"},"on":{"press":{"action":"setState","params":{"statePath":"/full","value":true}}}},
    "send":{"type":"Button","props":{"label":"Send"},"on":{"press":{"action":"op","params":{"program":"chat","op":{"ping":{}}}}}},
    "ask":{"type":"Button","props":{"label":"Read the rules"},"on":{"press":{"action":"setState","params":{"statePath":"/rules","value":true}}}},
    "rules":{"type":"Dialog","props":{"title":"Rules","openPath":"/rules"}},
    "pick":{"type":"Select","props":{"label":"Country","name":"country","options":["Chile","Peru"],"value":{"$bindState":"/country"}}},
    "volume":{"type":"Slider","props":{"label":"Volume","name":"volume","min":0,"max":10,"value":{"$bindState":"/volume"}}},
    "stars":{"type":"Rating","props":{"label":"Taste","value":3,"interactive":false}},
    "cost":{"type":"Metric","props":{"label":"Cost","value":12,"change":"3%","changeType":"negative"}}
},"state":{"country":"Chile","volume":4,"full":false,"rules":false}}"#;

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Page {
    #[serde(skip)]
    surfaces: Surfaces,
    source: String,
    quoted: bool,
    touch: bool,
}

impl View for Page {
    const NAME: &'static str = "Page";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host, Capability::Program];
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<view::Theme>();
        let ladder = match self.touch {
            true => design::TOUCH,
            false => design::POINTER,
        };
        let screen = (self.surfaces).draw("doc", &self.source, &ladder, &theme, cx);
        let quote = self.quoted.then(|| {
            let setting = Setting {
                place: Some("quote"),
                ..Setting::default()
            };
            (self.surfaces).draw_as(setting, "doc", &self.source, &ladder, &theme, cx)
        });
        let quote = div().id("quote-of-doc").children(quote);
        div().child(screen).child(quote)
    }
}

pub(super) struct Shown {
    pub(super) cx: TestAppContext,
    page: Entity<Page>,
}

impl Shown {
    pub(super) fn new(source: &str) -> Self {
        let mut cx = TestAppContext::new();
        a_network_of_no_programs(&cx);
        let page = cx.open::<Page>();
        cx.run_until_parked();
        let mut shown = Self { cx, page };
        shown.reads(source);
        shown
    }

    fn reads(&mut self, source: &str) {
        self.cx.update(&self.page, |page, _, cx| {
            page.source = source.to_owned();
            cx.notify();
        });
        self.cx.run_until_parked();
    }

    fn press(&mut self, id: &str) {
        self.cx.simulate_focus(id);
        self.cx.simulate_click(id);
        self.cx.run_until_parked();
    }

    fn keys_stand_at(&self, id: &str) -> bool {
        let focused = self.cx.focused().and_then(view::wire::Node::identity);
        focused.is_some() & (focused == self.cx.node(id).identity())
    }

    fn named(&self, id: &str) -> String {
        let label = self.cx.interactivity(id).aria.label.as_ref();
        label.map(ToString::to_string).unwrap_or_default()
    }
}

#[test]
fn only_the_button_pressed_opens_the_question_below_the_block() {
    let source = r#"{"root":"card","elements":{
        "card":{"type":"Card","props":{"title":"Connection"},"children":["row"]},
        "row":{"type":"Stack","props":{"direction":"horizontal"},"children":["end","off"]},
        "end":{"type":"Button","props":{"label":"End the connection"},"on":{"press":{"action":"op","params":{"program":"chat","op":{"end":{}}}}}},
        "off":{"type":"Button","props":{"label":"Turn off"},"on":{"press":{"action":"op","params":{"program":"chat","op":{"end":{}}}}}}
    }}"#;
    for (touch, pressed, other) in [(true, "doc-off", "doc-end"), (false, "doc-end", "doc-off")] {
        let mut shown = Shown::new(source);
        shown.cx.update(&shown.page, |page, _, cx| {
            page.touch = touch;
            cx.notify();
        });
        shown.reads(&source.replace("Connection", "Connection with more details"));
        assert_eq!(shown.cx.interactivity(pressed).aria.expanded, Some(false));
        assert!(shown.cx.find("doc-approval").is_none());
        shown.press(pressed);
        let control = shown.cx.interactivity(pressed);
        assert_eq!(control.aria.expanded, Some(true));
        assert!(control.aria.has_popup.is_none());
        assert_eq!(shown.cx.interactivity(other).aria.expanded, Some(false));
        let children = shown.cx.node("doc-spec").children();
        assert_eq!(children[0].key(), Some("doc-card"));
        assert_eq!(children[1].key(), Some("doc-approval"));
        assert!(shown.keys_stand_at("doc-approval-cancel"));
        assert!(shown.cx.find("doc-approval-approve").is_some());
        shown.press("doc-approval-cancel");
        assert_eq!(shown.cx.interactivity(pressed).aria.expanded, Some(false));
    }
}

#[test]
fn a_card_and_a_dialog_that_come_of_a_press_take_the_keys_and_a_cancel_is_said() {
    let mut shown = Shown::new(SCREEN);
    shown.press("doc-send");
    assert_eq!(shown.cx.interactivity("doc-fill").aria.expanded, None);
    assert!(shown.keys_stand_at("doc-approval-cancel"));
    let card = shown.cx.interactivity("doc-approval");
    let about = card.aria.description.as_deref();
    assert_eq!(about, Some("This is sent to chat in your name."));
    shown.press("doc-approval-cancel");
    assert!(shown.cx.heard().contains(&"Cancelled".to_owned()));
    shown.press("doc-ask");
    assert!(shown.keys_stand_at("doc-rules-close"));
}

#[test]
fn a_screen_that_also_stands_in_a_quote_gives_the_keys_to_the_place_that_was_pressed() {
    let mut shown = Shown::new(SCREEN);
    (shown.cx).update(&shown.page, |page, _, cx| {
        page.quoted = true;
        cx.notify();
    });
    shown.cx.run_until_parked();
    let mut click = |id: &str, lands_on: &str| {
        shown.cx.simulate_click(id);
        shown.cx.run_until_parked();
        assert!(shown.keys_stand_at(lands_on), "{id}");
    };
    click("doc-send", "doc-approval-cancel");
    click("doc-ask", "doc-rules-close");
    click("quote-pick-trigger", "quote-pick-trigger");
    click("doc-pick-option-1", "doc-pick-trigger");
    assert!(shown.cx.find("quote-approval-cancel").is_some());
}

#[test]
fn an_option_taken_gives_the_keys_back_to_the_trigger_that_says_it() {
    let mut shown = Shown::new(SCREEN);
    assert_eq!(shown.named("doc-pick-trigger"), "Chile, Country");
    shown.press("doc-pick-trigger");
    shown.press("doc-pick-option-1");
    assert!(shown.keys_stand_at("doc-pick-trigger"));
    assert_eq!(shown.named("doc-pick-trigger"), "Peru, Country");
}

#[test]
fn a_slider_says_its_value_and_turns_by_a_screen_readers_own_keys() {
    let mut shown = Shown::new(SCREEN);
    shown.press("doc-volume-more");
    assert!(shown.cx.heard().contains(&"Volume 5".to_owned()));
    assert!(shown.cx.has_text("5"), "{:?}", shown.cx.texts());
    let turn = |shown: &mut Shown, action| {
        (shown.cx).simulate_a11y_action("doc-volume-slider", action, None);
        shown.cx.run_until_parked();
        let slider = shown.cx.interactivity("doc-volume-slider");
        slider.aria.numeric_value
    };
    assert_eq!(turn(&mut shown, Action::Increment), Some(6.));
    assert_eq!(turn(&mut shown, Action::Decrement), Some(5.));
}

#[test]
fn an_alert_is_told_once_as_it_comes_and_never_for_standing_there() {
    let mut shown = Shown::new(SCREEN);
    let told = "Warning: Disk nearly full. Two gigabytes are left";
    let hears = |shown: &Shown| shown.cx.heard().contains(&told.to_owned());
    shown.press("doc-fill");
    assert!(hears(&shown), "{:?}", shown.cx.heard());
    assert_eq!(shown.named("doc-note"), "Warning");
    let stands = SCREEN.replace(r#""full":false"#, r#""full":true"#);
    let again = Shown::new(&stands);
    assert!(again.cx.has_text("Disk nearly full"));
    assert!(!hears(&again), "it stood there when the screen came");
}

#[test]
fn what_a_colour_or_a_picture_says_is_said_in_words() {
    let shown = Shown::new(SCREEN);
    assert_eq!(shown.named("doc-stars-stars"), "Taste: 3 of 5");
    assert_eq!(shown.named("doc-cost-change"), "down 3%");
}

#[test]
fn the_arrows_move_between_the_tabs_as_a_click_does() {
    let mut shown = Shown::new(
        r#"{"root":"page","elements":{"page":{"type":"Stack","children":["days","read"]},
        "days":{"type":"Tabs","props":{"label":"Days","value":{"$bindState":"/day"},"tabs":[
            {"label":"Monday","value":"mon"},{"label":"Tuesday","value":"tue"},{"label":"Friday","value":"fri"}]}},
        "read":{"type":"Text","props":{"text":{"$state":"/day"}}}},"state":{"day":"mon"}}"#,
    );
    let picked = |shown: &Shown| {
        let tabs = (0..3).map(|at| shown.cx.interactivity(&format!("doc-days-tab-{at}")));
        let picked: Vec<bool> = tabs.map(|tab| tab.aria.selected == Some(true)).collect();
        picked
    };
    assert_eq!(picked(&shown), [true, false, false]);
    shown.cx.simulate_focus("doc-days-list");
    for (key, stands) in [
        ("right", [false, true, false]),
        ("end", [false, false, true]),
        ("right", [true, false, false]),
        ("left", [false, false, true]),
    ] {
        shown.cx.simulate_key_down("doc-days-list", key);
        shown.cx.run_until_parked();
        assert_eq!(picked(&shown), stands, "{key}");
    }
    shown.cx.simulate_click("doc-days-tab-1");
    shown.cx.run_until_parked();
    assert_eq!(picked(&shown), [false, true, false], "a click");
}

#[test]
fn the_keys_reach_every_component_of_the_catalog_that_takes_a_press() {
    let value = |kind: PropKind| match kind {
        PropKind::Text | PropKind::Name | PropKind::Held => json!("Check"),
        PropKind::Number => json!(2),
        PropKind::Flag => json!(true),
        PropKind::Choice(words) => json!(words[0]),
        PropKind::Texts => json!(["One", "Two"]),
        PropKind::Rows => json!([["One"], ["Two"]]),
        PropKind::Records(fields) => {
            let record = |words: &str| {
                let held = fields
                    .iter()
                    .map(|field| ((*field).to_owned(), json!(words)));
                Value::Object(held.collect())
            };
            json!([record("1"), record("2")])
        }
        PropKind::Numbers => json!([1, 2]),
        PropKind::Figures => json!({"One": [1, 2]}),
        PropKind::Checks => json!([]),
        PropKind::Scalar => json!("1"),
        PropKind::Path => json!("/open"),
    };
    let presses = json!({"action": "setState", "params": {"statePath": "/open", "value": true}});
    for component in crate::CATALOG {
        for every in [false, true] {
            let props = component.props.iter().filter(|prop| every | prop.required);
            let props = props.map(|prop| (prop.name.to_owned(), value(prop.kind)));
            let on = component
                .events
                .iter()
                .map(|event| ((*event).to_owned(), presses.clone()));
            let spec = json!({
                "root": "one",
                "elements": {"one": {
                    "type": component.name,
                    "props": Value::Object(props.collect()),
                    "on": Value::Object(on.collect()),
                }},
                "state": {"open": true},
            });
            Shown::new(&spec.to_string());
        }
    }
}
