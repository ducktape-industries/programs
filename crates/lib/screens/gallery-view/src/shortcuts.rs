//! The keys that look closer at a picture seen whole. A view that opens one lists them in its
//! `SHORTCUTS`.
use view::Shortcut;

const PICTURE: &str = "picture";

pub const ZOOM_IN: Shortcut = Shortcut::new(
    "picture/zoom-in",
    crate::sentences::zoom_in_on_picture,
    &["+"],
)
.while_not_typing()
.in_part(PICTURE);
pub const ZOOM_OUT: Shortcut =
    Shortcut::new("picture/zoom-out", crate::sentences::zoom_out, &["-"])
        .while_not_typing()
        .in_part(PICTURE);
pub const FIT: Shortcut = Shortcut::new("picture/fit", crate::sentences::fit_picture, &["0"])
    .while_not_typing()
    .in_part(PICTURE);
