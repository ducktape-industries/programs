//! Every state of the view as a picture, on a computer and on a phone, light and dark. A state that is
//! added to the view is added here. `tools/screens.py tally-view` draws them.
use view::testing::export_states;

use super::*;

#[test]
fn screens() {
    let states = [
        "list",
        "many",
        "thing",
        "longest",
        "add",
        "remove",
        "refused-act",
        "empty",
        "reading",
        "refused",
    ];
    export_states("tally-view", &states, open);
}

fn open(state: &str) -> TestAppContext {
    match state {
        "list" => holding(things()),
        "many" => holding(many()),
        "longest" => {
            let mut cx = holding(many());
            press(&mut cx, "thing-1");
            cx
        }
        "empty" => holding(Vec::new()),
        "reading" => {
            let mut cx = TestAppContext::new();
            cx.host().never::<Query<Contract>>();
            opens(&mut cx);
            cx
        }
        "refused" => {
            let mut cx = TestAppContext::new();
            cx.host()
                .refuse::<Query<Contract>>("unavailable", "the node is away");
            opens(&mut cx);
            cx
        }
        "add" => {
            let mut cx = holding(things());
            press(&mut cx, "tally-add");
            cx.simulate_input("form-name", "Plants watered");
            cx
        }
        of_one => {
            let mut cx = holding(things());
            press(&mut cx, "thing-2");
            match of_one {
                "thing" => {}
                "remove" => press(&mut cx, "thing-remove"),
                "refused-act" => {
                    cx.host()
                        .refuse::<Submit<Contract>>("unavailable", "the node is away");
                    press(&mut cx, "thing-add-one");
                }
                other => panic!("no screen {other}"),
            }
            cx
        }
    }
}

/// More than a window holds, with the longest name and the longest amount somebody could write.
fn many() -> Vec<Thing> {
    let long = "Letters answered on the day they came, by any of us, those by hand twice";
    let note = "All of the second floor, and the kitchen on Mondays.";
    let more = (2..=40).map(|id| a_thing(id, "Plants watered", note, 1_204_318 / id));
    let first = a_thing(1, long, note, 1_204_318);
    std::iter::once(first).chain(more).collect()
}
