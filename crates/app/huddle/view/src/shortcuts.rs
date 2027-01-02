//! The shortcuts a huddle hears: a device's from anywhere in the room, a look at a shared screen while the
//! screen holds the keyboard. The keys that point at a screen and draw on it are no person's to move.
use view::Shortcut;

pub(crate) const SHORTCUTS: &[Shortcut] = &[MICROPHONE, TALK, CAMERA, ZOOM_IN, ZOOM_OUT, FIT];
pub(crate) const MICROPHONE: Shortcut =
    Shortcut::new("microphone", crate::sentences::microphone, &["m"]).while_not_typing();
pub(crate) const TALK: Shortcut = Shortcut::new(
    "talk",
    crate::sentences::hold_to_talk_while_muted,
    &["space"],
)
.while_not_typing();
pub(crate) const CAMERA: Shortcut =
    Shortcut::new("camera", crate::sentences::camera, &["v"]).while_not_typing();
pub(crate) const ZOOM_IN: Shortcut = Shortcut::new(
    "screen/zoom-in",
    crate::sentences::zoom_in_on_shared_screen,
    &["+", "="],
)
.while_not_typing();
pub(crate) const ZOOM_OUT: Shortcut =
    Shortcut::new("screen/zoom-out", crate::sentences::zoom_out, &["-"]).while_not_typing();
pub(crate) const FIT: Shortcut =
    Shortcut::new("screen/fit", crate::sentences::fit_screen, &["0"]).while_not_typing();
