//! A room of which nothing could be read because no node is reached: the game it shows over why, until
//! its rows are read. A room that holds messages keeps showing them, and a refusal a node gave is said
//! in its own words.
use hurdle_view::Hurdles;
use view::methods::HostNetworkAway;
use view::prelude::*;

use crate::composer::Waiting;
use crate::threads_open::ListFit;
use crate::{Conversation, Pane, words};

pub(crate) struct Away {
    room: String,
    game: Entity<Hurdles>,
}

impl Conversation {
    /// The game a pane draws in place of its rows, where the room is away.
    pub(crate) fn game(&self, pane: Pane) -> Option<Entity<Hurdles>> {
        let away = self.away.as_ref().filter(|_| pane == Pane::Timeline)?;
        Some(away.game.clone())
    }

    /// Begins and ends the game by what the room's read says.
    pub(crate) fn settle_away(&mut self, cx: &mut Context<Self>) {
        let Some(room) = self.away_from() else {
            self.away = None;
            return;
        };
        if self.plays_in(&room) {
            return;
        }
        let chain = self.session.chain_id.clone();
        let game = cx.new(|cx| Hurdles::new(&chain, cx));
        self.away = Some(Away { room, game });
    }

    /// The room whose whole pane has nothing to show. A read asked again leaves a round as it stands,
    /// so it ends in the rows and never in their placeholders.
    fn away_from(&self) -> Option<String> {
        let room = self.room.as_ref()?;
        let away = match &room.messages {
            Loadable::Failed(refusal) => view::host::unreached(refusal),
            Loadable::Idle | Loadable::Loading(_) => self.plays_in(&room.id),
            Loadable::Ready(_) | Loadable::Reloading(..) => false,
        };
        (self.has_a_pane() && room.filter.is_none() && away).then(|| room.id.clone())
    }

    /// Whether the room is read in a pane of its own, and not in another's page.
    pub(crate) fn has_a_pane(&self) -> bool {
        !self.linear() && self.list_fit(Pane::Timeline) == ListFit::Fill
    }

    /// Whether `post` waits on this device for its network, to go out by itself once it is back.
    pub(crate) fn waits_for_the_network(&self, post: &Waiting) -> bool {
        self.network_away.is_some() && (post.is_held() || post.waits_to_leave())
    }

    pub(crate) fn says_what_it_waits_for(&self, post: &Waiting) -> Option<String> {
        let away = (self.network_away.as_ref()).filter(|_| self.waits_for_the_network(post))?;
        Some(words::waits_for(&self.session.chain_id, &away.title))
    }

    pub(crate) fn follow_the_network(&mut self, cx: &mut Context<Self>) {
        cx.follow::<HostNetworkAway>((), |chat, away, cx| {
            let away = away.ok().flatten();
            if chat.network_away != away {
                chat.network_away = away;
                chat.project(cx);
            }
        })
        .detach();
    }

    fn plays_in(&self, room: &str) -> bool {
        (self.away.as_ref()).is_some_and(|away| away.room == room)
    }
}
