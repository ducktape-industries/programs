//! The `voice-agents` trait: which program an agent speaks by in a call. Nothing is asked by it: what stands here is what
//! the screen of a call and that program's screen say to each other as an agent comes into the call by voice, which is the
//! room that is lent, by the route the agent's screen opens at, the words it writes down there, and why it left.
use serde::{Deserialize, Serialize};

pub mod words;

/// Said to the screen that frames the agent's, with the reason, before the agent lets the room go.
pub const VOICE_LEFT: &str = "huddle.voice.left";

const LENT: &str = "huddle";

/// The track that carries what the agent of `account` heard and said, as `words::Fragment`s.
pub fn words_track(account: u64) -> String {
    format!("words/{account}")
}

program::seat!("voice-agents");

/// The call whose room is lent and the thread it is held in, as the route the voice opens at.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lent {
    pub call: String,
    pub channel: String,
    pub thread: Option<u64>,
}

impl Lent {
    pub fn route(&self) -> Vec<String> {
        let mut route = vec![LENT.to_owned(), self.call.clone(), self.channel.clone()];
        route.extend(self.thread.map(|thread| thread.to_string()));
        route
    }

    pub fn read(route: &str) -> Option<Lent> {
        let mut parts = route.split('/').filter(|part| !part.is_empty());
        if parts.next() != Some(LENT) {
            return None;
        }
        Some(Lent {
            call: parts.next()?.to_owned(),
            channel: parts.next()?.to_owned(),
            thread: parts.next().and_then(|thread| thread.parse().ok()),
        })
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use std::path::Path;

    use program::within::{Within, record};

    use super::*;

    #[test]
    fn each_version_grows_only_at_its_end_and_the_newest_is_the_trait() {
        let versions = Path::new(env!("CARGO_MANIFEST_DIR")).join("versions");
        pack::records::hold(Op::records(), &record::<Op>(), &versions);
    }

    #[test]
    fn a_lent_room_reads_back_from_its_route_whatever_a_later_huddle_adds() {
        for thread in [None, Some(40)] {
            let lent = Lent {
                call: "call-1".into(),
                channel: "team".into(),
                thread,
            };
            let route = lent.route().join("/");
            assert_eq!(Lent::read(&route), Some(lent.clone()));
            assert_eq!(Lent::read(&format!("{route}/lang=ko")), Some(lent));
        }
        assert_eq!(Lent::read("huddle/call-1"), None);
        assert_eq!(Lent::read("dm-7-18"), None);
    }
}
