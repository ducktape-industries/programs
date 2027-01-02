//! The view on a fake host: each test drives the frame the way a person
//! would and reads what the host would get. Every frame it sends is held
//! to the host's sanitizer and accessibility audit, and to the view's
//! capabilities (a piece the manifest leaves out fails the test). The
//! desktop's tree is driven here, under a pointer; the phone's, under a
//! finger, in `phone.rs`.
use view::methods::{
    AudioDevice, AudioDevices, AudioKind, CameraDevice, CameraDevices, ChainStatus, ClockTicks,
    Facing, Float, HostFloat, HostMethods, HostNavigate, HostPlacement, HostSession, HostShow,
    HostTitle, HostUnfloat, Hosted, KeyState, Method, MicrophoneChime, MicrophoneDevices,
    Navigation, NodeStatus, Place, Placement, Session, WatchKey,
};
use view::testing::{StreamSender, TestAppContext};
use view::wire::list::UniformListScrollStrategy;
use view::wire::{ImageObjectFit, MediaState, MediaStatus, MicCommand, Node, Playback};
use view::{Entity, Role, Styled};

use crate::{FLOAT, Huddle, RECORD_SECONDS};

mod call;
mod entry;
mod phone;

fn camera(id: &str, name: &str, default: bool, facing: Facing) -> CameraDevice {
    CameraDevice {
        id: id.into(),
        name: name.into(),
        default,
        facing,
    }
}

fn audio(id: &str, name: &str, default: bool, kind: AudioKind) -> AudioDevice {
    AudioDevice {
        id: id.into(),
        name: name.into(),
        default,
        kind,
    }
}

/// A host listing two cameras, a microphone and two speakers, a pane of
/// the desk's default size; its clock.
fn hosted() -> (TestAppContext, StreamSender<ClockTicks>) {
    let mut cx = TestAppContext::new();
    cx.host().handle::<HostNavigate>(|_| Ok(()));
    cx.host().handle::<CameraDevices>(|()| {
        Ok(vec![
            camera("0", "Front Camera", true, Facing::Front),
            camera("1", "Desk Camera", false, Facing::External),
        ])
    });
    cx.host().handle::<MicrophoneDevices>(|()| {
        Ok(AudioDevices {
            inputs: vec![audio(
                "alsa:default",
                "Built-in Microphone",
                true,
                AudioKind::Other,
            )],
            outputs: vec![
                audio("alsa:speakers", "Speakers", true, AudioKind::Speaker),
                audio(
                    "alsa:headphones",
                    "Headphones",
                    false,
                    AudioKind::Headphones,
                ),
            ],
        })
    });
    // a host that floats and keeps on top as asked
    cx.host().handle::<HostFloat>(|float| {
        Ok(Placement {
            floating: true,
            on_top: float.on_top,
        })
    });
    on_node(&cx, 7);
    let ticks = cx.host().stream::<ClockTicks>();
    cx.simulate_resize(768., 500.);
    (cx, ticks)
}

/// The app is connected to the node whose key is all `node`.
fn on_node(cx: &TestAppContext, node: u8) {
    cx.host().handle::<ChainStatus>(move |()| {
        Ok(NodeStatus {
            identity: vec![node; 32],
            ..NodeStatus::default()
        })
    });
}

/// The view open where nobody reads yet, which the host says as it opens it.
fn open(cx: &mut TestAppContext) -> Entity<Huddle> {
    cx.host()
        .fills(voice_agents_trait::NAME, Some("acme/voices"));
    let view = cx.open::<Huddle>();
    cx.host().stream::<HostSession>().send(Session::default());
    view
}

/// The view open on [`hosted`]'s host.
fn opened() -> (TestAppContext, Entity<Huddle>, StreamSender<ClockTicks>) {
    let (mut cx, ticks) = hosted();
    let view = open(&mut cx);
    cx.update(&view, |view, _, cx| {
        view.prepare_entry(crate::entry::Intent::Private, cx)
    });
    cx.run_until_parked();
    (cx, view, ticks)
}

#[test]
fn a_check_nobody_can_join_from_says_what_is_first_in_place_of_join() {
    for touch in [false, true] {
        let (mut cx, ..) = opened();
        cx.simulate_touch(touch);
        cx.run_until_parked();
        assert!(cx.find("huddle-join").is_some());
        cx.host().stream::<WatchKey>().send(KeyState::Absent);
        cx.host().stream::<HostSession>().send(Session {
            chain_id: "example#0a1b2c3d".into(),
            ..Session::default()
        });
        cx.run_until_parked();
        assert!(cx.find("huddle-join").is_none());
        let first = "You can only read here.";
        assert!(cx.has_text(first), "{:?}", cx.texts());
    }
}

#[test]
fn the_clock_is_followed_only_while_a_second_shows() {
    let (mut cx, ticks) = hosted();
    let view = open(&mut cx);
    cx.run_until_parked();
    assert!(!ticks.subscribed(), "with no call nothing counts seconds");
    cx.update(&view, |view, _, cx| {
        view.prepare_entry(crate::entry::Intent::Private, cx)
    });
    cx.run_until_parked();
    assert!(
        !ticks.subscribed(),
        "a camera is said to be opening at once, so none counts for it"
    );
    cx.update(&view, |view, _, cx| view.enter_room(cx));
    cx.run_until_parked();
    assert!(ticks.subscribed(), "the room's clock runs");
    cx.update(&view, |view, _, cx| view.leave_room(cx));
    cx.run_until_parked();
    assert!(!ticks.subscribed(), "the room is left");
}

/// The one camera piece in the tree: its key, device, mirror and fit.
fn camera_piece(cx: &TestAppContext) -> Option<(String, Option<String>, bool, ImageObjectFit)> {
    let mut found = None;
    walk(cx.root(), &mut |node| {
        if let Node::Camera {
            id,
            device,
            mirror,
            object_fit,
            ..
        } = node
        {
            found = Some((
                id.name().unwrap_or_default().to_owned(),
                device.clone(),
                *mirror,
                *object_fit,
            ));
        }
    });
    found
}

/// The one microphone piece: its key, device, output, monitor, commands.
type MicPiece = (
    String,
    Option<String>,
    Option<String>,
    bool,
    Vec<MicCommand>,
);
fn mic_piece(cx: &TestAppContext) -> Option<MicPiece> {
    let mut found = None;
    walk(cx.root(), &mut |node| {
        if let Node::Microphone {
            id,
            device,
            output,
            monitor,
            commands,
            ..
        } = node
        {
            found = Some((
                id.name().unwrap_or_default().to_owned(),
                device.clone(),
                output.clone(),
                *monitor,
                commands.clone(),
            ));
        }
    });
    found
}

fn walk(node: &Node, visit: &mut impl FnMut(&Node)) {
    visit(node);
    for child in node.children() {
        walk(child, visit);
    }
}

fn mic_key(cx: &TestAppContext) -> String {
    mic_piece(cx).expect("a microphone piece").0
}

fn live(device: &str) -> MediaState {
    MediaState {
        status: MediaStatus::Live,
        device: device.into(),
        picture: Some([1280, 720]),
        ..Default::default()
    }
}

fn status(status: MediaStatus) -> MediaState {
    MediaState {
        status,
        ..Default::default()
    }
}

fn says(cx: &TestAppContext, id: &str, words: &str) -> bool {
    cx.interactivity(id).aria.label.as_deref() == Some(words)
}

fn disabled(cx: &TestAppContext, id: &str) -> bool {
    cx.interactivity(id).aria.disabled == Some(true)
}

/// Opened: a mirrored camera on the default device, whole in its box, the
/// microphone on its default, and each picker naming its default device.
#[test]
fn it_opens_on_the_defaults_mirrored() {
    let (mut cx, ..) = opened();
    let (key, device, mirror, fit) = camera_piece(&cx).expect("a camera piece");
    assert_eq!((device, mirror, fit), (None, true, ImageObjectFit::Contain));
    assert!(cx.has_text("Waiting for the camera"), "{:?}", cx.texts());
    cx.simulate_media_state(key, live("Front Camera"));
    let (_, input, output, monitor, commands) = mic_piece(&cx).expect("a microphone piece");
    assert_eq!((input, output, monitor), (None, None, false));
    assert!(commands.is_empty());
    for name in [
        "Front Camera",
        "Built-in Microphone",
        "Speakers",
        "You",
        "Start a private huddle",
    ] {
        assert!(cx.has_text(name), "{name} shown: {:?}", cx.texts());
    }
    assert!(!cx.has_text("Desk Camera"), "a closed menu lists nothing");
    assert_eq!(
        cx.interactivity("huddle-pick-camera").aria.label.as_deref(),
        Some("Camera: Front Camera")
    );
}

/// Mirror off flips the piece; the camera toggle removes the piece (the
/// host releases the camera) and brings it back.
#[test]
fn mirror_and_camera_toggle_steer_the_piece() {
    let (mut cx, ..) = opened();
    cx.simulate_click("huddle-mirror");
    assert!(!camera_piece(&cx).unwrap().2);
    cx.simulate_click("huddle-camera");
    assert!(camera_piece(&cx).is_none());
    assert!(cx.has_text("Your camera is off"));
    assert!(disabled(&cx, "huddle-mirror"), "nothing to mirror");
    cx.simulate_click("huddle-camera");
    assert!(camera_piece(&cx).is_some());
}

/// A picked camera, microphone or speaker reaches its piece by id; each
/// menu lists its devices, the default first, and closes on a pick.
#[test]
fn picks_reach_the_pieces() {
    let (mut cx, ..) = opened();
    cx.simulate_click("huddle-pick-camera");
    assert!(cx.has_text("Desk Camera"));
    cx.simulate_click("huddle-menu-1");
    assert_eq!(camera_piece(&cx).unwrap().1.as_deref(), Some("1"));
    assert!(
        !cx.has_text("Front Camera"),
        "closed, the picker names the pick"
    );
    assert!(cx.has_text("Desk Camera"));
    cx.simulate_click("huddle-pick-speaker");
    cx.simulate_click("huddle-menu-1");
    let (_, input, output, ..) = mic_piece(&cx).unwrap();
    assert_eq!(input, None);
    assert_eq!(output.as_deref(), Some("alsa:headphones"));
    cx.simulate_click("huddle-pick-microphone");
    cx.simulate_click("huddle-menu-0");
    assert_eq!(mic_piece(&cx).unwrap().1.as_deref(), Some("alsa:default"));
}

#[test]
fn a_pick_that_opens_no_other_microphone_leaves_the_tests_ready() {
    let (mut cx, ..) = opened();
    cx.simulate_click("huddle-pick-microphone");
    cx.simulate_click("huddle-menu-0");
    let key = mic_key(&cx);
    cx.simulate_media_state(key, live("Built-in Microphone"));
    assert!(!disabled(&cx, "huddle-record"));
    for picker in ["huddle-pick-speaker", "huddle-pick-microphone"] {
        cx.simulate_click(picker);
        cx.simulate_click("huddle-menu-0");
        assert!(!disabled(&cx, "huddle-record"), "{picker}");
        assert!(!disabled(&cx, "huddle-monitor"), "{picker}");
    }
}

/// The host now lists the front camera alone, and the speakers alone.
fn unplugged(cx: &TestAppContext) {
    cx.host()
        .handle::<CameraDevices>(|()| Ok(vec![camera("0", "Front Camera", true, Facing::Front)]));
    cx.host().handle::<MicrophoneDevices>(|()| {
        Ok(AudioDevices {
            inputs: vec![audio(
                "alsa:default",
                "Built-in Microphone",
                true,
                AudioKind::Other,
            )],
            outputs: vec![audio("alsa:speakers", "Speakers", true, AudioKind::Speaker)],
        })
    });
}

/// A pick saved with the view whose device the host no longer lists (it
/// was unplugged since) is let go when the list lands: the pieces and the
/// speaker test ask for the system's default, which the pickers name,
/// not a device the host would not open.
#[test]
fn a_saved_pick_the_host_no_longer_lists_falls_back_to_the_default() {
    let (mut cx, ..) = opened();
    cx.simulate_click("huddle-pick-camera");
    cx.simulate_click("huddle-menu-1");
    cx.simulate_click("huddle-pick-speaker");
    cx.simulate_click("huddle-menu-1");
    let saved = cx.snapshot().expect("a snapshot");
    unplugged(&cx);
    let view = cx.restore::<Huddle>(&saved).expect("restored");
    cx.update(&view, |view, _, cx| {
        view.prepare_entry(crate::entry::Intent::Private, cx)
    });
    cx.run_until_parked();
    assert_eq!(camera_piece(&cx).unwrap().1, None);
    assert_eq!(mic_piece(&cx).unwrap().2, None);
    assert_eq!(
        cx.interactivity("huddle-pick-camera").aria.label.as_deref(),
        Some("Camera: Front Camera")
    );
    cx.host().handle::<MicrophoneChime>(|_| Ok(()));
    cx.simulate_click("huddle-speaker-test");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<MicrophoneChime>(), [None]);
}

/// A list read again without the picked camera (here as its menu opens)
/// lets the pick go, and the trouble its going caused with it: the piece
/// opens the system's default.
#[test]
fn a_list_read_again_without_the_pick_lets_it_and_its_trouble_go() {
    let (mut cx, ..) = opened();
    cx.simulate_click("huddle-pick-camera");
    cx.simulate_click("huddle-menu-1");
    let (key, ..) = camera_piece(&cx).unwrap();
    unplugged(&cx);
    cx.simulate_media_state(key.clone(), status(MediaStatus::NoDevice));
    assert!(cx.has_text("No camera found"));
    cx.simulate_click("huddle-pick-camera");
    cx.run_until_parked();
    cx.simulate_key_down("huddle-menu", "escape");
    assert!(!cx.has_text("No camera found"), "{:?}", cx.texts());
    assert_eq!(camera_piece(&cx).unwrap().1, None);
}

/// Try again after a picked camera went away opens the system's default:
/// the lists, read again, no longer hold the pick, so the camera that went
/// away is not asked for again.
#[test]
fn try_again_does_not_ask_again_for_a_camera_that_went_away() {
    let (mut cx, ..) = opened();
    cx.simulate_click("huddle-pick-camera");
    cx.simulate_click("huddle-menu-1");
    let (key, ..) = camera_piece(&cx).unwrap();
    unplugged(&cx);
    cx.simulate_media_state(key.clone(), status(MediaStatus::Gone));
    assert!(cx.has_text("The camera went away"));
    cx.simulate_click("huddle-camera-retry");
    cx.run_until_parked();
    let (key, device, ..) = camera_piece(&cx).unwrap();
    assert_eq!(device, None);
    cx.simulate_media_state(key, live("Front Camera"));
    assert!(!cx.has_text("The camera went away"));
}

/// The words of `key` a person sees: what waits for a name, or keeps room for what stands over it,
/// is in the tree unseen.
fn seen_in(cx: &TestAppContext, key: &str) -> Vec<String> {
    seen(cx, cx.node(key))
}

fn seen(cx: &TestAppContext, node: &Node) -> Vec<String> {
    let style = node.style().map(|style| &cx.styles()[style]);
    let is_unseen = style.is_some_and(|style| {
        (style.opacity == Some(0.))
            | (style.visibility == Some(view::wire::gpui::Visibility::Hidden))
    });
    match node {
        _ if is_unseen => Vec::new(),
        Node::Text(text) => vec![text.content.clone()],
        _ => (node.children().iter())
            .flat_map(|child| seen(cx, child))
            .collect(),
    }
}

type Tried = (fn(&TestAppContext) -> String, [&'static str; 3]);

/// A device tried again has told nothing yet: what the one before told keeps its room until it
/// answers, so one that fails again at once moves nothing.
fn stays_said_until_it_answers(cx: &mut TestAppContext) {
    let is_said = |cx: &TestAppContext, trouble: &str| {
        let texts = cx.texts();
        texts.iter().any(|said| said.starts_with(trouble))
    };
    let camera: Tried = (
        |cx| camera_piece(cx).expect("a camera piece").0,
        [
            "The camera did not start",
            "huddle-camera-retry",
            "huddle-camera",
        ],
    );
    let microphone: Tried = (
        mic_key,
        [
            "The microphone did not start",
            "huddle-microphone-retry",
            "huddle-mic",
        ],
    );
    for (piece, [trouble, retry, control]) in [camera, microphone] {
        for _ in 0..2 {
            let first = piece(cx);
            cx.simulate_media_state(first.clone(), status(MediaStatus::Failed));
            assert!(is_said(cx, trouble), "{:?}", cx.texts());
            assert!(!cx.interactivity(retry).aria.busy);
            cx.simulate_click(retry);
            cx.run_until_parked();
            assert_ne!(piece(cx), first, "a new piece");
            assert!(is_said(cx, trouble), "{:?}", cx.texts());
            assert!(cx.interactivity(retry).aria.busy);
        }
        cx.simulate_media_state(piece(cx), live("Built-in"));
        assert!(!is_said(cx, trouble), "{:?}", cx.texts());
        cx.simulate_media_state(piece(cx), status(MediaStatus::Failed));
        cx.simulate_click(control);
        cx.run_until_parked();
        cx.simulate_click(control);
        cx.run_until_parked();
        assert!(!is_said(cx, trouble), "switched off, it is said no more");
        cx.simulate_click(control);
        cx.run_until_parked();
        cx.simulate_media_state(piece(cx), live("Built-in"));
    }
}

#[test]
fn trouble_stays_said_until_a_device_tried_again_answers() {
    let (mut cx, ..) = opened();
    stays_said_until_it_answers(&mut cx);
    cx.simulate_click("huddle-join");
    cx.run_until_parked();
    stays_said_until_it_answers(&mut cx);
}

/// A device that went away says why when the host knows (a call took
/// it), and the view's own line only when it does not.
#[test]
fn a_device_gone_says_why_when_the_host_knows() {
    let fallback = "It was unplugged or its driver stopped. The last picture is gone; plug it \
                    back in and try again.";
    let (mut cx, ..) = opened();
    let (key, ..) = camera_piece(&cx).unwrap();
    cx.simulate_media_state(
        key.clone(),
        MediaState {
            status: MediaStatus::Gone,
            detail: "A call or another app took the camera.".into(),
            ..Default::default()
        },
    );
    assert!(cx.has_text("The camera went away"));
    assert!(cx.has_text("A call or another app took the camera."));
    assert!(!cx.has_text(fallback));
    cx.simulate_click("huddle-camera-retry");
    cx.run_until_parked();
    let (key, ..) = camera_piece(&cx).unwrap();
    cx.simulate_media_state(key.clone(), status(MediaStatus::Gone));
    assert!(cx.has_text(fallback));
    let key = mic_key(&cx);
    cx.simulate_media_state(
        key.clone(),
        MediaState {
            status: MediaStatus::Gone,
            detail: "A phone call took the microphone.".into(),
            ..Default::default()
        },
    );
    assert!(cx.has_text("The microphone went away. A phone call took the microphone."));
}

/// Picking a microphone or a speaker ends the live loop, as muting does:
/// a speaker picked mid-loop could be the one the microphone hears.
#[test]
fn picking_a_microphone_or_speaker_ends_the_live_loop() {
    let (mut cx, ..) = opened();
    for picker in ["huddle-pick-speaker", "huddle-pick-microphone"] {
        let key = mic_key(&cx);
        cx.simulate_media_state(key.clone(), status(MediaStatus::Starting));
        cx.simulate_media_state(key.clone(), live("Built-in Microphone"));
        cx.simulate_click("huddle-monitor");
        assert!(mic_piece(&cx).unwrap().3, "looping");
        cx.simulate_click(picker);
        cx.simulate_click("huddle-menu-0");
        assert!(!mic_piece(&cx).unwrap().3, "{picker}: the loop ends");
    }
}

/// The host stopped the live loop under the view (its sound fell to the
/// speakers): the switch turns off, and on again it asks anew.
#[test]
fn a_live_loop_the_host_stopped_turns_its_switch_off() {
    let (mut cx, ..) = opened();
    let key = mic_key(&cx);
    cx.simulate_media_state(key.clone(), live("Built-in Microphone"));
    cx.simulate_click("huddle-monitor");
    assert!(mic_piece(&cx).unwrap().3, "looping");
    let stopped = MediaState {
        monitor_stopped: true,
        ..live("Built-in Microphone")
    };
    cx.simulate_media_state(key.clone(), stopped);
    assert!(!mic_piece(&cx).unwrap().3, "the loop ends");
    assert_eq!(toggled(&cx, "huddle-monitor"), Some(false));
    cx.simulate_media_state(key.clone(), live("Built-in Microphone"));
    cx.simulate_click("huddle-monitor");
    assert!(mic_piece(&cx).unwrap().3, "on again");
}

/// The menu by keys: ↓ on a picker opens it on the picked row, ↓ moves,
/// Enter picks and closes; Escape closes without a pick and gives the keys
/// back to the picker.
#[test]
fn a_menu_opens_picks_and_closes_by_keys() {
    let (mut cx, ..) = opened();
    cx.simulate_focus("huddle-pick-camera");
    cx.simulate_key_down("huddle-pick-camera", "down");
    assert!(cx.has_text("Desk Camera"), "open: {:?}", cx.texts());
    cx.simulate_key_down("huddle-menu", "down");
    cx.simulate_key_down("huddle-menu", "enter");
    assert_eq!(camera_piece(&cx).unwrap().1.as_deref(), Some("1"));
    assert!(!cx.has_text("Front Camera"), "closed");
    cx.simulate_click("huddle-pick-camera");
    assert!(cx.has_text("Front Camera"));
    cx.simulate_key_down("huddle-menu", "escape");
    assert!(!cx.has_text("Front Camera"), "closed by Escape");
    assert_eq!(camera_piece(&cx).unwrap().1.as_deref(), Some("1"));
}

/// The id of the element that has the keys.
fn focused(cx: &TestAppContext) -> Option<String> {
    cx.focused()
        .and_then(|node| node.identity())
        .and_then(|id| id.name().map(str::to_owned))
}

/// In the room the camera's caret opens the camera menu over the bar, and
/// the keys come back to that caret when the menu closes, by Escape or by
/// a pick: the check's picker is not there to take them.
#[test]
fn the_room_camera_menu_gives_the_keys_back_to_its_caret() {
    let (mut cx, ..) = opened();
    cx.simulate_click("huddle-join");
    cx.run_until_parked();
    cx.simulate_click("huddle-camera-menu");
    assert_eq!(focused(&cx).as_deref(), Some("huddle-menu"));
    assert!(cx.has_text("Desk Camera"));
    cx.simulate_key_down("huddle-menu", "escape");
    assert_eq!(focused(&cx).as_deref(), Some("huddle-camera-menu"));
    cx.simulate_click("huddle-camera-menu");
    cx.simulate_key_down("huddle-menu", "down");
    cx.simulate_key_down("huddle-menu", "enter");
    assert_eq!(camera_piece(&cx).unwrap().1.as_deref(), Some("1"));
    assert_eq!(focused(&cx).as_deref(), Some("huddle-camera-menu"));
}

#[test]
fn the_room_sound_menu_lists_microphones_then_speakers() {
    let (mut cx, ..) = opened();
    cx.simulate_click("huddle-join");
    cx.run_until_parked();
    cx.simulate_click("huddle-mic-menu");
    let texts = cx.texts();
    let at = |text: &str| texts.iter().position(|shown| shown == text);
    let order = [
        "Microphone",
        "Built-in Microphone",
        "Speaker",
        "Speakers",
        "Headphones",
    ]
    .map(|text| at(text).unwrap_or_else(|| panic!("{text} in {texts:?}")));
    assert!(order.is_sorted(), "{order:?}");
    // the rows: the microphone, then the two speakers
    cx.simulate_click("huddle-menu-2");
    assert_eq!(
        mic_piece(&cx).unwrap().2.as_deref(),
        Some("alsa:headphones")
    );
    assert_eq!(focused(&cx).as_deref(), Some("huddle-room"));
}

/// In the room a menu hangs over its split's left edge, a little above
/// it, wherever layout put the split; one near the top, a little under it.
#[test]
fn a_room_menu_hangs_over_its_split() {
    let (mut cx, ..) = opened();
    cx.simulate_click("huddle-join");
    cx.run_until_parked();
    cx.simulate_bounds("huddle-mic-menu-at", (500., 400.), (56., 32.));
    cx.simulate_click("huddle-mic-menu");
    let mut hung = Vec::new();
    walk(cx.root(), &mut |node| {
        if let Node::Anchored {
            position: Some(at), ..
        } = node
        {
            hung.push(*at);
        }
    });
    assert_eq!(hung, [[500., 394.]]);
}

/// The open menu's list: its lines, and the line it is asked to scroll to
/// and how.
fn menu_list(cx: &TestAppContext) -> (usize, Option<(usize, UniformListScrollStrategy)>) {
    let mut found = None;
    walk(cx.node("huddle-menu"), &mut |node| {
        if let Node::UniformList {
            count,
            scroll_request,
            ..
        } = node
        {
            let request = scroll_request
                .as_ref()
                .map(|request| (request.index, request.strategy));
            found = Some((*count, request));
        }
    });
    found.expect("the menu's lines are a uniform list")
}

/// A sound menu longer than eight lines scrolls: it opens on the picked
/// microphone, centred, and the arrows keep the active row in sight,
/// counting the speakers' heading above it.
#[test]
fn a_long_menu_keeps_its_active_row_in_sight() {
    let (mut cx, _) = hosted();
    cx.host().handle::<MicrophoneDevices>(|()| {
        let inputs = (0..10)
            .map(|at| {
                let id = format!("alsa:mic{at}");
                audio(&id, &format!("Microphone {at}"), at == 0, AudioKind::Other)
            })
            .collect();
        Ok(AudioDevices {
            inputs,
            outputs: vec![
                audio("alsa:speakers", "Speakers", true, AudioKind::Speaker),
                audio(
                    "alsa:headphones",
                    "Headphones",
                    false,
                    AudioKind::Headphones,
                ),
            ],
        })
    });
    let view = open(&mut cx);
    cx.update(&view, |view, _, cx| {
        view.prepare_entry(crate::entry::Intent::Private, cx)
    });
    cx.run_until_parked();
    cx.simulate_click("huddle-join");
    cx.run_until_parked();
    // the lists the menu reads again on open stay out, so the frame that
    // opens it is the last one, and holds its scroll
    cx.host().never::<CameraDevices>();
    cx.host().never::<MicrophoneDevices>();
    cx.simulate_click("huddle-mic-menu");
    // two headings, ten microphones, two speakers
    assert_eq!(
        menu_list(&cx),
        (14, Some((1, UniformListScrollStrategy::Center)))
    );
    cx.run_until_parked();
    for _ in 0..10 {
        cx.simulate_key_down("huddle-menu", "down");
    }
    // row 10 is the first speaker, under the second heading
    assert_eq!(
        menu_list(&cx).1,
        Some((12, UniformListScrollStrategy::Nearest))
    );
    cx.simulate_key_down("huddle-menu", "enter");
    assert_eq!(mic_piece(&cx).unwrap().2.as_deref(), Some("alsa:speakers"));
}

/// Record asks the host once, for five seconds; the host's recording and
/// playback show, with the countdown on the view's clock, and Stop ends
/// it.
#[test]
fn record_then_play_back() {
    let (mut cx, _, ticks) = opened();
    let key = mic_key(&cx);
    cx.simulate_media_state(key.clone(), live("Built-in Microphone"));
    assert!(cx.has_text("Hear how you sound to others."));
    cx.simulate_click("huddle-record");
    assert_eq!(
        mic_piece(&cx).unwrap().4,
        [MicCommand::Record {
            seconds: RECORD_SECONDS
        }]
    );
    cx.simulate_media_state(
        key.clone(),
        MediaState {
            playback: Playback::Recording,
            ..live("Built-in Microphone")
        },
    );
    // the command went with the frame that carried it
    assert!(mic_piece(&cx).unwrap().4.is_empty());
    assert!(cx.has_text("0:05"), "{:?}", cx.texts());
    let before_it = "Recording… say something \u{b7}\u{a0}";
    assert!(cx.has_text(before_it), "{:?}", cx.texts());
    assert!(cx.has_text("Stop"));
    ticks.send(());
    cx.run_until_parked();
    assert!(cx.has_text("0:04"), "{:?}", cx.texts());
    cx.simulate_media_state(
        key.clone(),
        MediaState {
            playback: Playback::Playing,
            ..live("Built-in Microphone")
        },
    );
    assert!(cx.has_text("Playing it back"));
    cx.simulate_click("huddle-record");
    assert_eq!(mic_piece(&cx).unwrap().4, [MicCommand::Stop]);
}

/// Test asks the host for its chime on the picked speaker
/// (`microphone.chime`), apart from the microphone piece, and says
/// "Playing" until the host answers that it sounded.
#[test]
fn the_speaker_test_chimes() {
    let (mut cx, view, _) = opened();
    cx.host().never::<MicrophoneChime>();
    assert!(
        !disabled(&cx, "huddle-speaker-test"),
        "no microphone needed"
    );
    cx.update(&view, |view, _, cx| {
        view.speaker = Some("alsa:headphones".into());
        cx.notify();
    });
    cx.simulate_click("huddle-speaker-test");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<MicrophoneChime>(),
        [Some("alsa:headphones".to_owned())]
    );
    assert!(
        mic_piece(&cx).unwrap().4.is_empty(),
        "the piece is not asked"
    );
    assert!(says(&cx, "huddle-speaker-test", "Playing"));
    assert!(disabled(&cx, "huddle-speaker-test"), "one chime at a time");
    assert!(disabled(&cx, "huddle-record"), "one sound at a time");
}

/// A speaker with a long name ("Apple Virtual Sound Device") is cut in
/// its picker: Test beside it stays in the column.
#[test]
fn a_long_speakers_name_leaves_test_its_place() {
    let (cx, ..) = opened();
    let least = cx.style("huddle-pick-speaker-at").min_size.width;
    assert_eq!(view::testing::drawn_px(least), Some(0.));
}

/// Test works while muted (the microphone let go) and while the
/// microphone is in trouble: the host's answer ends "Playing", and its
/// refusal is said under the speaker.
#[test]
fn test_works_while_muted() {
    let (mut cx, ..) = opened();
    cx.host().handle::<MicrophoneChime>(|_| Ok(()));
    cx.simulate_click("huddle-mic");
    assert!(mic_piece(&cx).is_none(), "muted: no microphone piece");
    assert!(!disabled(&cx, "huddle-speaker-test"));
    cx.simulate_click("huddle-speaker-test");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<MicrophoneChime>(), [None]);
    assert!(
        says(&cx, "huddle-speaker-test", "Test"),
        "answered: the chime has sounded"
    );
    assert!(!disabled(&cx, "huddle-speaker-test"));
    // unmuted, the microphone refused: the speaker still tests, and says
    // when it does not play
    cx.simulate_click("huddle-mic");
    let key = mic_key(&cx);
    cx.simulate_media_state(key.clone(), status(MediaStatus::Denied));
    cx.host()
        .refuse::<MicrophoneChime>("host_fault", "No speaker found.");
    assert!(!disabled(&cx, "huddle-speaker-test"));
    cx.simulate_click("huddle-speaker-test");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<MicrophoneChime>().len(), 2);
    assert!(cx.has_text("Test failed: No speaker found."));
}

/// A recording the speaker did not play says why, until one plays.
#[test]
fn a_recording_that_did_not_sound_says_why() {
    let (mut cx, ..) = opened();
    let key = mic_key(&cx);
    let unheard = MediaState {
        speaker_problem: "The speaker went away.".into(),
        ..live("Built-in Microphone")
    };
    cx.simulate_media_state(key.clone(), unheard.clone());
    assert!(cx.has_text("Nothing played. The speaker went away."));
    let playing = MediaState {
        playback: Playback::Playing,
        ..live("Built-in Microphone")
    };
    cx.simulate_media_state(key.clone(), playing);
    assert!(cx.find("huddle-speaker-fault").is_none());
    cx.simulate_media_state(key, unheard);
    cx.simulate_click("huddle-mic");
    cx.simulate_click("huddle-mic");
    let again = mic_key(&cx);
    cx.simulate_media_state(again, live("Built-in Microphone"));
    assert!(
        cx.find("huddle-speaker-fault").is_none(),
        "the microphone opened anew has failed at nothing"
    );
}

/// The live loop is off until switched on, only while the microphone is
/// live, and its warning about headphones is always beside it. Mute on
/// the check lets the microphone go (the piece leaves), and says what
/// waits for it.
#[test]
fn the_live_loop_waits_for_its_switch_and_mute_lets_the_microphone_go() {
    let (mut cx, ..) = opened();
    assert!(cx.has_text(
        "Wear headphones: through speakers your voice loops back into the microphone and howls."
    ));
    assert!(
        disabled(&cx, "huddle-monitor"),
        "no loop before the microphone is live"
    );
    let key = mic_key(&cx);
    cx.simulate_media_state(key.clone(), live("Built-in Microphone"));
    cx.simulate_click("huddle-monitor");
    assert!(mic_piece(&cx).unwrap().3);
    cx.simulate_click("huddle-mic");
    assert!(mic_piece(&cx).is_none(), "muted: the microphone is let go");
    assert!(cx.has_text("Unmute to test your microphone."));
    for control in ["huddle-record", "huddle-monitor"] {
        assert!(disabled(&cx, control), "{control} waits for the microphone");
    }
    assert!(
        !disabled(&cx, "huddle-speaker-test"),
        "the speaker is apart"
    );
    cx.simulate_click("huddle-mic");
    assert!(!mic_piece(&cx).unwrap().3, "the loop stays off");
}

/// A refused or vanished device says so in its card, and Try again opens
/// a new piece; a missing camera offers joining without it.
#[test]
fn trouble_is_said_and_retried() {
    let (mut cx, ..) = opened();
    let (first, ..) = camera_piece(&cx).unwrap();
    cx.simulate_media_state(first.clone(), status(MediaStatus::Denied));
    assert!(cx.has_text("Camera access is off"));
    assert!(cx.has_text(
        "Your system refused this app the camera. Check the device's permissions (or your \
         desktop's camera portal), then try again."
    ));
    assert!(camera_piece(&cx).is_none(), "a refused camera is let go");
    cx.simulate_click("huddle-camera-retry");
    cx.run_until_parked();
    assert_ne!(camera_piece(&cx).unwrap().0, first, "a new piece");
    let key = mic_key(&cx);
    cx.simulate_media_state(key.clone(), status(MediaStatus::Gone));
    assert!(cx.has_text("The microphone went away"));
    cx.simulate_click("huddle-microphone-retry");
    let key = mic_key(&cx);
    cx.simulate_media_state(key.clone(), status(MediaStatus::NoDevice));
    assert!(cx.has_text("No microphone found"));
    let (camera, ..) = camera_piece(&cx).unwrap();
    cx.simulate_media_state(camera.clone(), status(MediaStatus::NoDevice));
    assert!(cx.has_text("No camera found"));
    cx.simulate_click("huddle-camera-without");
    assert!(cx.has_text("Only you are here. Invite someone, or start a call and share its link."));
    assert!(camera_piece(&cx).is_none(), "joined without the camera");
}

/// The person said no to both devices: each control is drawn off, and a
/// press starts that device again and leaves the other be, on the check, in
/// the room and in the small window.
#[test]
fn a_device_that_did_not_start_is_drawn_off_and_a_press_starts_it_alone() {
    let in_the_room = || {
        let (mut cx, ..) = opened();
        cx.simulate_click("huddle-join");
        cx.run_until_parked();
        cx
    };
    for mut cx in [opened().0, in_the_room(), in_a_small_window()] {
        let (camera, ..) = camera_piece(&cx).unwrap();
        let microphone = mic_key(&cx);
        for piece in [camera.clone(), microphone.clone()] {
            cx.simulate_media_state(piece, status(MediaStatus::Failed));
        }
        for control in ["huddle-mic", "huddle-camera"] {
            assert_eq!(struck(&cx, control), [true], "{control}");
            assert_eq!(toggled(&cx, control), Some(false), "{control}");
        }
        cx.simulate_click("huddle-camera");
        cx.run_until_parked();
        assert_ne!(camera_piece(&cx).unwrap().0, camera, "a new piece");
        assert!(mic_piece(&cx).is_none(), "the microphone is not asked for");
        assert_eq!(toggled(&cx, "huddle-camera"), Some(true));
        cx.simulate_click("huddle-mic");
        cx.run_until_parked();
        assert_ne!(mic_key(&cx), microphone, "a new piece");
        assert_eq!(toggled(&cx, "huddle-mic"), Some(true));
    }
}

/// What the person said no to on the check is off in the room, where its
/// trouble is not said again and nothing asks for it until its press.
#[test]
fn a_device_that_did_not_start_on_the_check_is_off_in_the_room() {
    let (mut cx, ..) = opened();
    let (camera, ..) = camera_piece(&cx).unwrap();
    let microphone = mic_key(&cx);
    for piece in [camera, microphone] {
        cx.simulate_media_state(piece, status(MediaStatus::Failed));
    }
    cx.simulate_click("huddle-join");
    cx.run_until_parked();
    assert!(camera_piece(&cx).is_none());
    assert!(mic_piece(&cx).is_none());
    assert!(!cx.has_text("The camera did not start"));
    assert!(cx.find("huddle-microphone-retry").is_none());
    for control in ["huddle-mic", "huddle-camera"] {
        assert_eq!(toggled(&cx, control), Some(false), "{control}");
        cx.simulate_click(control);
        cx.run_until_parked();
        assert_eq!(toggled(&cx, control), Some(true), "{control}");
    }
    assert!(camera_piece(&cx).is_some() && mic_piece(&cx).is_some());
}

/// In the room a camera that is not found says so, with Try again, and
/// offers no "Join without camera": the person has joined already.
#[test]
fn a_missing_camera_in_the_room_offers_no_join() {
    let (mut cx, ..) = opened();
    cx.simulate_click("huddle-join");
    cx.run_until_parked();
    let (key, ..) = camera_piece(&cx).unwrap();
    cx.simulate_media_state(key.clone(), status(MediaStatus::NoDevice));
    assert!(cx.has_text("No camera found"));
    assert!(cx.find("huddle-camera-retry").is_some());
    assert!(cx.find("huddle-camera-without").is_none());
}

/// A host that can open the system's settings for a refused camera says
/// so: Open Settings asks for exactly that page.
#[test]
fn a_refusal_opens_the_settings_where_the_host_can() {
    let (mut cx, ..) = opened();
    let (key, ..) = camera_piece(&cx).unwrap();
    cx.simulate_media_state(
        key.clone(),
        MediaState {
            status: MediaStatus::Denied,
            detail: "Open System Settings → Privacy & Security → Camera, turn Ducktape on, \
                     then try again."
                .into(),
            opens_settings: true,
            ..Default::default()
        },
    );
    assert!(cx.has_text(
        "Ducktape is not allowed to use the camera. Open System Settings → Privacy & Security \
         → Camera, turn Ducktape on, then try again."
    ));
    cx.simulate_click("huddle-camera-settings");
    assert_eq!(cx.host().requests::<HostShow>(), [Place::CameraSettings]);
}

/// Join enters the room with every pick kept, the tile covering its box;
/// Leave comes back to the check. The room is honest about being alone.
#[test]
fn join_and_leave_switch_screens_keeping_picks() {
    let (mut cx, _, ticks) = opened();
    cx.simulate_click("huddle-pick-camera");
    cx.simulate_click("huddle-menu-1");
    cx.simulate_click("huddle-mirror");
    cx.simulate_click("huddle-join");
    assert!(cx.has_text("Only you are here. Invite someone, or start a call and share its link."));
    assert!(cx.has_text("00:00 · only you"), "{:?}", cx.texts());
    let (_, device, mirror, fit) = camera_piece(&cx).unwrap();
    assert_eq!(
        (device.as_deref(), mirror, fit),
        (Some("1"), false, ImageObjectFit::Cover)
    );
    assert!(
        mic_piece(&cx).is_some(),
        "the microphone is open in the room"
    );
    ticks.send(());
    cx.run_until_parked();
    assert!(cx.has_text("00:01 · only you"));
    cx.simulate_click("huddle-leave");
    assert!(camera_piece(&cx).is_none());
    assert!(mic_piece(&cx).is_none());
    cx.simulate_click("huddle-check-private");
    assert!(cx.has_text("Start a private huddle"));
    let (_, device, mirror, fit) = camera_piece(&cx).unwrap();
    assert_eq!(
        (device.as_deref(), mirror, fit),
        (Some("1"), false, ImageObjectFit::Contain)
    );
}

/// In the room M mutes and V turns the camera off, each removing its
/// piece; speaking rings the tile and marks the chip.
#[test]
fn the_room_mutes_by_key_and_shows_who_speaks() {
    let (mut cx, ..) = opened();
    cx.simulate_click("huddle-join");
    let key = mic_key(&cx);
    cx.simulate_media_state(
        key.clone(),
        MediaState {
            speaking: true,
            ..live("Built-in Microphone")
        },
    );
    assert_eq!(
        cx.interactivity("huddle-mark-speaking")
            .aria
            .label
            .as_deref(),
        Some("Speaking")
    );
    cx.simulate_key_down("huddle-room", "m");
    assert!(
        mic_piece(&cx).is_none(),
        "muted in the room: the microphone is let go"
    );
    assert_eq!(
        cx.interactivity("huddle-mark-muted").aria.label.as_deref(),
        Some("Muted")
    );
    cx.simulate_key_down("huddle-room", "v");
    assert!(camera_piece(&cx).is_none());
    cx.simulate_click("huddle-mic");
    assert!(mic_piece(&cx).is_some());
}

fn struck(cx: &TestAppContext, button: &str) -> Vec<bool> {
    let mut clips = Vec::new();
    walk(cx.find(button).expect("the button"), &mut |node| {
        if node.key() == Some("struck") {
            let motion = node.interactivity().and_then(|own| own.motion.as_ref());
            assert!(
                motion.is_some_and(|motion| motion.change.is_some() && motion.repeat.is_none())
            );
            let width = node.style().and_then(|style| cx.styles()[style].size.width);
            clips.push(width == Some(view::relative(1.).into()));
        }
    });
    clips
}

#[test]
fn a_press_strikes_the_microphones_mark_where_it_stands() {
    for joined in [false, true] {
        let (mut cx, ..) = opened();
        if joined {
            cx.simulate_click("huddle-join");
            cx.run_until_parked();
        }
        assert_eq!(struck(&cx, "huddle-mic"), [false], "joined {joined}");
        cx.simulate_click("huddle-mic");
        cx.run_until_parked();
        assert_eq!(struck(&cx, "huddle-mic"), [true], "joined {joined}");
        cx.simulate_click("huddle-mic");
        cx.run_until_parked();
        assert_eq!(struck(&cx, "huddle-mic"), [false]);
    }
}

/// A microphone in trouble in the room is not silent. In the room the
/// bar's microphone is danger-filled and slashed, its trouble said to
/// assistive technology, with Try again after it; in the float the trouble
/// is a row in the tile with Try again. Each Try again opens a new piece.
#[test]
fn a_microphone_in_trouble_in_the_room_says_so() {
    let (mut cx, ..) = opened();
    cx.simulate_click("huddle-join");
    cx.run_until_parked();
    let key = mic_key(&cx);
    cx.simulate_media_state(key.clone(), status(MediaStatus::Gone));
    assert!(mic_piece(&cx).is_none(), "a vanished microphone is let go");
    assert_eq!(
        cx.interactivity("huddle-mic").aria.description.as_deref(),
        Some("The microphone went away")
    );
    cx.simulate_click("huddle-microphone-retry");
    cx.run_until_parked();
    assert_ne!(mic_key(&cx), key, "a new piece");

    let key = mic_key(&cx);
    cx.simulate_media_state(key.clone(), status(MediaStatus::Gone));
    cx.simulate_bounds("huddle-bar-title-at", (0., 452.), (110., 48.));
    cx.simulate_bounds("huddle-bar-controls-at", (110., 452.), (560., 48.));
    cx.simulate_bounds("huddle-bar-at", (0., 452.), (560., 48.));
    cx.run_until_parked();
    assert!(
        cx.find("huddle-microphone-retry").is_none(),
        "short of room"
    );
    cx.simulate_click("huddle-microphone-off");
    cx.run_until_parked();
    assert!(cx.find("huddle-microphone-off").is_none());
    assert_eq!(cx.interactivity("huddle-mic").aria.description, None);
    assert_eq!(toggled(&cx, "huddle-mic"), Some(false));
    assert!(mic_piece(&cx).is_none(), "kept off");
    cx.simulate_click("huddle-mic");
    cx.run_until_parked();
    assert_ne!(mic_key(&cx), key, "a new piece");

    cx.host().stream::<HostPlacement>().send(Placement {
        floating: true,
        on_top: true,
    });
    cx.simulate_resize(320., 200.);
    cx.run_until_parked();
    let key = mic_key(&cx);
    cx.simulate_media_state(key.clone(), status(MediaStatus::Busy));
    assert!(cx.has_text("Another app is using the microphone"));
    cx.simulate_click("huddle-microphone-retry");
    cx.run_until_parked();
    assert_ne!(mic_key(&cx), key, "a new piece");
}

/// A host without camera and microphone support: said once, no piece.
#[test]
fn a_host_without_media_says_so() {
    let mut cx = TestAppContext::new();
    cx.host().refuse::<CameraDevices>(
        view::methods::refusal::UNKNOWN_REQUEST,
        "this build has no camera or microphone",
    );
    cx.host().refuse::<MicrophoneDevices>(
        view::methods::refusal::UNKNOWN_REQUEST,
        "this build has no camera or microphone",
    );
    let _ticks = cx.host().stream::<ClockTicks>();
    let view = open(&mut cx);
    cx.update(&view, |view, _, cx| {
        view.prepare_entry(crate::entry::Intent::Private, cx)
    });
    cx.run_until_parked();
    assert!(cx.has_text("No camera or microphone in this build"));
    assert!(camera_piece(&cx).is_none() && mic_piece(&cx).is_none());
    assert!(!cx.has_text("Start a private huddle"));
}

/// A list the host has not answered yet says so: it is no empty list.
#[test]
fn a_list_not_answered_yet_says_so() {
    let (mut cx, _) = hosted();
    cx.host().never::<CameraDevices>();
    let view = open(&mut cx);
    cx.update(&view, |view, _, cx| {
        view.prepare_entry(crate::entry::Intent::Private, cx)
    });
    cx.run_until_parked();
    let picker = cx.interactivity("huddle-pick-camera");
    assert_eq!(picker.aria.label.as_deref(), Some("Camera"));
    assert!(!cx.has_text("System default"), "it names none yet");
    cx.simulate_click("huddle-pick-camera");
    assert!(cx.is_reading("Looking for devices"));
    assert!(!cx.has_text("None found"));
    assert!(disabled(&cx, "huddle-menu-0"));
}

/// An empty list is no word that there is none: a browser names no device before it may use one.
/// Every place that speaks of the microphone goes by what the device told.
#[test]
fn that_there_is_no_microphone_is_the_microphones_to_tell() {
    let (mut cx, _) = hosted();
    cx.host()
        .handle::<MicrophoneDevices>(|()| Ok(AudioDevices::default()));
    let view = open(&mut cx);
    cx.update(&view, |view, _, cx| {
        view.prepare_entry(crate::entry::Intent::Private, cx)
    });
    cx.run_until_parked();
    let picked = |cx: &mut TestAppContext| {
        cx.simulate_click("huddle-pick-microphone");
        cx.run_until_parked();
        let picker = cx
            .interactivity("huddle-pick-microphone")
            .aria
            .label
            .clone();
        let row = seen_in(cx, "huddle-menu-0");
        let is_checked = toggled(cx, "huddle-menu-0") == Some(true);
        cx.simulate_key_down("huddle-menu", "escape");
        cx.run_until_parked();
        (picker.expect("the picker's name"), row, is_checked)
    };
    cx.simulate_click("huddle-mic");
    cx.run_until_parked();
    let (picker, row, is_checked) = picked(&mut cx);
    assert_eq!(picker, "Microphone: System default");
    assert_eq!(row, ["System default"]);
    assert!(is_checked);
    assert!(cx.has_text("Unmute to test your microphone."));
    cx.simulate_click("huddle-mic");
    cx.run_until_parked();
    let first = mic_key(&cx);
    cx.simulate_media_state(first.clone(), status(MediaStatus::NoDevice));
    let (picker, row, is_checked) = picked(&mut cx);
    assert_eq!(picker, "Microphone: None found");
    assert_eq!(row, ["None found"]);
    assert!(!is_checked);
    cx.simulate_click("huddle-microphone-retry");
    cx.run_until_parked();
    let again = mic_key(&cx);
    assert_ne!(again, first, "a new piece, which has told nothing yet");
    let (picker, row, is_checked) = picked(&mut cx);
    assert_eq!(picker, "Microphone: None found");
    assert_eq!(row, ["None found"]);
    assert!(!is_checked);
    cx.simulate_media_state(again, live("Built-in Microphone"));
    let (picker, ..) = picked(&mut cx);
    assert_ne!(picker, "Microphone: None found");
}

/// Two devices of one name are told apart by their ids' ends.
#[test]
fn a_shared_name_shows_its_id() {
    let devices = [
        audio(
            "alsa:plughw:CARD=Loopback,DEV=0",
            "Loopback PCM",
            false,
            AudioKind::Other,
        ),
        audio(
            "alsa:plughw:CARD=Loopback,DEV=1",
            "Loopback PCM",
            false,
            AudioKind::Other,
        ),
        audio("alsa:default", "System default", true, AudioKind::Other),
        audio(
            "alsa:hw:CARD=USBAudioInterface,DEV=0",
            "USB Audio",
            false,
            AudioKind::Other,
        ),
        audio(
            "alsa:hw:CARD=USBAudioInterface,DEV=1",
            "USB Audio",
            false,
            AudioKind::Other,
        ),
    ];
    assert_eq!(
        crate::twin(&devices, &devices[1]).as_deref(),
        Some("CARD=Loopback,DEV=1")
    );
    assert_eq!(crate::twin(&devices, &devices[2]), None);
    // past 20 characters, its last 19 after an ellipsis
    assert_eq!(
        crate::twin(&devices, &devices[4]).as_deref(),
        Some("\u{2026}udioInterface,DEV=1")
    );
}

// ---------- the float ----------

/// The ids from the root down to the one node of `kind`, each named
/// ancestor's: the path the host keys a piece's device by.
fn path_to(cx: &TestAppContext, piece: fn(&Node) -> bool) -> Option<Vec<String>> {
    fn down(node: &Node, piece: fn(&Node) -> bool, path: &mut Vec<String>) -> bool {
        let named = node.identity().and_then(|id| id.name().map(str::to_owned));
        if let Some(name) = &named {
            path.push(name.clone());
        }
        if piece(node) || node.children().iter().any(|child| down(child, piece, path)) {
            return true;
        }
        if named.is_some() {
            path.pop();
        }
        false
    }
    let mut path = Vec::new();
    down(cx.root(), piece, &mut path).then_some(path)
}

fn is_camera(node: &Node) -> bool {
    matches!(node, Node::Camera { .. })
}

fn is_microphone(node: &Node) -> bool {
    matches!(node, Node::Microphone { .. })
}

fn toggled(cx: &TestAppContext, id: &str) -> Option<bool> {
    cx.interactivity(id)
        .aria
        .toggled
        .map(|toggled| toggled == view::accesskit::Toggled::True)
}

/// Joined, the host saying the pane floats on top, the float's size.
fn floated(
    cx: &mut TestAppContext,
    (width, height): (f32, f32),
) -> view::testing::StreamSender<HostPlacement> {
    let placement = cx.host().stream::<HostPlacement>();
    cx.simulate_click("huddle-join");
    cx.run_until_parked();
    placement.send(Placement {
        floating: true,
        on_top: true,
    });
    cx.simulate_resize(width, height);
    cx.run_until_parked();
    placement
}

#[test]
fn join_floats_and_leave_finishes_the_visit() {
    let mut cx = call::checking_for_return();
    cx.simulate_click("huddle-join");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<HostFloat>(), [FLOAT]);
    assert_eq!(
        FLOAT,
        Float {
            width: 320,
            height: 200,
            min_width: 240,
            min_height: 150,
            on_top: true
        }
    );
    assert_eq!(
        cx.host().requests::<HostTitle>().last().map(String::as_str),
        Some("Just you")
    );
    assert!(cx.host().requests::<HostUnfloat>().is_empty());
    cx.simulate_click("huddle-leave");
    assert_eq!(cx.host().requests::<HostNavigate>(), [Navigation::Done]);
    assert!(cx.host().requests::<HostUnfloat>().is_empty());
    assert!(cx.find("huddle-entry").is_some());
    assert!(camera_piece(&cx).is_none());
    assert!(mic_piece(&cx).is_none());
}

#[test]
fn leave_in_the_float_finishes_the_visit_too() {
    let (mut cx, ..) = opened();
    let _placement = floated(&mut cx, (320., 200.));
    cx.simulate_click("huddle-leave");
    assert_eq!(cx.host().requests::<HostNavigate>(), [Navigation::Done]);
    assert!(cx.host().requests::<HostUnfloat>().is_empty());
    assert!(mic_piece(&cx).is_none());
}

#[test]
fn leave_still_returns_the_float_on_hosts_before_done() {
    let (mut cx, _ticks) = hosted();
    cx.host().handle::<HostMethods>(|()| {
        Ok(Hosted {
            level: view::wire::DONE_LEVEL - 1,
            kinds: view::methods::ALL
                .iter()
                .map(|kind| (*kind).to_owned())
                .collect(),
        })
    });
    let view = open(&mut cx);
    cx.update(&view, |view, _, cx| {
        view.prepare_entry(crate::entry::Intent::Private, cx)
    });
    cx.run_until_parked();
    let _placement = floated(&mut cx, (320., 200.));
    cx.simulate_click("huddle-leave");
    assert!(cx.host().requests::<HostNavigate>().is_empty());
    assert_eq!(cx.host().requests::<HostUnfloat>().len(), 1);
}

/// Below 480 by 320 the room is one tile: the picture covering it,
/// mirrored, and one row of controls over its foot, always shown, each
/// named; the room's bar and its solo line are gone. The pieces keep the
/// paths they had in the room, so the float's move opens no device again
/// (the microphone stays open; the camera does not blink).
#[test]
fn the_float_is_one_tile_with_its_controls_and_the_pieces_stay() {
    let mut cx = call::checking_for_return();
    let placement = cx.host().stream::<HostPlacement>();
    cx.simulate_click("huddle-join");
    cx.run_until_parked();
    let room = (path_to(&cx, is_camera), path_to(&cx, is_microphone));
    assert!(room.0.is_some() && room.1.is_some());
    assert!(cx.find("huddle-bar").is_some());
    placement.send(Placement {
        floating: true,
        on_top: true,
    });
    for size in [(320., 200.), (240., 150.)] {
        cx.simulate_resize(size.0, size.1);
        cx.run_until_parked();
        assert!(cx.find("huddle-bar").is_none(), "{size:?}: no bar");
        assert!(cx.find("huddle-solo").is_none(), "{size:?}: no solo line");
        assert!(cx.find("huddle-float-strip").is_some());
        for (id, name) in [
            ("huddle-mic", "Microphone"),
            ("huddle-camera", "Camera"),
            ("huddle-leave", "Leave"),
            ("huddle-pin", "Keep on top"),
            ("huddle-back", "Back to the full window"),
        ] {
            assert_eq!(
                cx.interactivity(id).aria.label.as_deref(),
                Some(name),
                "{size:?}"
            );
        }
        assert_eq!(toggled(&cx, "huddle-pin"), Some(true));
        let (_, _, mirror, fit) = camera_piece(&cx).unwrap();
        assert_eq!((mirror, fit), (true, ImageObjectFit::Cover));
        assert_eq!(
            (path_to(&cx, is_camera), path_to(&cx, is_microphone)),
            room,
            "{size:?}: the pieces moved"
        );
    }
    // sized up to 480 by 320 and more: the room again, pin and back in its bar
    cx.simulate_resize(480., 320.);
    cx.run_until_parked();
    assert!(cx.find("huddle-bar").is_some());
    assert!(cx.find("huddle-float-strip").is_none());
    assert_eq!(toggled(&cx, "huddle-pin"), Some(true));
    assert!(cx.find("huddle-back").is_some());
    assert_eq!((path_to(&cx, is_camera), path_to(&cx, is_microphone)), room);
}

/// The pin lets the float among the other windows and back (a float while
/// floating: the host applies on-top alone), and follows what the host
/// says, the Window menu's Keep on Top included. Back returns the pane to
/// the desk with the call going on, where the bar's pin floats it again.
#[test]
fn the_pin_and_back() {
    let mut cx = call::checking_for_return();
    let placement = floated(&mut cx, (320., 200.));
    cx.simulate_click("huddle-pin");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<HostFloat>().last(),
        Some(&Float {
            on_top: false,
            ..FLOAT
        })
    );
    assert_eq!(
        toggled(&cx, "huddle-pin"),
        Some(true),
        "until the host says"
    );
    placement.send(Placement {
        floating: true,
        on_top: false,
    });
    cx.run_until_parked();
    assert_eq!(toggled(&cx, "huddle-pin"), Some(false));
    cx.simulate_click("huddle-pin");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<HostFloat>().last(), Some(&FLOAT));
    // the Window menu's Keep on Top
    placement.send(Placement {
        floating: true,
        on_top: true,
    });
    cx.run_until_parked();
    assert_eq!(toggled(&cx, "huddle-pin"), Some(true));

    cx.simulate_click("huddle-back");
    assert!(cx.host().requests::<HostNavigate>().is_empty());
    assert_eq!(cx.host().requests::<HostUnfloat>().len(), 1);
    placement.send(Placement::default());
    cx.simulate_resize(768., 500.);
    cx.run_until_parked();
    assert!(cx.has_text("00:00 · only you"), "still in the room");
    assert!(cx.find("huddle-back").is_none());
    assert_eq!(
        cx.interactivity("huddle-pin").aria.label.as_deref(),
        Some("Float this window")
    );
    assert_eq!(toggled(&cx, "huddle-pin"), Some(false));
    let asked = cx.host().requests::<HostFloat>().len();
    cx.simulate_click("huddle-pin");
    cx.run_until_parked();
    let floats = cx.host().requests::<HostFloat>();
    assert_eq!((floats.len(), floats.last()), (asked + 1, Some(&FLOAT)));
}

/// Wayland keeps no window on top: the host floats the pane and says
/// `on_top: false`. The float has no pin then, says so once in a line
/// over the strip, closed by its own close or the next press; back stays.
#[test]
fn wayland_floats_with_no_pin_and_says_so_once() {
    let mut cx = call::checking_for_return();
    cx.host().handle::<HostFloat>(|_| {
        Ok(Placement {
            floating: true,
            on_top: false,
        })
    });
    let placement = floated(&mut cx, (240., 150.));
    placement.send(Placement {
        floating: true,
        on_top: false,
    });
    cx.run_until_parked();
    assert!(cx.has_text("Wayland: no keep-on-top here."));
    assert!(cx.find("huddle-pin").is_none(), "no pin");
    assert!(cx.find("huddle-back").is_some());
    cx.simulate_click("huddle-no-keep-on-top-close");
    assert!(!cx.has_text("Wayland: no keep-on-top here."));
    // once per float: back, then float again from the desk's pin
    cx.simulate_click("huddle-back");
    placement.send(Placement::default());
    cx.simulate_resize(768., 500.);
    cx.run_until_parked();
    cx.simulate_click("huddle-pin");
    cx.run_until_parked();
    placement.send(Placement {
        floating: true,
        on_top: false,
    });
    cx.simulate_resize(320., 200.);
    cx.run_until_parked();
    assert!(cx.has_text("Wayland: no keep-on-top here."));
    cx.simulate_click("huddle-mic");
    assert!(
        !cx.has_text("Wayland: no keep-on-top here."),
        "the next press"
    );
}

/// A host that cannot float a pane (a phone) answers none of the float's
/// requests, `host.placement` refused `unknown_request` at subscribe: Join
/// keeps the view where it is, asking no float, the room has no pin or
/// back at any size, and Leave asks no unfloat.
#[test]
fn a_host_that_cannot_float_keeps_the_room_in_place() {
    let (mut cx, _ticks) = hosted();
    let floats = [HostFloat::KIND, HostUnfloat::KIND, HostPlacement::KIND];
    let kinds = view::methods::ALL
        .iter()
        .filter(|kind| !floats.contains(kind));
    let phone = Hosted {
        level: view::wire::DONE_LEVEL - 1,
        kinds: kinds.map(|kind| (*kind).to_owned()).collect(),
    };
    cx.host().handle::<HostMethods>(move |()| Ok(phone.clone()));
    let unknown = view::methods::refusal::UNKNOWN_REQUEST;
    cx.host().refuse::<HostPlacement>(unknown, "no float here");
    cx.host().refuse::<HostFloat>(unknown, "no float here");
    cx.host().refuse::<HostUnfloat>(unknown, "no float here");
    let view = open(&mut cx);
    cx.update(&view, |view, _, cx| {
        view.prepare_entry(crate::entry::Intent::Private, cx)
    });
    cx.run_until_parked();
    cx.simulate_click("huddle-join");
    cx.run_until_parked();
    assert!(cx.has_text("00:00 · only you"), "in the room");
    assert!(
        cx.host().requests::<HostFloat>().is_empty(),
        "no float asked"
    );
    for size in [(768., 500.), (320., 200.)] {
        cx.simulate_resize(size.0, size.1);
        cx.run_until_parked();
        assert!(cx.find("huddle-pin").is_none(), "{size:?}: no pin");
        assert!(cx.find("huddle-back").is_none(), "{size:?}: no back");
    }
    assert!(cx.find("older-host").is_none(), "{:?}", cx.texts());
    cx.simulate_click("huddle-leave");
    assert!(cx.find("huddle-entry").is_some());
    assert!(camera_piece(&cx).is_none());
    assert!(mic_piece(&cx).is_none());
    assert!(
        cx.host().requests::<HostUnfloat>().is_empty(),
        "no unfloat asked"
    );
}

/// The float's states, alone: muted (the strip's microphone off, the
/// chip's mark), speaking (the ring and the chip's mark), the camera off
/// (your avatar, no picture), and a camera that went away (its card as one
/// row, Try again opening a new piece).
#[test]
fn the_float_says_muted_speaking_off_and_gone() {
    let (mut cx, ..) = opened();
    let _placement = floated(&mut cx, (320., 200.));
    let key = mic_key(&cx);
    cx.simulate_media_state(
        key.clone(),
        MediaState {
            speaking: true,
            ..live("Built-in Microphone")
        },
    );
    assert_eq!(
        cx.interactivity("huddle-mark-speaking")
            .aria
            .label
            .as_deref(),
        Some("Speaking")
    );
    cx.simulate_click("huddle-mic");
    assert!(mic_piece(&cx).is_none(), "muted: the microphone let go");
    assert_eq!(toggled(&cx, "huddle-mic"), Some(false));
    assert_eq!(
        cx.interactivity("huddle-mic").aria.label.as_deref(),
        Some("Microphone")
    );
    assert!(cx.find("huddle-mark-muted").is_some());
    let (first, ..) = camera_piece(&cx).unwrap();
    cx.simulate_media_state(first.clone(), status(MediaStatus::Gone));
    assert!(cx.has_text("The camera went away"));
    assert!(camera_piece(&cx).is_none(), "a vanished camera is let go");
    cx.simulate_click("huddle-camera-retry");
    cx.run_until_parked();
    assert_ne!(camera_piece(&cx).unwrap().0, first, "a new piece");
    cx.simulate_click("huddle-camera");
    assert!(camera_piece(&cx).is_none());
    assert_eq!(toggled(&cx, "huddle-camera"), Some(false));
    assert_eq!(
        cx.interactivity("huddle-camera").aria.label.as_deref(),
        Some("Camera")
    );
}

fn bar_words(cx: &TestAppContext) -> [(&'static str, &'static str); 3] {
    let link = match cx.find("huddle-start").is_some() {
        true => ("huddle-start", "Start a call"),
        false => ("huddle-copy-link", "Copy link"),
    };
    [("huddle-invite", "Invite"), link, ("huddle-leave", "Leave")]
}

#[test]
fn a_narrow_bar_drops_its_words_and_keeps_the_clock_the_count_and_the_pin() {
    let mut cx = call::checking_for_return();
    cx.simulate_click("huddle-join");
    cx.run_until_parked();
    let worded = bar_words(&cx);
    for (_, word) in worded {
        assert!(cx.has_text(word), "{word}: {:?}", cx.texts());
    }
    cx.simulate_bounds("huddle-bar-title-at", (0., 452.), (110., 48.));
    cx.simulate_bounds("huddle-bar-controls-at", (130., 452.), (560., 48.));
    cx.simulate_bounds("huddle-bar-people-at", (700., 452.), (130., 48.));
    cx.simulate_bounds("huddle-bar-at", (0., 452.), (514., 48.));
    cx.run_until_parked();
    for (id, word) in worded {
        assert!(!cx.has_text(word), "{word}: {:?}", cx.texts());
        assert_eq!(cx.interactivity(id).aria.label.as_deref(), Some(word));
    }
    for id in ["huddle-clock", "huddle-count", "huddle-pin"] {
        assert!(cx.find(id).is_some(), "{id}");
    }
    cx.simulate_bounds("huddle-bar-controls-at", (130., 452.), (300., 48.));
    cx.simulate_bounds("huddle-bar-at", (0., 452.), (799., 48.));
    cx.run_until_parked();
    assert!(
        !cx.has_text("Leave"),
        "short of the 800 the worded bar needed"
    );
    cx.simulate_bounds("huddle-bar-at", (0., 452.), (800., 48.));
    cx.run_until_parked();
    for (_, word) in worded {
        assert!(cx.has_text(word), "{word}: {:?}", cx.texts());
    }
}

#[test]
fn a_bar_whose_people_were_never_in_view_still_drops_its_words() {
    let (mut cx, ..) = opened();
    cx.simulate_click("huddle-join");
    cx.run_until_parked();
    cx.simulate_bounds("huddle-bar-at", (0., 452.), (514., 48.));
    cx.simulate_bounds("huddle-bar-title-at", (0., 452.), (110., 48.));
    cx.simulate_bounds("huddle-bar-controls-at", (110., 452.), (560., 48.));
    cx.run_until_parked();
    assert!(!cx.has_text("Leave"), "{:?}", cx.texts());
}

#[test]
fn your_picture_in_the_check_follows_a_dragged_window_with_nothing_built() {
    let (mut cx, ..) = opened();
    let renders = cx.renders();
    let size = |cx: &TestAppContext| cx.style("huddle-preview").size.clone();
    let before = size(&cx);
    cx.simulate_resize(900., 700.);
    let after = size(&cx);
    assert_ne!((before.width, before.height), (after.width, after.height));
    assert_eq!(cx.renders(), renders);
}

/// A window made smaller is drawn before the view hears its size: the picture stays in its column.
#[test]
fn your_picture_in_the_check_is_never_wider_than_its_column() {
    let (cx, ..) = opened();
    let style = cx.style("huddle-preview");
    assert_eq!(style.max_size.width, Some(view::relative(1.).into()));
    assert_eq!(style.size.height, None, "as tall as its width makes it");
    assert_eq!(style.aspect_ratio, Some(16. / 9.));
}

fn in_a_small_window() -> TestAppContext {
    let (mut cx, ..) = opened();
    cx.simulate_click("huddle-join");
    cx.host().stream::<HostPlacement>().send(Placement {
        floating: true,
        on_top: true,
    });
    cx.simulate_resize(320., 200.);
    cx.run_until_parked();
    cx
}

/// The marks beside your name come and go, and the controls between the two sides stay where they are.
#[test]
fn the_small_windows_controls_have_an_equal_side_each() {
    let cx = in_a_small_window();
    let strip = cx.node("huddle-float-strip").children();
    let grows = |node: Option<&Node>| {
        let style = node.and_then(Node::style).map(|style| &cx.styles()[style]);
        style.map(|style| (style.flex_grow, style.flex_basis))
    };
    let side = grows(strip.first());
    assert!(side.is_some_and(|(grow, _)| grow == Some(1.)), "{side:?}");
    assert_eq!(grows(strip.last()), side);
}

#[test]
fn what_the_small_window_says_stands_line_under_line() {
    let mut cx = in_a_small_window();
    let (camera, ..) = camera_piece(&cx).unwrap();
    cx.simulate_media_state(camera, status(MediaStatus::Gone));
    let microphone = mic_key(&cx);
    cx.simulate_media_state(microphone, status(MediaStatus::Busy));
    for line in [
        "huddle-camera-trouble",
        "huddle-microphone-trouble",
        "huddle-no-call",
    ] {
        let style = cx.style(line);
        assert_eq!(style.position, None, "{line} takes its room of the others");
        assert_eq!(style.inset.bottom, None, "{line}");
    }
}

/// The trouble a small window says stands over the picture: it closes, the
/// device kept off, and its control starts it again.
#[test]
fn a_device_in_trouble_in_the_small_window_can_be_kept_off() {
    let mut cx = in_a_small_window();
    let microphone = mic_key(&cx);
    cx.simulate_media_state(microphone.clone(), status(MediaStatus::NoDevice));
    let line = format!("{:?}", cx.find("huddle-microphone-trouble"));
    assert!(line.contains("icons/mic-off.svg"), "{line}");
    cx.simulate_click("huddle-microphone-off");
    cx.run_until_parked();
    assert!(cx.find("huddle-microphone-trouble").is_none());
    assert_eq!(toggled(&cx, "huddle-mic"), Some(false));
    assert!(mic_piece(&cx).is_none());
    cx.simulate_click("huddle-mic");
    cx.run_until_parked();
    assert_ne!(mic_key(&cx), microphone, "a new piece");
}

#[test]
fn a_small_window_with_no_call_says_that_none_is_on() {
    let cx = in_a_small_window();
    assert!(cx.has_text("No call is on."), "{:?}", cx.texts());
}

#[test]
fn your_picture_stands_on_black_only_once_it_is_drawn() {
    let mut cx = in_a_small_window();
    let ground = |cx: &TestAppContext| cx.style("huddle-tile-you").background.clone();
    let not_yet = ground(&cx);
    let (camera, ..) = camera_piece(&cx).unwrap();
    let runs = MediaState {
        picture: None,
        ..live("Front Camera")
    };
    cx.simulate_media_state(camera.clone(), runs);
    assert_eq!(ground(&cx), not_yet, "it runs, and nothing is drawn of it");
    cx.simulate_media_state(camera, live("Front Camera"));
    let once_live = ground(&cx);
    assert_eq!(
        once_live,
        view::StyleRefinement::default()
            .bg(crate::look::black())
            .background
    );
    assert_ne!(not_yet, once_live);
}
