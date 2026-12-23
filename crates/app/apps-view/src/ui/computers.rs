//! The network's own core in its pane: how many of the network's computers run the newest version, and
//! where it stands when there is nothing to press (README).
use view::Div;
use view::prelude::*;

use super::words::many;
use super::{On, group};
use crate::core_row::{self, Stands};

const NEWEST: &str = "This network runs the newest version.";
const UNBEGUN: &str = "This network runs the newest version, but its new rules have not begun yet. Until they do, it keeps the rules it has now.";
const MOVING: &str = "Each computer restarts into the new version by itself as it hears of it. The network pauses for a moment meanwhile.";
const ELSEWHERE: &str = "This network is from before it could tell what its computers run. Update it from a computer whose own node already runs the newest version.";

fn stands_words(stands: &Stands) -> Option<String> {
    let words = match stands {
        Stands::Newest => NEWEST,
        Stands::Unbegun => UNBEGUN,
        Stands::Moving => MOVING,
        Stands::Elsewhere => ELSEWHERE,
        Stands::Unread(why) => {
            let unread = "Whether this is the newest version could not be read";
            return Some(format!("{unread}: {why}"));
        }
        Stands::Waits => return None,
    };
    Some(words.to_owned())
}

pub fn section(on: On, app: &str) -> Option<Div> {
    let core = on.shelf.pack.core.as_ref();
    let core = core.filter(|_| app == core_row::ID)?;
    let words = stands_words(&core.stands).map(|words| design::quiet(words, on.theme));
    let count = core.on_it.map(|on_it| {
        let on_it = design::grouped(on_it);
        let of = many(core.computers as usize, "computer", "computers");
        design::fact(
            "On the newest version",
            format!("{on_it} of {of}"),
            on.ladder,
            on.theme,
        )
    });
    let has_nothing_to_say = words.is_none() && count.is_none();
    (!has_nothing_to_say).then(|| group().children(words).children(count))
}
