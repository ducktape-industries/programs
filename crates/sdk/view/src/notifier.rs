//! A program's NOTIFIER: the headless half of its view. The host runs one
//! per program per network, from the moment the network is connected,
//! whether or not a pane shows the view, and never per pane: what becomes a
//! notice, for whom, in what words, under what tag and link, and when it is
//! seen, is the program's to decide here, in its own crate. The host only
//! carries it (`notify.post`, `notify.seen`, `host.badge`).
//!
//! A notifier lives in its view's own module: `export_notifier!` beside
//! `export_view!` adds its two entries and its manifest to the view's one
//! build, with no element tree, no layout and no input of its own. It is
//! written as a view is, on the same
//! [`Context`]: `cx.follow::<Changes<P>>` for what it watches,
//! `cx.host().query(..)` and `cx.land(..)` for what it reads,
//! `store::get`/`store::set` for what it keeps, and `cx.host().notify::<NotifyPost>(..)`
//! for what it posts.
//!
//! ```
//! use view::prelude::*;
//! use view::{Notifier, testing::TestNotifier};
//!
//! /// Posts one notice per session it is handed.
//! struct Hello;
//! impl Notifier for Hello {
//!     const NAME: &'static str = "Hello";
//!     const CAPABILITIES: &'static [Capability] = &[Capability::Host, Capability::Notify];
//!     fn new(cx: &mut Context<Self>) -> Self {
//!         cx.follow::<HostSession>((), |_, session, cx| {
//!             if let Ok(session) = session {
//!                 cx.host().notify::<NotifyPost>(Notification {
//!                     title: format!("hello, {}", session.signer),
//!                     ..Notification::default()
//!                 });
//!             }
//!         })
//!         .detach();
//!         Hello
//!     }
//! }
//! # view::export_notifier!(Hello);
//!
//! let mut cx = TestNotifier::<Hello>::new();
//! let sessions = cx.host().stream::<HostSession>();
//! cx.start();
//! sessions.send(Session { signer: "0102".into(), ..Session::default() });
//! cx.run_until_parked();
//! assert_eq!(cx.host().requests::<NotifyPost>()[0].title, "hello, 0102");
//! ```
use crate::methods::{Capability, HostLocale};
use crate::wire::notifier::{Answer, Turn};
use crate::{App, Context, Entity, executor};

// A program's notifier: everything the host reads about it (the manifest
// `export_notifier!` writes: [`NAME`](Notifier::NAME),
// [`CAPABILITIES`](Notifier::CAPABILITIES))
// and how it starts ([`new`](Notifier::new)).
pub trait Notifier: 'static + Sized {
    /// The name its notices are logged under, as a view's tab is named:
    /// the view's own [`View::NAME`](crate::View::NAME), so the person
    /// reads one name for the program, in English, since a log is one for everyone.
    const NAME: &'static str;
    /// The `<capability>` halves of the method kinds it asks through, as a
    /// view's [`View::CAPABILITIES`](crate::View::CAPABILITIES). The host
    /// starts no notifier that declares `op`, `invite`, `clipboard`, `link`
    /// or `web`: what runs with no one looking opens nothing, and signs
    /// only what keeps the person's own devices together (`key.keep`).
    const CAPABILITIES: &'static [Capability] = &[];
    /// What it says, as a view's [`View::PACK`](crate::View::PACK): each sentence in the person's
    /// language (`host.locale`), and in English where the host tells none.
    const PACK: Option<&'static crate::sentence::Pack> = None;
    /// Starts it: its state, and every follower and read it keeps running.
    /// Called once per run; a new deployment, a reconnect or a relaunch
    /// starts a new one, which finds what it kept in its store.
    fn new(cx: &mut Context<Self>) -> Self;
}

pub(crate) struct NotifierDriver<N: Notifier> {
    pub(crate) app: App,
    pub(crate) entity: Entity<N>,
}

impl<N: Notifier> Drop for NotifierDriver<N> {
    fn drop(&mut self) {
        self.app.inner.alive.set(false);
        self.app.inner.tasks.borrow_mut().clear();
    }
}

impl<N: Notifier> NotifierDriver<N> {
    pub(crate) fn new() -> Self {
        let mut app = App::for_driver();
        let entity = Entity::reserve(&app);
        app.inner.pack.set(N::PACK);
        app.inner.asks_its_network.set(N::PACK.is_some());
        app.update(|app| {
            let mut cx = Context {
                app,
                entity: entity.clone(),
            };
            if N::PACK.is_some() {
                cx.follow::<HostLocale>((), |_: &mut N, languages, cx| {
                    if let Ok(languages) = languages {
                        cx.app.is_read_in(cx.entity.id, languages);
                    }
                })
                .detach();
            }
            let value = N::new(&mut cx);
            *entity.held.value.borrow_mut() = Some(value);
        });
        Self { app, entity }
    }

    pub(crate) fn tick(&mut self, answers: Vec<Answer>) -> Turn {
        self.app.inner.speech.borrow().speak();
        executor::begin_tick(&mut self.app.inner.tasks.borrow_mut());
        let mut busy = self.app.settle();
        for Answer { id, result, done } in answers {
            self.app.host().fulfill(id, result, done);
            busy |= self.app.settle();
        }
        self.app.asks_for_what_it_said();
        busy |= self.app.settle_once_every_answer_is_heard()
            || executor::ready(&self.app.inner.tasks.borrow());
        let host = self.app.host();
        Turn {
            requests: host.drain_outbox(),
            cancels: host.drain_cancels(),
            busy,
        }
    }
}

#[macro_export]
macro_rules! export_notifier {
    ($notifier:ty) => {
        const NOTIFIER_MANIFEST_LEN: usize =
            $crate::Manifested::of_notifier::<$notifier>().encoded_len();

        #[cfg_attr(
            target_arch = "wasm32",
            unsafe(link_section = "ducktape.notify.manifest")
        )]
        #[used]
        static NOTIFIER_MANIFEST: [u8; NOTIFIER_MANIFEST_LEN] =
            $crate::Manifested::of_notifier::<$notifier>().bytes();

        #[cfg(target_arch = "wasm32")]
        mod notifier_exports {
            use super::*;

            #[unsafe(export_name = "notify_init")]
            extern "C" fn notify_init() {
                $crate::exports::notifier_init::<$notifier>()
            }

            #[unsafe(export_name = "notify_tick")]
            extern "C" fn notify_tick(ptr: u32, len: u32) -> u64 {
                $crate::exports::notifier_tick::<$notifier>(ptr, len)
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;
    use crate::sentence::Pack;
    use crate::testing::TestNotifier;
    use crate::tests::speech;
    use crate::{Manifested, Notifier};

    struct Counter {
        seen: u64,
    }
    impl Notifier for Counter {
        const NAME: &'static str = "Counter";
        const CAPABILITIES: &'static [Capability] = &[Capability::Program, Capability::Notify];
        fn new(cx: &mut Context<Self>) -> Self {
            cx.follow::<Changes<crate::testing::Probe>>((), |counter, change, cx| {
                if let Ok(Some(change)) = change {
                    counter.seen += 1;
                    cx.host().notify::<NotifyPost>(Notification {
                        title: format!("block {}", change.height),
                        ..Notification::default()
                    });
                }
            })
            .detach();
            Self { seen: 0 }
        }
    }

    #[test]
    fn a_notifier_follows_what_it_names_and_posts_with_no_tree() {
        let mut cx = TestNotifier::<Counter>::new();
        let blocks = cx.host().stream::<Changes<crate::testing::Probe>>();
        let notices = cx.start();
        for height in [4, 5] {
            blocks.send(Some(Change {
                height,
                keys: Vec::new(),
            }));
        }
        cx.run_until_parked();
        let titles: Vec<String> = cx
            .host()
            .requests::<NotifyPost>()
            .into_iter()
            .map(|post| post.title)
            .collect();
        assert_eq!(titles, ["block 4", "block 5"]);
        notices.read(|counter| assert_eq!(counter.seen, 2));
        cx.stop();
        assert!(!blocks.subscribed());
    }

    struct Teller;
    impl Notifier for Teller {
        const NAME: &'static str = "Teller";
        const CAPABILITIES: &'static [Capability] = &[Capability::Host, Capability::Notify];
        const PACK: Option<&'static Pack> = Some(&speech::OURS);
        fn new(cx: &mut Context<Self>) -> Self {
            cx.follow::<HostSession>((), |_, session, cx| {
                if session.is_ok() {
                    cx.host().notify::<NotifyPost>(Notification {
                        title: speech::SEND.said().to_owned(),
                        ..Notification::default()
                    });
                }
            })
            .detach();
            Teller
        }
    }

    #[test]
    fn a_notifier_says_a_sentence_in_the_persons_language_and_one_its_network_put() {
        let mut cx = TestNotifier::<Teller>::new();
        let sessions = cx.host().stream::<HostSession>();
        let languages = cx.host().stream::<HostLocale>();
        cx.start();
        for read in ["en", "ko-KR", "ja-JP"] {
            let network = (read == "ja-JP").then(speech::Network::in_japanese);
            let _stands = network.map(|network| network.answers(&cx.host(), "ja"));
            languages.send(vec![read.to_owned()]);
            cx.run_until_parked();
            sessions.send(Session::default());
            cx.run_until_parked();
        }
        let told = cx.host().requests::<NotifyPost>();
        let titles: Vec<&str> = told.iter().map(|told| told.title.as_str()).collect();
        assert_eq!(titles, ["Send", "보내기", "送信"]);
    }

    struct Ring;
    impl Notifier for Ring {
        const NAME: &'static str = "Ring";
        const CAPABILITIES: &'static [Capability] = &[Capability::Host, Capability::Notify];
        fn new(cx: &mut Context<Self>) -> Self {
            cx.follow::<HostSession>((), |_, session, cx| {
                if session.is_ok() {
                    cx.host().notify::<NotifyPost>(ring());
                }
            })
            .detach();
            Ring
        }
    }

    fn ring() -> Notification {
        Notification {
            title: "alice is calling".into(),
            tag: "call/c-1".into(),
            link: "duck://local/huddle/call/c-1".into(),
            kind: NoticeKind::Call,
            until: 1_700_000_045,
            end_link: "duck://local/huddle/call/c-1/leave".into(),
            ..Notification::default()
        }
    }

    #[test]
    fn a_ring_reaches_the_host_with_its_kind_and_its_end() {
        let mut cx = TestNotifier::<Ring>::new();
        let sessions = cx.host().stream::<HostSession>();
        cx.start();
        sessions.send(Session::default());
        cx.run_until_parked();
        assert_eq!(cx.host().requests::<NotifyPost>(), [ring()]);
    }

    #[test]
    fn a_notifiers_manifest_reads_as_a_views() {
        const LEN: usize = Manifested::of_notifier::<Counter>().encoded_len();
        let bytes: [u8; LEN] = Manifested::of_notifier::<Counter>().bytes();
        let text = std::str::from_utf8(&bytes).unwrap();
        let manifest = crate::wire::manifest::Manifest::parse(text).unwrap();
        assert_eq!(manifest.name, "Counter");
        assert_eq!(
            manifest.capabilities,
            [Capability::Program, Capability::Notify]
        );
        assert!(manifest.targets.is_empty());
        assert_eq!(manifest.level(), crate::wire::WIRE_LEVEL);
        let after_root = (crate::wire::manifest::LINES.iter().rev())
            .take_while(|line| **line != "root")
            .count();
        let unsaid = "\n".repeat(after_root);
        assert!(
            text.ends_with(&format!("\nnone\n\n\n13\n{unsaid}")),
            "{text:?}"
        );
        assert!(crate::wire::manifest::creates(text).is_empty());
        assert!(crate::wire::manifest::takes(text).is_empty());
        assert!(!crate::wire::manifest::doorless(text));
        assert!(crate::wire::manifest::places(text).is_empty());
        assert_eq!(manifest.tint, crate::Tint::None);
        assert_eq!(manifest.width, None);
    }
}
