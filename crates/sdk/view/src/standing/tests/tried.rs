//! What stands while a person has tried again what was refused: why nothing was read, and why a value
//! was read without a part of itself.
use super::*;
use crate::{ClickEvent, InteractiveElement, Loadable, Role, StatefulInteractiveElement};

/// How many teas there are, and how many cakes, read so that its value says why there is no count.
#[derive(Default, Serialize, Deserialize)]
struct Tried {
    #[serde(skip)]
    teas: Reread<u64>,
    #[serde(skip)]
    cakes: Reread<Result<u64, String>>,
    /// Whether milk is counted where the teas were.
    #[serde(skip)]
    is_of_milk: bool,
}

impl View for Tried {
    const NAME: &'static str = "Tried";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program, Capability::Host];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.read_teas(cx);
        self.read_cakes(cx);
    }
}

fn count(of: &str) -> ask::Count {
    ask::Count { of: of.to_owned() }
}

impl Tried {
    fn read_teas(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.teas,
            |view, reading| {
                let of = if view.is_of_milk { "milk" } else { "tea" };
                reading.host().query(count(of))
            },
            Self::read_teas,
        );
    }

    fn read_cakes(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.cakes,
            |_, reading| {
                let read = reading.host().query(count("cake"));
                async move { Ok(read.await.map_err(|refusal| refusal.message)) }
            },
            Self::read_cakes,
        );
    }
}

impl Render for Tried {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let why = |why: &str, is_tried: bool| match is_tried {
            true => format!("{why}, trying"),
            false => why.to_owned(),
        };
        let teas = match (self.teas.ready(), self.teas.unread()) {
            (Some(count), _) => count.to_string(),
            (None, Some(refusal)) => why(&refusal.message, self.teas.is_tried()),
            (None, None) => "…".to_owned(),
        };
        let cakes = match self.cakes.ready() {
            Some(Ok(count)) => count.to_string(),
            Some(Err(refusal)) => why(refusal, self.cakes.is_tried()),
            None => "…".to_owned(),
        };
        let tries_teas = cx.listener(|view: &mut Self, _: &ClickEvent, _, cx| view.read_teas(cx));
        let tries_cakes = cx.listener(|view: &mut Self, _: &ClickEvent, _, cx| {
            view.cakes.try_anew();
            view.read_cakes(cx);
        });
        let turns = cx.listener(|view: &mut Self, _: &ClickEvent, _, cx| {
            *view.teas = Loadable::Idle;
            view.is_of_milk = true;
            view.read_teas(cx);
        });
        let press = |id: &'static str, name: &'static str| {
            crate::div()
                .id(id)
                .role(Role::Button)
                .aria_label(name)
                .focusable()
        };
        crate::div()
            .child(press("milk", "Count milk").on_click(turns).child("Milk"))
            .child(press("teas", "Count teas").on_click(tries_teas).child(teas))
            .child(
                press("cakes", "Count cakes")
                    .on_click(tries_cakes)
                    .child(cakes),
            )
    }
}

#[test]
fn what_was_refused_stands_while_a_person_has_it_tried_again() {
    for (kind, pressed) in [("tea", "teas"), ("cake", "cakes")] {
        let counts = counts(&[("tea", 5), ("cake", 5)]);
        counts.refuse(Some(kind));
        let mut cx = counted(&counts);
        cx.open::<Tried>();
        cx.run_until_parked();
        let why = format!("no {kind} counted");
        assert!(cx.has_text(&why), "{:?}", cx.texts());
        for (refusing, lands) in [(Some(kind), why.as_str()), (None, "5")] {
            cx.host().never::<Query<Tally>>();
            cx.simulate_click(pressed);
            cx.run_until_parked();
            assert!(cx.has_text(&format!("{why}, trying")), "{:?}", cx.texts());
            counts.refuse(refusing);
            answers(&cx, &counts);
            cx.host().answer_held::<Query<Tally>>();
            cx.run_until_parked();
            let row = format!("{:?}", cx.node(pressed));
            assert!(row.contains(&format!("{lands:?}")), "{row}");
        }
    }
}

#[test]
fn a_slot_emptied_for_something_else_forgets_what_was_tried() {
    let counts = counts(&[("tea", 5), ("cake", 5), ("milk", 8)]);
    counts.refuse(Some("tea"));
    let mut cx = counted(&counts);
    cx.open::<Tried>();
    cx.run_until_parked();
    cx.host().never::<Query<Tally>>();
    cx.simulate_click("teas");
    cx.run_until_parked();
    assert!(cx.has_text("no tea counted, trying"), "{:?}", cx.texts());
    cx.simulate_click("milk");
    cx.run_until_parked();
    let row = format!("{:?}", cx.node("teas"));
    assert!(row.contains(&format!("{:?}", "…")), "{row}");
    answers(&cx, &counts);
    cx.host().answer_held::<Query<Tally>>();
    cx.run_until_parked();
    let row = format!("{:?}", cx.node("teas"));
    assert!(row.contains(&format!("{:?}", "8")), "{row}");
}
