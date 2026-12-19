//! A motion a view declares crosses as the wire's, its poses' looks as entries of the style table.
use super::*;
use crate::methods::Capability;
use crate::prelude::*;
use crate::testing::TestAppContext;
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
struct Arrives;
impl View for Arrives {
    const NAME: &'static str = "Arrives";
    const CAPABILITIES: &'static [Capability] = &[];
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self
    }
}
impl Render for Arrives {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().id("card").motion(design::appears())
    }
}

#[test]
fn a_declared_motion_crosses_with_its_poses_in_the_style_table() {
    let mut cx = TestAppContext::new();
    cx.open::<Arrives>();
    let motion = cx
        .interactivity("card")
        .motion
        .clone()
        .expect("the card says how it moves");
    let enter = motion.enter.expect("it enters");
    let from = enter.pose.style.expect("from a look of its own");
    assert_eq!(cx.styles()[from].opacity, Some(0.));
    assert_eq!(enter.timing, design::ARRIVE);
    let exit = motion.exit.expect("it leaves");
    assert_eq!(exit.timing, design::LEAVE);
}

#[test]
fn a_node_that_declares_no_motion_carries_none() {
    let motion = Motion::default();
    assert!(motion.enter.is_none() && motion.exit.is_none() && motion.change.is_none());
}
