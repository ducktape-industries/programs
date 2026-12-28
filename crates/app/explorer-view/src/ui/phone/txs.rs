//! Expo `app/(tabs)/explorer/txs/[name].tsx` (mobile dev 266633c): one
//! program's transactions in the window, over the root; the program as the
//! title, "Transactions" under it. Reads the window; writes the route (a
//! row).
use view::prelude::*;

use crate::{Cx, Explorer};

use super::parts::over;
use super::{Look, pages};

pub(super) fn transactions(view: &Explorer, program: &str, cx: Cx, k: &Look) -> AnyElement {
    let list = pages::chain_gate(view, cx, k)
        .unwrap_or_else(|| pages::transactions(view, Some(program), cx, k));
    over(
        "explorer-program-transactions",
        abi::shown_name(program).to_owned(),
        view,
        cx,
        k,
    )
    .caption(say!(transactions))
    .child(list)
    .into_any_element()
}
