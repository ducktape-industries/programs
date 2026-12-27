//! The shortcuts a huddle hears: a device's from anywhere in the room, a look at a shared screen while the
//! screen holds the keyboard. The keys that point at a screen and draw on it are no person's to move.
use view::{Shortcut, Words};

pub(crate) const SHORTCUTS: &[Shortcut] = &[MICROPHONE, CAMERA, ZOOM_IN, ZOOM_OUT, FIT];
pub(crate) const MICROPHONE: Shortcut =
    Shortcut::new("microphone", Words::new("Microphone", "마이크"), &["m"]).while_not_typing();
pub(crate) const CAMERA: Shortcut =
    Shortcut::new("camera", Words::new("Camera", "카메라"), &["v"]).while_not_typing();
pub(crate) const ZOOM_IN: Shortcut = Shortcut::new(
    "screen/zoom-in",
    Words::new("Zoom in on a shared screen", "공유 화면 확대"),
    &["+", "="],
)
.while_not_typing();
pub(crate) const ZOOM_OUT: Shortcut = Shortcut::new(
    "screen/zoom-out",
    Words::new("Zoom out", "공유 화면 축소"),
    &["-"],
)
.while_not_typing();
pub(crate) const FIT: Shortcut = Shortcut::new(
    "screen/fit",
    Words::new("Fit the screen", "공유 화면 전체 보기"),
    &["0"],
)
.while_not_typing();
