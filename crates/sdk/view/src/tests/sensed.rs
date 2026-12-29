//! What a view hears the size of is as tall as what it stands over, or the app would tell it nothing.
use super::*;
use crate::sensor;

#[derive(Default, Serialize, Deserialize)]
struct Card<const PINNED: bool>;

impl<const PINNED: bool> View for Card<PINNED> {
    const NAME: &'static str = "Card";
}

impl<const PINNED: bool> Render for Card<PINNED> {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let over = || div().absolute().inset_0();
        let sized = sensor("size", div().size_full()).on_bounds(|_, _, _| {});
        let sized = match PINNED {
            true => sized.absolute().inset_0().into_any_element(),
            false => over().child(sized).into_any_element(),
        };
        let named = sensor("name", div().child("Release planning")).on_bounds(|_, _, _| {});
        div().relative().child(named).child(sized)
    }
}

#[test]
fn a_sensor_over_something_is_as_tall_as_it_by_a_size_of_its_own() {
    TestAppContext::new().open::<Card<true>>();
}

#[test]
#[should_panic(expected = "a height of its own")]
fn a_sensor_whose_box_alone_has_the_size_is_refused() {
    TestAppContext::new().open::<Card<false>>();
}
