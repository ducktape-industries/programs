//! Expo `app/(tabs)/explorer/[...rest].tsx`: a link whose path names no
//! page, over the root. Reads the note the link left (`Note::Unlinked`);
//! writes Back, which dismisses it.
use view::prelude::*;

use crate::{Cx, Note};

use super::Look;
use super::parts::gone;

pub(super) fn unlinked(note: &Note, cx: Cx, k: &Look) -> AnyElement {
    gone(
        "explorer-unlinked",
        say!(explorer),
        "link-2-off",
        say!(nothing_to_show),
        note,
        cx,
        k,
    )
}
