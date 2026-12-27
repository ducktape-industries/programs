//! Phaser is a projection, not a second movement engine. No page coordinates,
//! timestamps, account ids, collision decisions or links are accepted here.
use crate::{Town, navigation::Talk, village::Key, village_ui::Resident};
use serde::{Deserialize, Serialize};
use town_contract::Facing;
use view::prelude::*;
use view::{Keystroke, Shortcut, Words};

pub(crate) const SHORTCUTS: &[Shortcut] =
    &[HEARD[0].1, HEARD[1].1, HEARD[2].1, HEARD[3].1, HEARD[4].1];
const HEARD: [(&str, Shortcut); 5] = [
    (
        "up",
        walk("walk/up", Words::new("Walk up", "위로 걷기"), &["w", "up"]),
    ),
    (
        "left",
        walk(
            "walk/left",
            Words::new("Walk left", "왼쪽으로 걷기"),
            &["a", "left"],
        ),
    ),
    (
        "down",
        walk(
            "walk/down",
            Words::new("Walk down", "아래로 걷기"),
            &["s", "down"],
        ),
    ),
    (
        "right",
        walk(
            "walk/right",
            Words::new("Walk right", "오른쪽으로 걷기"),
            &["d", "right"],
        ),
    ),
    (
        "talk",
        walk(
            "talk",
            Words::new("Talk to the agent here", "앞의 에이전트와 이야기하기"),
            &["e"],
        ),
    ),
];

const fn walk(id: &'static str, name: Words, keys: &'static [&'static str]) -> Shortcut {
    Shortcut::new(id, name, keys).while_not_typing()
}

pub(crate) const SOCKET: &str = "wss://town.ducktape.invalid/presentation/v1";
// Before wire 26 a socket event decodes with Some(0), not a usable input clock.
const SOCKET_CLOCK_LEVEL: u32 = 26;

#[derive(Default)]
pub(crate) struct Bridge {
    host_level: Option<u32>,
    handle: WebHandle,
    page_url: String,
    socket: Option<u32>,
    ready: bool,
    sent: String,
    menu: Vec<(String, Talk)>,
    /// The resident the menu was made for; a choice goes to it alone.
    menu_key: Option<Key>,
    menu_scope: String,
    menu_generation: u64,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Input {
    Ready {
        version: u8,
    },
    Key {
        scope: String,
        key: String,
        down: bool,
        repeated: bool,
    },
    Blur {
        scope: String,
    },
    Talk {
        scope: String,
        action: String,
    },
    Dismiss {
        scope: String,
    },
    Retry {
        scope: String,
    },
}
fn parse(text: &str) -> Option<Input> {
    (text.len() <= 2048)
        .then(|| serde_json::from_str(text).ok())
        .flatten()
}
fn walk_key(key: &str) -> bool {
    matches!(key, "up" | "down" | "left" | "right")
}

#[derive(Serialize)]
struct Actor {
    id: String,
    x: f32,
    y: f32,
    facing: &'static str,
    frame: u8,
    moving: bool,
}
#[derive(Serialize)]
struct Figure {
    id: String,
    x: i32,
    y: i32,
    name: String,
}
#[derive(Serialize)]
struct Choice {
    id: String,
    label: String,
}
#[derive(Serialize)]
struct Dialogue {
    name: String,
    text: String,
    choices: Vec<Choice>,
}
#[derive(Serialize)]
struct Heard {
    does: &'static str,
    keys: Vec<Press>,
}
#[derive(Serialize)]
struct Press {
    key: String,
    ctrl: bool,
    alt: bool,
    shift: bool,
    meta: bool,
    said: String,
}
impl Press {
    fn of(pressed: Keystroke, cx: &App) -> Self {
        Self {
            said: cx.key_said(&pressed),
            key: pressed.key,
            ctrl: pressed.modifiers.control,
            alt: pressed.modifiers.alt,
            shift: pressed.modifiers.shift,
            meta: pressed.modifiers.platform,
        }
    }
}
#[derive(Serialize)]
struct Scene {
    kind: &'static str,
    version: u8,
    scope: String,
    ready: bool,
    status: String,
    touch: bool,
    retry: bool,
    me: Option<String>,
    world: [u32; 2],
    players: Vec<Actor>,
    residents: Vec<Figure>,
    dialogue: Option<Dialogue>,
    keys: Vec<Heard>,
}

impl Town {
    pub(crate) fn check_phaser_host(&mut self, cx: &mut Context<Self>) {
        let answer = cx.host().ask::<HostMethods>(());
        cx.hear(answer, |this, host, cx| {
            this.runtime.phaser.host_level = Some(host.map_or(0, |host| host.level));
            cx.notify();
        })
        .detach();
    }
    fn phaser_scope(&self) -> String {
        format!(
            "{}:{}:{}:{}",
            self.runtime.turn,
            self.runtime.visible,
            self.runtime.stay.failed,
            self.runtime.session.connected
        )
    }
    fn phaser_ready(&self) -> bool {
        self.runtime
            .phaser
            .host_level
            .is_some_and(|level| level >= SOCKET_CLOCK_LEVEL)
            && self.runtime.visible
            && !self.runtime.stay.failed
            && self.runtime.session.connected
            && self
                .runtime
                .stay
                .controller
                .as_ref()
                .is_some_and(|c| c.ready())
    }
    pub(crate) fn status_line(&self) -> String {
        match self.runtime.phaser.host_level {
            None => "Checking Town host support…".into(),
            Some(level) if level < SOCKET_CLOCK_LEVEL => {
                "Update the app to use Town controls (host wire 26 required).".into()
            }
            Some(_) if self.runtime.stay.village.unread() => {
                "The village's agents could not be read.".into()
            }
            Some(_) => self.runtime.status.clone(),
        }
    }

    fn painted(&self) -> impl Iterator<Item = &Resident> {
        let residents = self.runtime.stay.residents.iter();
        residents.filter(move |resident| !self.resident_is_walking(&resident.key))
    }

    // Proximity picks who answers, never roster order or a name.
    fn answering(&self) -> Option<&Resident> {
        let near = self.runtime.stay.proximity.selected();
        let near = near.filter(|_| self.phaser_ready())?;
        self.painted().find(|resident| resident.key == *near)
    }

    // Makes the menu the dialogue shows anew once who answers, what they offer or the turn moved.
    pub(crate) fn offer(&mut self) {
        let scope = self.phaser_scope();
        let answering = self.answering();
        let menu = answering.map(|resident| self.actions(resident));
        let menu = menu.unwrap_or_default();
        let menu_key = answering.map(|resident| resident.key.clone());
        let bridge = &mut self.runtime.phaser;
        let stands =
            bridge.menu_scope == scope && bridge.menu == menu && bridge.menu_key == menu_key;
        if stands {
            return;
        }
        let made = bridge.menu_generation.checked_add(1);
        bridge.menu_generation = made.expect("menu generation exhausted");
        bridge.menu_scope = scope;
        bridge.menu = menu;
        bridge.menu_key = menu_key;
    }

    // Opens the page where it is held, and tells an open one the scene once it reads otherwise.
    pub(crate) fn present(&mut self, cx: &App) {
        let url = (self.runtime.stay.page).url(&self.runtime.session.chain_id);
        let bridge = &mut self.runtime.phaser;
        if let Ok(url) = url
            && bridge.page_url != url
        {
            if let Some(socket) = bridge.socket.take() {
                bridge.handle.close(socket);
            }
            bridge.ready = false;
            bridge.sent.clear();
            bridge.handle.load(url.clone());
            bridge.page_url = url;
        }
        let Some(socket) = bridge.socket.filter(|_| bridge.ready) else {
            return;
        };
        let text = serde_json::to_string(&self.phaser_scene(cx)).expect("finite model positions");
        let bridge = &mut self.runtime.phaser;
        if text != bridge.sent {
            bridge.handle.send(socket, text.clone());
            bridge.sent = text;
        }
    }

    fn phaser_scene(&self, cx: &App) -> Scene {
        let residents = self.painted().map(|r| Figure {
            id: match &r.key {
                Key::Agent(a) => a.to_string(),
            },
            x: r.feet.x,
            y: r.feet.y,
            name: r.name.clone(),
        });
        let bridge = &self.runtime.phaser;
        let dialogue = self.answering().map(|r| {
            let Key::Agent(account) = &r.key;
            let choices = bridge.menu.iter().enumerate();
            Dialogue {
                name: r.name.clone(),
                // Owner-authored text only; this is never presented as a live reply.
                text: self
                    .greeting(*account)
                    .unwrap_or_else(|| format!("Open your conversation with {}.", r.name)),
                choices: choices
                    .map(|(i, (label, _))| Choice {
                        id: format!("{}:{i}", bridge.menu_generation),
                        label: label.clone(),
                    })
                    .collect(),
            }
        });
        let heard = HEARD.iter().map(|(does, shortcut)| Heard {
            does,
            keys: (shortcut.keys(cx).into_iter())
                .map(|key| Press::of(key, cx))
                .collect(),
        });
        Scene {
            kind: "scene",
            version: 1,
            scope: self.phaser_scope(),
            ready: self.phaser_ready(),
            touch: self.runtime.touch,
            retry: self.runtime.stay.failed
                && self
                    .runtime
                    .phaser
                    .host_level
                    .is_some_and(|level| level >= SOCKET_CLOCK_LEVEL),
            status: self.status_line(),
            me: self.runtime.session.account.map(|id| id.to_string()),
            world: [1920, 1280],
            players: self
                .runtime
                .stay
                .poses
                .iter()
                .filter(|(_, p)| p.present)
                .map(|(id, p)| Actor {
                    id: id.to_string(),
                    x: crate::pixels(p.position.x),
                    y: crate::pixels(p.position.y),
                    facing: match p.facing {
                        Facing::Down => "down",
                        Facing::Left => "left",
                        Facing::Right => "right",
                        Facing::Up => "up",
                    },
                    frame: p.frame,
                    moving: p.moving,
                })
                .collect(),
            residents: residents.collect(),
            dialogue,
            keys: heard.collect(),
        }
    }
    fn phaser_socket(&mut self, message: &PageSocket, window: &mut Window, cx: &mut Context<Self>) {
        match &message.event {
            SocketEvent::Opened { url } => {
                if url != SOCKET {
                    self.runtime.phaser.handle.close(message.socket);
                } else {
                    self.stop_for_control(window, cx);
                    if let Some(old) = self.runtime.phaser.socket.replace(message.socket) {
                        self.runtime.phaser.handle.close(old);
                    }
                    self.runtime.phaser.ready = false;
                    self.runtime.phaser.sent.clear();
                    self.runtime.phaser.handle.accept(message.socket);
                }
                cx.notify();
            }
            SocketEvent::Closed if self.runtime.phaser.socket == Some(message.socket) => {
                self.runtime.phaser.socket = None;
                self.runtime.phaser.ready = false;
                self.runtime.phaser.sent.clear();
                self.stop_for_control(window, cx);
                cx.notify();
            }
            SocketEvent::Text(text) if self.runtime.phaser.socket == Some(message.socket) => {
                let Some(input) = parse(text) else {
                    self.runtime.phaser.handle.close(message.socket);
                    self.runtime.phaser.socket = None;
                    self.runtime.phaser.ready = false;
                    self.stop_for_control(window, cx);
                    cx.notify();
                    return;
                };
                self.phaser_input(input, window, cx);
            }
            _ => {}
        }
    }
    fn phaser_input(&mut self, input: Input, window: &mut Window, cx: &mut Context<Self>) {
        if let Input::Ready { version } = input {
            if version != 1 {
                self.stop_for_control(window, cx);
                if let Some(socket) = self.runtime.phaser.socket.take() {
                    self.runtime.phaser.handle.close(socket);
                }
            }
            self.runtime.phaser.ready = version == 1;
            self.runtime.phaser.sent.clear();
            cx.notify();
            return;
        }
        if !self.runtime.phaser.ready {
            return;
        }
        let scope = match &input {
            Input::Key { scope, .. }
            | Input::Blur { scope }
            | Input::Talk { scope, .. }
            | Input::Dismiss { scope }
            | Input::Retry { scope } => scope,
            Input::Ready { .. } => unreachable!(),
        };
        if scope != &self.phaser_scope() {
            return;
        }
        match input {
            Input::Blur { .. } => {
                self.stop_for_control(window, cx);
            }
            Input::Retry { .. } if self.runtime.stay.failed => {
                self.retry(cx);
            }
            Input::Key {
                key,
                down,
                repeated,
                ..
            } if walk_key(&key) && self.phaser_ready() => {
                // Host monotonic event time only. An untimestamped socket event
                // must not invent a client clock or restart stale extrapolation.
                let Some(at) = window.event_at() else {
                    self.stop_for_control(window, cx);
                    self.fail("This host cannot timestamp Town controls yet.".into(), cx);
                    return;
                };
                let at = (at.as_micros().min(u64::MAX as u128) as u64).max(self.runtime.last_at);
                self.runtime.last_at = at;
                let result = self.runtime.stay.controller.as_mut().map(|c| {
                    if down {
                        c.press(&key, repeated, at)
                    } else {
                        c.release(&key, at)
                    }
                });
                self.input_result(result, at, window, cx);
            }
            Input::Talk { action, .. } if self.phaser_ready() => {
                let bridge = &self.runtime.phaser;
                let chosen = bridge
                    .menu
                    .iter()
                    .enumerate()
                    .find(|(i, _)| action == format!("{}:{i}", bridge.menu_generation))
                    .map(|(_, (_, action))| action.clone())
                    .zip(bridge.menu_key.clone());
                if let Some((action, key)) = chosen {
                    // talk_to revalidates current scope, proximity and exact
                    // roster action, STOPs, then visits its link.
                    self.talk_to(&key, &action, window, cx);
                }
            }
            Input::Dismiss { .. } => {
                self.runtime.stay.proximity.dismiss();
                cx.notify();
            }
            _ => {}
        }
    }
    fn away(&self, why: String, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        if !self.may_hold_page_again() {
            let away = div().id("town-away").size_full().child(why);
            return design::announced(away).into_any_element();
        }
        let again = cx.listener(|town: &mut Town, _: &ClickEvent, _, cx| {
            town.hold_page(cx);
            cx.notify();
        });
        let theme = cx.global::<Theme>();
        design::refused("town-page", why, &window.ladder(), theme, again).into_any_element()
    }
    pub(crate) fn render_phaser(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let url = match self.runtime.stay.page.url(&self.runtime.session.chain_id) {
            Ok(url) => url,
            Err(why) => return self.away(why, window, cx),
        };
        web("town-phaser", url)
            .track(&self.runtime.phaser.handle)
            .serves(
                [SOCKET],
                cx.listener(|this, socket: &PageSocket, window, cx| {
                    this.phaser_socket(socket, window, cx);
                }),
            )
            .size_full()
            .into_any_element()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tests::{player, prepare_host, reset, session};
    use std::time::Duration;
    use view::testing::TestAppContext;

    pub(crate) fn joined(level: u32) -> (TestAppContext, Entity<Town>) {
        let mut cx = TestAppContext::new();
        prepare_host(&cx.host());
        cx.host().handle::<HostMethods>(move |_| {
            Ok(Hosted {
                level,
                kinds: Vec::new(),
            })
        });
        let town = cx.open::<Town>();
        cx.host().stream::<HostSession>().send(session(98));
        cx.host().stream::<HostVisible>().send(true);
        cx.run_until_parked();
        cx.host()
            .stream::<SessionWatch>()
            .send(reset(vec![player(98)], 0, 0));
        cx.run_until_parked();
        cx.simulate_web_socket("town-phaser", 7, SocketEvent::Opened { url: SOCKET.into() });
        page(&mut cx, serde_json::json!({"kind":"ready", "version":1}), 0);
        (cx, town)
    }

    fn page(cx: &mut TestAppContext, input: serde_json::Value, at: u64) {
        cx.set_input_clock(Duration::from_micros(at));
        cx.simulate_web_socket("town-phaser", 7, SocketEvent::Text(input.to_string()));
        cx.run_until_parked();
    }

    #[test]
    fn proximity_not_roster_order_picks_who_answers_and_a_stale_choice_dies() {
        let (mut cx, town) = joined(26);
        crate::tests::residents_at(&mut cx, &town, &[(21, 960, 900), (42, 960, 700)]);
        cx.update(&town, |town, _, cx| {
            let scene = town.phaser_scene(cx);
            let ids: Vec<_> = scene.residents.iter().map(|r| r.id.as_str()).collect();
            assert_eq!(ids, ["21", "42"], "every resident is painted");
            assert_eq!(scene.dialogue.unwrap().name, "agent · #42");
        });
        let scope = town.read(Town::phaser_scope);
        let stale = town.read(|town| format!("{}:0", town.runtime.phaser.menu_generation));
        crate::tests::residents_at(&mut cx, &town, &[(21, 960, 700), (42, 960, 900)]);
        page(
            &mut cx,
            serde_json::json!({"kind":"talk", "scope":scope, "action":stale}),
            8_000,
        );
        assert!(
            cx.host().visited(LinkPlace::Here).is_empty(),
            "a choice made for 42 cannot open 21"
        );
        let action = town.read(|town| format!("{}:0", town.runtime.phaser.menu_generation));
        page(
            &mut cx,
            serde_json::json!({"kind":"talk", "scope":scope, "action":action}),
            9_000,
        );
        assert_eq!(
            cx.host().visited(LinkPlace::Here),
            vec!["duck://duckpond-725bcad1/@ducktape-industries/chat/dm-21-98".to_owned()]
        );
    }

    #[test]
    fn page_choice_opens_own_conversation_only_while_current() {
        let (mut cx, town) = joined(26);
        crate::tests::residents_at(&mut cx, &town, &[(17, 960, 700)]);
        assert!(
            cx.host().visited(LinkPlace::Here).is_empty(),
            "approach is not navigation"
        );
        let scope = town.read(Town::phaser_scope);
        let action = town.read(|town| format!("{}:0", town.runtime.phaser.menu_generation));
        page(
            &mut cx,
            serde_json::json!({"kind":"key", "scope":scope, "key":"right", "down":true, "repeated":false}),
            8_000,
        );
        page(
            &mut cx,
            serde_json::json!({"kind":"talk", "scope":scope, "action":action}),
            28_000,
        );
        let links = cx.host().visited(LinkPlace::Here);
        assert_eq!(
            links,
            vec!["duck://duckpond-725bcad1/@ducktape-industries/chat/dm-17-98".to_owned()]
        );
        let sends = cx.host().requests::<SessionSendInput>();
        assert_eq!(
            town::decode_intent(&sends.last().unwrap().body),
            Ok(town::Intent::STOP)
        );
        cx.update(&town, |town, _, cx| {
            town.runtime.stay.residents.clear();
            cx.notify();
        });
        page(
            &mut cx,
            serde_json::json!({"kind":"talk", "scope":scope, "action":action}),
            30_000,
        );
        assert_eq!(
            cx.host().visited(LinkPlace::Here),
            links,
            "a stale page choice cannot retarget a missing resident"
        );
    }

    #[test]
    fn touch_uses_the_same_session_clock_and_resident_boundary() {
        let (mut cx, town) = joined(26);
        assert!(cx.find("town-title").is_none());
        cx.simulate_touch(true);
        cx.run_until_parked();
        assert!(cx.find("town-title").is_some());
        crate::tests::residents_at(&mut cx, &town, &[(17, 960, 700)]);
        cx.update(&town, |town, _, cx| {
            let scene = town.phaser_scene(cx);
            assert!(scene.ready && scene.touch);
            assert!(scene.dialogue.is_some());
        });
        let scope = town.read(Town::phaser_scope);
        let action = town.read(|town| format!("{}:0", town.runtime.phaser.menu_generation));
        page(
            &mut cx,
            serde_json::json!({"kind":"key", "scope":scope, "key":"right", "down":true, "repeated":false}),
            8_000,
        );
        cx.set_input_clock(Duration::from_micros(108_000));
        cx.simulate_animation_frame(Duration::from_micros(100_000));
        assert!(town.read(|town| {
            town.runtime
                .stay
                .poses
                .iter()
                .any(|(id, pose)| *id == 98 && pose.position.x > town::Position::SPAWN.x)
        }));
        page(
            &mut cx,
            serde_json::json!({"kind":"talk", "scope":scope, "action":action}),
            110_000,
        );
        assert_eq!(
            cx.host().visited(LinkPlace::Here),
            vec!["duck://duckpond-725bcad1/@ducktape-industries/chat/dm-17-98".to_owned()]
        );
        let sends = cx.host().requests::<SessionSendInput>();
        assert_eq!(
            town::decode_intent(&sends.last().unwrap().body),
            Ok(town::Intent::STOP)
        );
    }

    #[test]
    fn old_host_clock_zero_is_not_mistaken_for_wire_26_support() {
        let (mut cx, town) = joined(25);
        let scope = town.read(Town::phaser_scope);
        let before = cx.host().requests::<SessionSendInput>();
        page(
            &mut cx,
            serde_json::json!({"kind":"key", "scope":scope, "key":"right", "down":true, "repeated":false}),
            0,
        );
        assert_eq!(cx.host().requests::<SessionSendInput>(), before);
        cx.update(&town, |town, _, cx| {
            let scene = town.phaser_scene(cx);
            assert!(!scene.ready);
            assert!(scene.status.contains("wire 26 required"));
        });
    }

    #[test]
    fn socket_keys_use_host_time_walk_in_rust_and_stop_on_blur_and_reopening() {
        let (mut cx, town) = joined(26);
        let scope = town.read(Town::phaser_scope);
        page(
            &mut cx,
            serde_json::json!({"kind":"key", "scope":scope, "key":"right", "down":true, "repeated":false}),
            8_000,
        );
        assert_eq!(town.read(|town| town.runtime.last_at), 8_000);
        cx.set_input_clock(Duration::from_micros(108_000));
        cx.simulate_animation_frame(Duration::from_micros(100_000));
        assert!(town.read(|town| {
            town.runtime
                .stay
                .poses
                .iter()
                .any(|(id, pose)| *id == 98 && pose.position.x > town::Position::SPAWN.x)
        }));
        page(
            &mut cx,
            serde_json::json!({"kind":"blur", "scope":scope}),
            120_000,
        );
        assert_eq!(town.read(|town| town.runtime.last_at), 120_000);
        let sends = cx.host().requests::<SessionSendInput>();
        assert_eq!(
            town::decode_intent(&sends.last().unwrap().body).unwrap(),
            town::Intent::STOP
        );
        cx.host()
            .stream::<SessionWatch>()
            .send(SessionItem::Reopening);
        cx.run_until_parked();
        cx.host()
            .stream::<SessionWatch>()
            .send(reset(vec![player(98)], 120, 120_000));
        cx.run_until_parked();
        let before = cx.host().requests::<SessionSendInput>();
        page(
            &mut cx,
            serde_json::json!({"kind":"key", "scope":scope, "key":"right", "down":true, "repeated":false}),
            140_000,
        );
        assert_eq!(
            cx.host().requests::<SessionSendInput>(),
            before,
            "a previous connection cannot replay a held key"
        );
        assert_eq!(town.read(|town| town.runtime.last_at), 120_000);
    }

    #[test]
    fn page_cannot_send_positions_clocks_links_or_accounts() {
        assert!(
            parse(r#"{"kind":"key","scope":"x","key":"w","down":true,"repeated":false}"#).is_some()
        );
        for text in [
            r#"{"kind":"move","x":900,"y":600}"#,
            r#"{"kind":"key","scope":"x","key":"w","down":true,"repeated":false,"at":8}"#,
            r#"{"kind":"talk","scope":"x","action":"1:0","url":"https://example.com"}"#,
        ] {
            assert!(parse(text).is_none());
        }
        assert!(parse(&" ".repeat(2049)).is_none());
        assert!(!walk_key("control-w"));
    }
    #[test]
    fn projection_does_not_make_up_players_or_residents() {
        let mut cx = TestAppContext::new();
        let town = cx.open::<Town>();
        cx.update(&town, |town, _, cx| {
            let scene = town.phaser_scene(cx);
            assert!(!scene.ready);
            assert!(scene.players.is_empty());
            assert!(scene.residents.is_empty());
            assert!(scene.dialogue.is_none());
        });
    }

    #[test]
    fn the_page_is_told_the_keys_the_person_gave() {
        let (mut cx, town) = joined(26);
        cx.simulate_shortcut(SHORTCUTS[0], &["i", "ctrl-shift-u"]);
        cx.simulate_shortcut(SHORTCUTS[4], &[]);
        cx.update(&town, |town, _, cx| {
            let keys = serde_json::to_value(town.phaser_scene(cx).keys).unwrap();
            let press = |key: &str, held: bool, said: &str| {
                serde_json::json!({
                    "key": key, "ctrl": held, "alt": false, "shift": held, "meta": false, "said": said
                })
            };
            let up = [press("i", false, "I"), press("u", true, "Ctrl Shift U")];
            assert_eq!(keys[0], serde_json::json!({"does": "up", "keys": up}));
            assert_eq!(keys[4], serde_json::json!({"does": "talk", "keys": []}));
        });
    }
}
