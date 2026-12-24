//! One screen drawn at each stance: what it says stays, and a bare one stands on its holder's ground.
use super::*;
use crate::{Setting, Stance};

const CLOSED: &str = r#"{"root":"closed","elements":{
    "closed":{"type":"Card","props":{"title":"Closed","description":"this week"},"children":["people"]},
    "people":{"type":"BarGraph","props":{"direction":"horizontal","data":[{"label":"Ada","value":9}]}}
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
        let stances = [("boxed", Stance::Boxed), ("bare", Stance::Bare)];
        let screens = stances.map(|(key, stance)| {
            let setting = Setting {
                stance,
                ..Setting::default()
            };
            (self.surfaces).draw_as(setting, key, CLOSED, &ladder, &theme, cx)
        });
        div().children(screens)
    }
}

#[test]
fn a_bare_card_has_no_ground_of_its_own_and_its_bars_are_thinner() {
    let mut cx = TestAppContext::new();
    let _stands = cx.open::<Stands>();
    cx.run_until_parked();
    let ground = |key: &str| cx.style(&format!("{key}-closed")).background.is_some();
    assert_eq!(["boxed", "bare"].map(ground), [true, false]);
    let bar = |key: &str| {
        let bar = cx.style(&format!("{key}-people-fill-0")).size.height;
        view::testing::drawn_px(bar).expect("a bar's height")
    };
    assert!(bar("bare") < bar("boxed"));
    for said in ["Closed", "this week", "Ada"] {
        let times = cx.texts().iter().filter(|text| *text == said).count();
        assert_eq!(times, 2, "{said}, on both");
    }
}
