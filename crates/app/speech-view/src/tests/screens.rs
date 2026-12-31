//! The voice view's screens for the design canvas: a room ready to talk and a live call, on a
//! desktop and a phone.
use super::*;
use view::testing::{Screen, export_screens};

fn open(state: &str) -> TestAppContext {
    let mut cx = rigged();
    if state == "live" {
        live(&mut cx);
    }
    cx
}

const fn screen(name: &'static str, state: &'static str, touch: bool) -> Screen {
    let (width, height) = if touch { (390, 844) } else { (1100, 680) };
    Screen {
        name,
        state,
        width,
        height,
        touch,
    }
}

const SCREENS: [Screen; 4] = [
    screen("desktop-room", "room", false),
    screen("desktop-live", "live", false),
    screen("phone-room", "room", true),
    screen("phone-live", "live", true),
];

#[test]
fn export_voice_screens() {
    export_screens("voice-screens", &SCREENS, open);
}
