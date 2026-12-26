//! Where a screen export writes its frames: `$SHOTS/<folder>` in a shot run, else the view's own
//! `*_SCREEN_EXPORT` (an absolute path, or `target/<folder>` of the workspace), else nowhere; and
//! the export itself, each screen light and dark with the manifest `dev/screens/png.sh` reads. With
//! nowhere to write every screen is still opened, so one that no longer opens fails its test.
use std::path::{Path, PathBuf};

use super::TestAppContext;

pub fn screens(var: &str, folder: &str) -> Option<PathBuf> {
    let out = match (std::env::var_os("SHOTS"), std::env::var_os(var)) {
        (Some(shots), _) => Path::new(&shots).join(folder),
        (None, Some(dir)) if Path::new(&dir).is_absolute() => PathBuf::from(dir),
        (None, Some(_)) => Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../target")
            .join(folder),
        (None, None) => return None,
    };
    std::fs::create_dir_all(&out).unwrap();
    Some(out)
}

/// One screen of an export: the state `open` builds, on a `width` by `height` device.
#[derive(Clone, Copy, Debug)]
pub struct Screen {
    pub name: &'static str,
    pub state: &'static str,
    pub width: u32,
    pub height: u32,
    pub touch: bool,
}

pub fn export_screens(
    var: &str,
    folder: &str,
    shown: &[Screen],
    open: impl Fn(&str) -> TestAppContext,
    json: impl Fn(&crate::wire::Frame) -> Vec<u8>,
) {
    let opened = |screen: &Screen| {
        let mut cx = open(screen.state);
        cx.simulate_touch(screen.touch);
        cx.simulate_resize(screen.width as f32, screen.height as f32);
        cx.run_until_parked();
        cx
    };
    let Some(out) = screens(var, folder) else {
        return shown.iter().for_each(|screen| drop(opened(screen)));
    };
    let mut manifest = Vec::new();
    for screen in shown {
        for dark in [false, true] {
            let mut cx = opened(screen);
            if dark {
                cx.set_global(crate::Theme::dark());
            }
            let theme = if dark { "dark" } else { "light" };
            let name = format!("{}-{theme}", screen.name);
            std::fs::write(out.join(format!("{name}.json")), json(&cx.whole_frame())).unwrap();
            manifest.push(format!(
                "  {{\"name\": \"{name}\", \"theme\": \"{theme}\", \"width\": {}, \"height\": {}, \"touch\": {}}}",
                screen.width, screen.height, screen.touch
            ));
        }
    }
    let manifest = format!("[\n{}\n]\n", manifest.join(",\n"));
    std::fs::write(out.join("manifest.json"), manifest).unwrap();
}
