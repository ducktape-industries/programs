//! The pane of a setting that another program keeps: that program's own screen, framed, so it is changed where the
//! program says how.
use view::Div;
use view::prelude::*;

use super::On;
use crate::setting::Setting;

const MOST_H: view::Rems = view::design::rem(720.);

pub fn sections(on: On, setting: Setting) -> Vec<Div> {
    let screen = setting.role().and_then(|role| on.view.link_to(role, &[]));
    let framed = |screen| {
        view::embed(format!("network-{}", setting.key()), screen)
            .body()
            .fits()
            .shares_layer()
            .w_full()
            .max_h(MOST_H)
    };
    screen
        .map(|screen| div().child(framed(screen)))
        .into_iter()
        .collect()
}
