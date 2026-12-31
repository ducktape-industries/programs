//! A view's screens for somebody to look at: a test keeps each as the frame the host would take, and
//! `ducktape-screens` draws them as the app does. They are kept under `$SHOTS/<folder>`, where
//! `tools/screens.py` points it. With no `SHOTS` every screen is still opened, so one that no longer
//! opens fails its test.
use super::TestAppContext;
use std::path::{Path, PathBuf};

const COMPUTER: (u32, u32) = (1100, 680);
const PHONE: (u32, u32) = (390, 844);

/// One screen of an export: the state `open` builds, on a `width` by `height` device.
#[derive(Clone, Copy, Debug)]
pub struct Screen {
    pub name: &'static str,
    pub state: &'static str,
    pub width: u32,
    pub height: u32,
    pub touch: bool,
}

impl Screen {
    pub const fn computer(name: &'static str, state: &'static str) -> Self {
        Self::sized(name, state, COMPUTER, false)
    }

    pub const fn phone(name: &'static str, state: &'static str) -> Self {
        Self::sized(name, state, PHONE, true)
    }

    const fn sized(
        name: &'static str,
        state: &'static str,
        (width, height): (u32, u32),
        touch: bool,
    ) -> Self {
        Self {
            name,
            state,
            width,
            height,
            touch,
        }
    }
}

/// The frames kept in one folder and the `manifest.json` that names them.
pub struct Shots {
    out: PathBuf,
    kept: Vec<String>,
}

impl Shots {
    /// `None` where nobody asked for pictures.
    pub fn of(folder: &str) -> Option<Self> {
        let out = Path::new(&std::env::var_os("SHOTS")?).join(folder);
        std::fs::create_dir_all(&out).unwrap();
        Some(Self {
            out,
            kept: Vec::new(),
        })
    }

    /// Keeps what `cx` draws now, in the theme and on the device it draws for.
    pub fn keep(&mut self, name: &str, cx: &mut TestAppContext) {
        let frame = crate::wire::encode(&cx.whole_frame());
        std::fs::write(self.out.join(format!("{name}.frame")), frame).unwrap();
        let theme = if cx.app_mut().global::<crate::Theme>().dark {
            "dark"
        } else {
            "light"
        };
        let (width, height) = cx.viewport();
        self.kept.push(format!(
            "  {{\"name\": \"{name}\", \"theme\": \"{theme}\", \"width\": {width}, \"height\": {height}, \"touch\": {}}}",
            cx.draws_for_a_finger()
        ));
        let manifest = format!("[\n{}\n]\n", self.kept.join(",\n"));
        std::fs::write(self.out.join("manifest.json"), manifest).unwrap();
    }

    fn keep_in_both_themes(
        shots: &mut Option<Self>,
        name: &str,
        opened: impl Fn() -> TestAppContext,
    ) {
        let Some(shots) = shots else {
            drop(opened());
            return;
        };
        shots.keep(&format!("{name}-light"), &mut opened());
        let mut dark = opened();
        dark.set_global(crate::Theme::dark());
        shots.keep(&format!("{name}-dark"), &mut dark);
    }
}

fn opened(screen: &Screen, open: impl Fn(&str) -> TestAppContext) -> TestAppContext {
    let mut cx = open(screen.state);
    cx.simulate_touch(screen.touch);
    cx.simulate_resize(screen.width as f32, screen.height as f32);
    cx.run_until_parked();
    cx
}

/// Keeps each of `shown` light and dark, as `open` makes its state.
pub fn export_screens(folder: &str, shown: &[Screen], open: impl Fn(&str) -> TestAppContext) {
    let mut shots = Shots::of(folder);
    for screen in shown {
        Shots::keep_in_both_themes(&mut shots, screen.name, || opened(screen, &open));
    }
}

/// Keeps every state of a view on a computer and on a phone, each light and dark.
pub fn export_states(folder: &str, states: &[&'static str], open: impl Fn(&str) -> TestAppContext) {
    let mut shots = Shots::of(folder);
    for (device, on) in [
        ("computer", Screen::computer as fn(_, _) -> _),
        ("phone", Screen::phone),
    ] {
        for state in states {
            let name = format!("{state}-{device}");
            let screen: Screen = on(state, state);
            Shots::keep_in_both_themes(&mut shots, &name, || opened(&screen, &open));
        }
    }
}
