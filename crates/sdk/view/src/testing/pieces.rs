//! What the app tells a view of the pieces it draws or plays itself: a device or a track, a page of its
//! browser engine, and the view it runs in an embed.
use super::{TestAppContext, authored_path, chain};
use crate::element::wire_id;
use crate::{ElementId, MediaState, SocketEvent, TrackState, WebState, wire};

impl TestAppContext {
    pub fn simulate_frame_ask(&mut self, name: &str, ask: Option<u64>, kind: &str, body: Vec<u8>) {
        let wire::Node::Embed {
            on_ask: Some(handler),
            ..
        } = self.node(name)
        else {
            panic!("{name:?} is no embed with an ask route");
        };
        let handler = *handler;
        self.simulate_event(wire::Event::FrameAsked {
            handler,
            ask,
            kind: kind.to_owned(),
            body,
        });
    }

    pub fn simulate_frame_stopped(&mut self, name: &str, fault: &str) {
        let wire::Node::Embed {
            on_stopped: Some(handler),
            ..
        } = self.node(name)
        else {
            panic!("{name:?} is no embed with a stopped route");
        };
        let handler = *handler;
        self.simulate_event(wire::Event::FrameStopped {
            handler,
            fault: fault.to_owned(),
        });
    }

    /// The camera, microphone or remote piece placed under `id` (the first
    /// in the tree, depth first) reports `state`, as the app tells it when
    /// its device starts, fails or goes, a recording moves, or its track
    /// does; told only when it changes what the host held. A `track` left
    /// [`TrackState::None`] keeps the one the host holds for the piece (a
    /// [`Relay`](super::Relay) moves it): a test tells a device's
    /// status without undoing the room's. A piece that publishes or plays a
    /// track never reports `None`.
    pub fn simulate_media_state(&mut self, id: impl Into<ElementId>, state: MediaState) {
        let id = wire_id(id.into());
        let chain = chain(self.root(), &mut |chain| {
            chain.last().unwrap().identity() == Some(&id)
        })
        .unwrap_or_default();
        assert!(
            matches!(
                chain.last(),
                Some(
                    wire::Node::Camera {
                        on_state: Some(_),
                        ..
                    } | wire::Node::Microphone {
                        on_state: Some(_),
                        ..
                    } | wire::Node::Remote {
                        on_state: Some(_),
                        ..
                    } | wire::Node::Screen {
                        on_state: Some(_),
                        ..
                    } | wire::Node::Video {
                        on_state: Some(_),
                        ..
                    } | wire::Node::Sound {
                        on_state: Some(_),
                        ..
                    } | wire::Node::Image { plays: Some(_), .. }
                )
            ),
            "{id:?} is no camera, microphone, screen, video, sound, picture that plays or remote piece with a state route"
        );
        let path = authored_path(&chain);
        self.host().media(&path, |held| {
            let track = match state.track {
                TrackState::None => std::mem::take(&mut held.track),
                told => told,
            };
            *held = MediaState { track, ..state };
        });
        self.run_until_parked();
    }

    pub fn simulate_level(&mut self, key: &str, loudest: f32, at_ms: u64) {
        let wire::Node::Microphone {
            on_level: Some(handler),
            ..
        } = self.node(key)
        else {
            panic!("{key:?} is no microphone piece that hears its level");
        };
        let handler = *handler;
        let level = loudest;
        self.simulate_event(wire::Event::Level {
            handler,
            level,
            at_ms,
        });
    }

    /// The page of the web piece `name` reports `state`, as the app tells
    /// it when the page moves (a link followed, a load done, a title set).
    pub fn simulate_web_state(&mut self, name: &str, state: WebState) {
        let wire::Node::Web {
            on_state: Some(handler),
            ..
        } = self.node(name)
        else {
            panic!("{name:?} is no web piece with a state route");
        };
        let handler = *handler;
        self.simulate_event(wire::Event::Web { handler, state });
    }

    pub fn simulate_web_socket(&mut self, name: &str, socket: u32, event: SocketEvent) {
        let wire::Node::Web {
            on_socket: Some(handler),
            ..
        } = self.node(name)
        else {
            panic!("{name:?} is no web piece with a socket route");
        };
        let handler = *handler;
        let at_micros = u64::try_from(self.input_clock().as_micros()).unwrap_or(u64::MAX);
        self.simulate_event(wire::Event::WebSocket {
            handler,
            socket,
            event,
            at_micros,
        });
    }
}
