//! One screen drawn at each stance: what it says stays, and a filled one stands whole on one ground.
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

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Stands {
    #[serde(skip)]
    surfaces: Surfaces,
}

impl View for Stands {
    const NAME: &'static str = "Stands";
}

impl Render for Stands {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<view::Theme>();
        let ladder = design::POINTER;
        let screens = [
            ("boxed", Stance::Boxed, CLOSED),
            ("filled", Stance::Filled, CLOSED),
            ("cards", Stance::Filled, OF_CARDS),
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
fn a_filled_screen_is_the_ground_of_the_card_at_its_root_and_its_bars_are_thinner() {
    let mut cx = TestAppContext::new();
    let _stands = cx.open::<Stands>();
    cx.run_until_parked();
    let ground = |key: &str| cx.style(key).background.is_some();
    assert_eq!(["boxed-spec", "filled-spec"].map(ground), [false, true]);
    assert_eq!(["boxed-closed", "filled-closed"].map(ground), [true, false]);
    let bar = |key: &str| {
        let bar = cx.style(&format!("{key}-people-fill-0")).size.height;
        view::testing::drawn_px(bar).expect("a bar's height")
    };
    assert!(bar("filled") < bar("boxed"));
    for said in ["Closed", "this week", "Ada"] {
        let times = cx.texts().iter().filter(|text| *text == said).count();
        assert_eq!(times, 2, "{said}, on both");
    }
}

#[test]
fn cards_within_a_filled_screen_stand_apart_on_its_one_ground() {
    let mut cx = TestAppContext::new();
    let _stands = cx.open::<Stands>();
    cx.run_until_parked();
    assert!(cx.style("cards-spec").background.is_some());
    for card in ["cards-opened", "cards-merged"] {
        assert!(cx.style(card).border_widths.left.is_some(), "{card}");
    }
}
