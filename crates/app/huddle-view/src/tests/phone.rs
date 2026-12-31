//! The phone's design (`ui/phone/`), as the phone boards draw it: each
//! state of the check and of the room, and each action, under a finger at
//! 390 wide. The sweep holds them all at 360, 390 and 430.
use super::*;
use crate::words::{self, Device};

/// A phone's host: a front and a back camera, its microphone, and three
/// routes (the loudspeaker, a huddle's default; AirPods; the earpiece).
/// It would float a pane if asked: the phone's tree never asks.
fn phone_host() -> (TestAppContext, StreamSender<ClockTicks>) {
    phone_routes(vec![
        audio("speaker", "Speaker", true, AudioKind::Speaker),
        audio("airpods", "AirPods Pro", false, AudioKind::Headphones),
        audio(
            "earpiece",
            "Phone (hold to your ear)",
            false,
            AudioKind::Earpiece,
        ),
    ])
}

/// A phone whose host lists `outputs` as its routes.
fn phone_routes(outputs: Vec<AudioDevice>) -> (TestAppContext, StreamSender<ClockTicks>) {
    let cx = TestAppContext::new();
    cx.host().handle::<HostNavigate>(|_| Ok(()));
    cx.host().handle::<CameraDevices>(|()| {
        Ok(vec![
            camera("front", "Front Camera", true, Facing::Front),
            camera("back", "Back Camera", false, Facing::Back),
        ])
    });
    cx.host().handle::<MicrophoneDevices>(move |()| {
        Ok(AudioDevices {
            inputs: vec![audio("mic", "Phone microphone", true, AudioKind::Other)],
            outputs: outputs.clone(),
        })
    });
    cx.host().handle::<HostFloat>(|float| {
        Ok(Placement {
            floating: true,
            on_top: float.on_top,
        })
    });
    let ticks = cx.host().stream::<ClockTicks>();
    (cx, ticks)
}

/// The view open on [`phone_host`], under a finger, 390 by 844.
fn phone() -> (TestAppContext, StreamSender<ClockTicks>) {
    opened_on_phone(phone_host())
}

/// The view open on `host`, under a finger, 390 by 844.
fn opened_on_phone(
    (mut cx, ticks): (TestAppContext, StreamSender<ClockTicks>),
) -> (TestAppContext, StreamSender<ClockTicks>) {
    let view = open(&mut cx);
    cx.update(&view, |view, _, cx| {
        view.prepare_entry(crate::entry::Intent::Private, cx)
    });
    cx.run_until_parked();
    on_phone(&mut cx);
    (cx, ticks)
}

fn on_phone(cx: &mut TestAppContext) {
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
}

/// Both pieces live: the camera's picture drawn, the microphone's level
/// moving.
fn live_pieces(cx: &mut TestAppContext) {
    camera_opens(cx, "Front Camera");
    let mic = mic_key(cx);
    cx.simulate_media_state(mic.clone(), live("Phone microphone"));
}

/// The camera's picture drawn, so the flip stands over it.
fn camera_opens(cx: &mut TestAppContext, name: &str) {
    let (camera, ..) = camera_piece(cx).expect("a camera piece");
    cx.simulate_media_state(camera, live(name));
}

/// The route row `name` picked in the sound sheet.
fn route(cx: &mut TestAppContext, name: &str) {
    cx.simulate_click("huddle-sound");
    cx.run_until_parked();
    cx.simulate_click(name);
}

fn has_all(cx: &TestAppContext, texts: &[&str]) {
    for text in texts {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
}

/// The sweep: every board's state, every frame audited and fitted at each
/// phone width.
#[test]
fn sweep() {
    let (mut cx, _ticks) = phone();
    view::testing::sweep(&mut cx, |cx| {
        // board 10: the check, live; board 12: the sheet, AirPods and the
        // live loop through them, then the speaker again
        live_pieces(cx);
        cx.simulate_click("huddle-sound");
        cx.simulate_click("huddle-sound-1");
        let mic = mic_key(cx);
        cx.simulate_media_state(mic.clone(), live("AirPods Pro"));
        cx.simulate_click("huddle-monitor");
        route(cx, "huddle-sound-0");
        // recording, playing it back
        let mic = mic_key(cx);
        for playback in [Playback::Recording, Playback::Playing, Playback::Idle] {
            cx.simulate_media_state(
                mic.clone(),
                MediaState {
                    playback,
                    ..live("Phone microphone")
                },
            );
        }
        // board 11: the camera off and muted; the back camera
        cx.simulate_click("huddle-camera");
        cx.simulate_click("huddle-mic");
        cx.simulate_click("huddle-camera");
        cx.simulate_click("huddle-mic");
        camera_opens(cx, "Front Camera");
        cx.simulate_click("huddle-flip");
        camera_opens(cx, "Back Camera");
        cx.simulate_click("huddle-flip");
        // boards 20 and 21: the camera asking, then each trouble
        for status in [
            MediaStatus::Denied,
            MediaStatus::Busy,
            MediaStatus::Gone,
            MediaStatus::NoDevice,
            MediaStatus::Failed,
        ] {
            let (camera, ..) = camera_piece(cx).expect("a camera piece");
            cx.simulate_media_state(
                camera.clone(),
                MediaState {
                    status,
                    opens_settings: true,
                    ..Default::default()
                },
            );
            cx.simulate_click("huddle-camera-retry");
            cx.run_until_parked();
        }
        // board 21: the microphone refused (Open Settings and Try again
        // under the route), then missing (Try again, join without it)
        for status in [MediaStatus::Denied, MediaStatus::NoDevice] {
            let mic = mic_key(cx);
            cx.simulate_media_state(
                mic.clone(),
                MediaState {
                    status,
                    opens_settings: true,
                    ..Default::default()
                },
            );
            cx.simulate_click("huddle-microphone-retry");
            cx.run_until_parked();
        }
        // board 30: the room, speaking, muted with the camera off, the
        // microphone in trouble, the sheet over it
        live_pieces(cx);
        cx.simulate_click("huddle-join");
        let mic = mic_key(cx);
        cx.simulate_media_state(
            mic.clone(),
            MediaState {
                speaking: true,
                ..live("Phone microphone")
            },
        );
        cx.simulate_click("huddle-camera");
        cx.simulate_click("huddle-mic");
        cx.simulate_click("huddle-camera");
        cx.simulate_click("huddle-mic");
        // the camera in trouble in the room: its card over the tile
        for status in [MediaStatus::Denied, MediaStatus::NoDevice] {
            let (camera, ..) = camera_piece(cx).expect("a camera piece");
            cx.simulate_media_state(
                camera.clone(),
                MediaState {
                    status,
                    opens_settings: true,
                    ..Default::default()
                },
            );
            cx.simulate_click("huddle-camera-retry");
            cx.run_until_parked();
        }
        let mic = mic_key(cx);
        cx.simulate_media_state(
            mic.clone(),
            MediaState {
                status: MediaStatus::Denied,
                opens_settings: true,
                ..Default::default()
            },
        );
        cx.simulate_click("huddle-microphone-retry");
        cx.simulate_click("huddle-sound");
        cx.simulate_back();
        cx.simulate_click("huddle-leave");
        assert!(camera_piece(cx).is_none());
        cx.simulate_click("huddle-check-private");
    });
}

/// A build without camera and microphone, at each phone width: one empty
/// state under the title, no Join.
#[test]
fn a_build_without_media_says_so() {
    let mut cx = TestAppContext::new();
    let unknown = view::methods::refusal::UNKNOWN_REQUEST;
    cx.host().refuse::<CameraDevices>(unknown, "no camera here");
    cx.host()
        .refuse::<MicrophoneDevices>(unknown, "no microphone here");
    let _ticks = cx.host().stream::<ClockTicks>();
    let view = open(&mut cx);
    cx.update(&view, |view, _, cx| {
        view.prepare_entry(crate::entry::Intent::Private, cx)
    });
    cx.run_until_parked();
    view::testing::sweep(&mut cx, |cx| {
        assert!(cx.find("huddle-unsupported").is_some());
        assert!(cx.find("huddle-join").is_none());
    });
    has_all(
        &cx,
        &[
            "No camera or microphone in this build",
            "This copy of Ducktape was built without camera and microphone support, so a huddle \
             has nothing to carry. Install a full build.",
        ],
    );
}

/// The pointer picks the design, not the width: a finger gets the phone's
/// check on a wide window, a mouse the desktop's on a narrow one.
#[test]
fn the_pointer_picks_the_design_not_the_width() {
    let (mut cx, _ticks) = phone();
    cx.simulate_resize(820., 800.);
    assert!(cx.find("huddle-sound-row").is_some());
    assert!(cx.find("huddle-pick-camera").is_none());
    cx.simulate_touch(false);
    cx.simulate_resize(360., 800.);
    assert!(cx.find("huddle-sound-row").is_none());
    assert!(cx.find("huddle-pick-camera").is_some());
}

/// Opened: the front camera mirrored and covering its square, the
/// microphone naming no device (it follows the route), the Sound row
/// naming the route, and the words of board 10.
#[test]
fn the_check_opens_on_the_front_camera_and_the_speaker() {
    let (mut cx, _ticks) = phone();
    let (key, device, mirror, fit) = camera_piece(&cx).expect("a camera piece");
    assert_eq!((device, mirror, fit), (None, true, ImageObjectFit::Cover));
    cx.simulate_media_state(key, live("Front Camera"));
    let (_, input, output, monitor, _) = mic_piece(&cx).expect("a microphone piece");
    assert_eq!((input, output, monitor), (None, None, false));
    assert_eq!(
        cx.interactivity("huddle-sound").aria.label.as_deref(),
        Some("Sound: Speaker")
    );
    has_all(
        &cx,
        &[
            "Start a private huddle",
            "Check your camera and microphone",
            "You",
            "\u{b7} mirrored",
            "Sound",
            "Speaker",
            "Test",
            "Record 5 s and play back",
            "Hear how you sound to others.",
            "Hear myself live",
            "Picture",
            "Mirror my picture",
            "Front camera only; the back camera is never mirrored.",
        ],
    );
    assert_eq!(
        cx.interactivity("huddle-flip").aria.label.as_deref(),
        Some("Switch to the back camera")
    );
}

/// A recording's countdown stands apart from the words before it, as on a
/// wide window.
#[test]
fn a_countdown_stands_apart_from_its_words() {
    let (mut cx, _ticks) = phone();
    let mic = mic_key(&cx);
    cx.simulate_media_state(mic.clone(), live("Phone microphone"));
    cx.simulate_click("huddle-record");
    let recording = MediaState {
        playback: Playback::Recording,
        ..live("Phone microphone")
    };
    cx.simulate_media_state(mic, recording);
    has_all(&cx, &["Recording… say something \u{b7}\u{a0}", "0:05"]);
}

/// The flip turns to the camera on the other side and back; the back
/// camera is never mirrored, and the mirror stands still while it is in
/// use.
#[test]
fn the_flip_turns_to_the_other_side_and_the_back_is_never_mirrored() {
    let (mut cx, _ticks) = phone();
    camera_opens(&mut cx, "Front Camera");
    cx.simulate_click("huddle-flip");
    let (_, device, mirror, _) = camera_piece(&cx).unwrap();
    assert_eq!((device.as_deref(), mirror), (Some("back"), false));
    camera_opens(&mut cx, "Back Camera");
    assert!(!cx.has_text("\u{b7} mirrored"));
    assert!(disabled(&cx, "huddle-mirror"), "the back is never mirrored");
    assert_eq!(
        cx.interactivity("huddle-flip").aria.label.as_deref(),
        Some("Switch to the front camera")
    );
    cx.simulate_click("huddle-flip");
    let (_, device, mirror, _) = camera_piece(&cx).unwrap();
    assert_eq!((device.as_deref(), mirror), (Some("front"), true));
    assert!(!disabled(&cx, "huddle-mirror"));
}

/// No flip where the host lists no camera on the other side, and none
/// while the camera is off (it stands still) or in trouble (it goes).
#[test]
fn the_flip_shows_only_with_a_front_and_a_back_camera() {
    let (mut cx, _ticks) = phone_host();
    cx.host().handle::<CameraDevices>(|()| {
        Ok(vec![
            camera("front", "Front Camera", true, Facing::Front),
            camera("usb", "USB Camera", false, Facing::External),
        ])
    });
    let view = open(&mut cx);
    cx.update(&view, |view, _, cx| {
        view.prepare_entry(crate::entry::Intent::Private, cx)
    });
    cx.run_until_parked();
    on_phone(&mut cx);
    camera_opens(&mut cx, "Front Camera");
    assert!(cx.find("huddle-flip").is_none());

    let (mut cx, _ticks) = phone();
    cx.simulate_click("huddle-camera");
    assert!(disabled(&cx, "huddle-flip"), "the camera is off");
    cx.simulate_click("huddle-camera");
    let (camera, ..) = camera_piece(&cx).unwrap();
    cx.simulate_media_state(camera.clone(), status(MediaStatus::Busy));
    assert!(
        cx.find("huddle-flip").is_none(),
        "a card says what is wrong"
    );
}

/// The sound sheet lists the routes as the host does, the speaker in use
/// checked; a pick plays through it, closes the sheet, and the Sound row
/// names it.
#[test]
fn the_sound_sheet_lists_the_routes_and_picks_one() {
    let (mut cx, _ticks) = phone();
    cx.simulate_click("huddle-sound");
    has_all(
        &cx,
        &[
            "Play sound through",
            "AirPods Pro",
            "Phone (hold to your ear)",
            "The microphone follows: AirPods or a headset bring their own.",
        ],
    );
    assert_eq!(toggled(&cx, "huddle-sound-0"), Some(true));
    assert_eq!(toggled(&cx, "huddle-sound-1"), Some(false));
    assert_eq!(
        cx.interactivity("huddle-sound-0").role,
        Some(Role::MenuItemRadio)
    );
    cx.simulate_click("huddle-sound-1");
    assert!(cx.find("huddle-sound-sheet").is_none(), "closed");
    let (_, input, output, ..) = mic_piece(&cx).unwrap();
    assert_eq!((input, output.as_deref()), (None, Some("airpods")));
    assert_eq!(
        cx.interactivity("huddle-sound").aria.label.as_deref(),
        Some("Sound: AirPods Pro")
    );
}

#[test]
fn a_sound_route_picked_leaves_record_and_the_loop_ready() {
    let (mut cx, _ticks) = phone();
    live_pieces(&mut cx);
    assert!(!disabled(&cx, "huddle-record"));
    cx.simulate_click("huddle-sound");
    cx.simulate_click("huddle-sound-1");
    assert!(!disabled(&cx, "huddle-record"));
    assert!(!disabled(&cx, "huddle-monitor"));
}

/// The iPhone's host lists the loudspeaker, the route playing now and each
/// Bluetooth headset, never the earpiece: the sheet reads with the
/// loudspeaker alone (the simulator), and with AirPods playing it names
/// them in use, where the host lists them, and lets the live loop run
/// through them.
#[test]
fn the_sound_sheet_reads_with_the_iphones_routes() {
    let (mut cx, _ticks) = opened_on_phone(phone_routes(vec![speaker(true)]));
    live_pieces(&mut cx);
    assert_eq!(
        cx.interactivity("huddle-sound").aria.label.as_deref(),
        Some("Sound: Speaker")
    );
    cx.simulate_click("huddle-sound");
    assert_eq!(toggled(&cx, "huddle-sound-0"), Some(true));
    assert!(cx.find("huddle-sound-1").is_none(), "one route");

    let (mut cx, _ticks) = opened_on_phone(phone_routes(vec![speaker(false), airpods(true)]));
    live_pieces(&mut cx);
    assert_eq!(
        cx.interactivity("huddle-sound").aria.label.as_deref(),
        Some("Sound: AirPods Pro")
    );
    assert!(!disabled(&cx, "huddle-monitor"), "through the AirPods");
    cx.simulate_click("huddle-sound");
    has_all(&cx, &["Speaker", "AirPods Pro"]);
    assert_eq!(toggled(&cx, "huddle-sound-0"), Some(false));
    assert_eq!(toggled(&cx, "huddle-sound-1"), Some(true), "in use");
}

/// The routes stay as the host lists them: on an iPhone the route playing
/// is the default, and it moves to the one picked; listed first, the rows
/// would jump under the finger.
#[test]
fn the_routes_keep_their_places_when_the_route_playing_moves() {
    let (mut cx, _ticks) = opened_on_phone(phone_routes(vec![speaker(true), airpods(false)]));
    route(&mut cx, "huddle-sound-1");
    // the phone plays through the AirPods now, and lists them so
    cx.host().handle::<MicrophoneDevices>(|()| {
        Ok(AudioDevices {
            inputs: vec![audio("mic", "Phone microphone", true, AudioKind::Other)],
            outputs: vec![speaker(false), airpods(true)],
        })
    });
    cx.simulate_click("huddle-sound");
    cx.run_until_parked();
    assert_eq!(toggled(&cx, "huddle-sound-0"), Some(false), "the speaker");
    assert_eq!(toggled(&cx, "huddle-sound-1"), Some(true), "the AirPods");
}

/// The live loop never runs through the loudspeaker, picked or not: a
/// list read again whose route playing moved from the AirPods to the
/// loudspeaker (they were taken off) stops the loop at once, though the
/// switch was on and nothing was picked.
#[test]
fn the_live_loop_stops_when_the_route_playing_moves_to_the_speaker() {
    let (mut cx, _ticks) = opened_on_phone(phone_routes(vec![speaker(false), airpods(true)]));
    live_pieces(&mut cx);
    cx.simulate_click("huddle-monitor");
    assert!(mic_piece(&cx).unwrap().3, "looping through the AirPods");
    cx.host().handle::<MicrophoneDevices>(|()| {
        Ok(AudioDevices {
            inputs: vec![audio("mic", "Phone microphone", true, AudioKind::Other)],
            outputs: vec![speaker(true), airpods(false)],
        })
    });
    // opening the sheet reads the lists again
    cx.simulate_click("huddle-sound");
    cx.run_until_parked();
    cx.simulate_back();
    assert!(!mic_piece(&cx).unwrap().3, "never through the loudspeaker");
}

/// The host stopped the live loop before the phone read its routes again
/// (the AirPods were taken off): the switch turns off and stays off.
#[test]
fn a_live_loop_the_host_stopped_turns_its_switch_off() {
    let (mut cx, _ticks) = opened_on_phone(phone_routes(vec![speaker(false), airpods(true)]));
    live_pieces(&mut cx);
    cx.simulate_click("huddle-monitor");
    assert!(mic_piece(&cx).unwrap().3, "looping through the AirPods");
    let mic = mic_key(&cx);
    let stopped = MediaState {
        monitor_stopped: true,
        ..live("Phone microphone")
    };
    cx.simulate_media_state(mic.clone(), stopped);
    assert!(!mic_piece(&cx).unwrap().3, "the loop ends");
    assert_eq!(toggled(&cx, "huddle-monitor"), Some(false));
    cx.simulate_media_state(mic.clone(), live("Phone microphone"));
    assert!(!mic_piece(&cx).unwrap().3, "and stays off");
}

/// The loudspeaker route, `playing` or not.
fn speaker(playing: bool) -> AudioDevice {
    audio("speaker", "Speaker", playing, AudioKind::Speaker)
}

/// AirPods as a route, `playing` or not.
fn airpods(playing: bool) -> AudioDevice {
    audio("airpods", "AirPods Pro", playing, AudioKind::Headphones)
}

/// Through the loudspeaker the live loop howls: the phone refuses it and
/// says why. Through AirPods it may run, and says what it does.
#[test]
fn hear_myself_is_refused_through_the_speaker() {
    let (mut cx, _ticks) = phone();
    live_pieces(&mut cx);
    assert!(disabled(&cx, "huddle-monitor"), "the speaker howls");
    assert!(cx.has_text("Needs headphones: the speaker would howl."));
    route(&mut cx, "huddle-sound-1");
    let mic = mic_key(&cx);
    cx.simulate_media_state(mic.clone(), live("AirPods Pro"));
    assert!(!disabled(&cx, "huddle-monitor"));
    assert!(cx.has_text("Hear your own microphone as you speak."));
    cx.simulate_click("huddle-monitor");
    assert!(mic_piece(&cx).unwrap().3, "looping through the AirPods");
}

/// Which route plays is not known until the phone lists them: the line under
/// the loop keeps its room unseen, so no warning shows and goes and nothing
/// under it moves.
#[test]
fn the_line_under_hear_myself_is_unseen_until_the_routes_are_listed() {
    let host = phone_host();
    host.0.host().never::<MicrophoneDevices>();
    let (cx, _ticks) = opened_on_phone(host);
    let line = "huddle-monitor-row-line";
    let seen = |cx: &TestAppContext| cx.style(line).text.color.map(|color| color.a);
    assert_eq!(seen(&cx), Some(0.));
    assert!(disabled(&cx, "huddle-monitor"));
    let (cx, _ticks) = phone();
    assert_eq!(seen(&cx), Some(1.));
}

/// A route picked mid-loop ends the loop, as muting does: the new route
/// could be the loudspeaker.
#[test]
fn picking_a_route_ends_the_live_loop() {
    let (mut cx, _ticks) = phone();
    route(&mut cx, "huddle-sound-1");
    let mic = mic_key(&cx);
    cx.simulate_media_state(mic.clone(), live("AirPods Pro"));
    cx.simulate_click("huddle-monitor");
    assert!(mic_piece(&cx).unwrap().3);
    route(&mut cx, "huddle-sound-2");
    let mic = mic_key(&cx);
    cx.simulate_media_state(mic.clone(), live("Phone microphone"));
    assert!(!mic_piece(&cx).unwrap().3, "the loop ends");
    assert_eq!(toggled(&cx, "huddle-monitor"), Some(false));
}

/// Back closes the open sound sheet, then goes from the check to the
/// huddles; there and in the room it goes nowhere (the phone's own Back
/// leaves the view; Leave ends the room).
#[test]
fn back_closes_the_sound_sheet_then_goes_to_the_huddles_and_else_nowhere() {
    let (mut cx, _ticks) = phone();
    cx.simulate_click("huddle-sound");
    assert!(cx.find("huddle-sound-sheet").is_some());
    cx.simulate_back();
    assert!(cx.find("huddle-sound-sheet").is_none());
    assert!(cx.find("huddle-check").is_some());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("huddle-entry").is_some());
    assert_eq!(cx.back_handler(), None);
    cx.simulate_click("huddle-check-private");
    cx.run_until_parked();
    cx.simulate_click("huddle-join");
    assert_eq!(cx.back_handler(), None);
    cx.simulate_click("huddle-sound");
    cx.simulate_back();
    assert!(cx.find("huddle-sound-sheet").is_none());
    assert!(cx.find("huddle-bar").is_some(), "still in the room");
}

/// Join enters the room where the view is, with every pick kept, and
/// floats nothing, on a host that would float; Leave unfloats nothing.
/// The room counts its time and is honest about who is in it.
#[test]
fn join_in_place_and_finish_the_visit_without_floating() {
    let (mut cx, ticks) = phone();
    camera_opens(&mut cx, "Front Camera");
    cx.simulate_click("huddle-flip");
    cx.simulate_click("huddle-join");
    cx.run_until_parked();
    assert!(cx.host().requests::<HostFloat>().is_empty(), "no float");
    assert_eq!(
        cx.host().requests::<HostTitle>().last().map(String::as_str),
        Some("Just you")
    );
    has_all(
        &cx,
        &[
            "00:00 \u{b7} only you",
            "Only you are here. Invite someone, or start a call and share its link.",
        ],
    );
    assert!(cx.find("huddle-leave").is_some(), "Leave is in the bar");
    let (_, device, mirror, fit) = camera_piece(&cx).unwrap();
    assert_eq!(
        (device.as_deref(), mirror, fit),
        (Some("back"), false, ImageObjectFit::Cover)
    );
    ticks.send(());
    cx.run_until_parked();
    assert!(cx.has_text("00:01 \u{b7} only you"));
    cx.simulate_click("huddle-leave");
    assert_eq!(cx.host().requests::<HostNavigate>(), [Navigation::Done]);
    assert!(cx.host().requests::<HostUnfloat>().is_empty(), "no unfloat");
    assert!(camera_piece(&cx).is_none());
    assert!(mic_piece(&cx).is_none());
    cx.simulate_click("huddle-check-private");
    assert!(cx.has_text("Start a private huddle"));
    assert_eq!(camera_piece(&cx).unwrap().1.as_deref(), Some("back"));
}

/// Muting lets the microphone go on the check and in the room; in the
/// room speaking rings the tile and marks the chip, and the bar's
/// microphone is slashed on the danger fill while muted.
#[test]
fn the_room_shows_who_speaks_and_mute_lets_the_microphone_go() {
    let (mut cx, _ticks) = phone();
    cx.simulate_click("huddle-mic");
    assert!(mic_piece(&cx).is_none(), "muted on the check");
    assert!(disabled(&cx, "huddle-record"));
    cx.simulate_click("huddle-mic");
    cx.simulate_click("huddle-join");
    let mic = mic_key(&cx);
    cx.simulate_media_state(
        mic.clone(),
        MediaState {
            speaking: true,
            ..live("Phone microphone")
        },
    );
    assert!(cx.find("huddle-mark-speaking").is_some());
    cx.simulate_click("huddle-mic");
    assert!(mic_piece(&cx).is_none(), "muted in the room");
    assert!(cx.find("huddle-mark-muted").is_some());
    assert_eq!(toggled(&cx, "huddle-mic"), Some(false));
    assert_eq!(
        cx.interactivity("huddle-mic").aria.label.as_deref(),
        Some("Microphone")
    );
}

/// Record asks the host for five seconds, counts them down, and Stop ends
/// it; it waits for a live microphone.
#[test]
fn record_then_play_back() {
    let (mut cx, ticks) = phone();
    assert!(disabled(&cx, "huddle-record"), "waits for the microphone");
    live_pieces(&mut cx);
    cx.simulate_click("huddle-record");
    assert_eq!(
        mic_piece(&cx).unwrap().4,
        [MicCommand::Record {
            seconds: RECORD_SECONDS
        }]
    );
    let mic = mic_key(&cx);
    cx.simulate_media_state(
        mic.clone(),
        MediaState {
            playback: Playback::Recording,
            ..live("Phone microphone")
        },
    );
    ticks.send(());
    cx.run_until_parked();
    has_all(&cx, &["Stop", "0:04"]);
    cx.simulate_media_state(
        mic.clone(),
        MediaState {
            playback: Playback::Playing,
            ..live("Phone microphone")
        },
    );
    has_all(&cx, &["Stop playback", "Playing it back"]);
    cx.simulate_click("huddle-record");
    assert_eq!(mic_piece(&cx).unwrap().4, [MicCommand::Stop]);
}

/// A camera still opening says the phone is asking, and the chip calls no
/// picture mirrored while there is none.
#[test]
fn a_camera_opening_says_the_phone_is_asking() {
    let (mut cx, _ticks) = phone();
    let says_so = |cx: &TestAppContext| {
        has_all(
            cx,
            &[
                "Waiting for the camera",
                "Allow the camera when your phone asks.",
            ],
        );
        assert!(!cx.has_text("\u{b7} mirrored"));
    };
    says_so(&cx);
    let (camera, ..) = camera_piece(&cx).expect("a camera piece");
    let runs = MediaState {
        picture: None,
        ..live("Front Camera")
    };
    cx.simulate_media_state(camera, runs);
    says_so(&cx);
    camera_opens(&mut cx, "Front Camera");
    assert!(!cx.has_text("Waiting for the camera"));
}

/// A refused camera says so in its card, with Open Settings where the
/// host can open them (and opens exactly the camera's page) and Try
/// again; the microphone and camera buttons stay.
#[test]
fn a_refused_camera_offers_settings_where_the_host_can() {
    let (mut cx, _ticks) = phone();
    let (key, ..) = camera_piece(&cx).unwrap();
    cx.simulate_media_state(key.clone(), status(MediaStatus::Denied));
    has_all(
        &cx,
        &[
            "Camera access is off",
            "Ducktape is not allowed to use the camera. Allow it in Settings, then try again.",
        ],
    );
    assert!(cx.find("huddle-camera-settings").is_none());
    assert!(cx.find("huddle-mic").is_some() && cx.find("huddle-camera").is_some());
    cx.simulate_click("huddle-camera-retry");
    cx.run_until_parked();
    let (key, ..) = camera_piece(&cx).unwrap();
    cx.simulate_media_state(
        key.clone(),
        MediaState {
            status: MediaStatus::Denied,
            opens_settings: true,
            ..Default::default()
        },
    );
    cx.simulate_click("huddle-camera-settings");
    assert_eq!(cx.host().requests::<HostShow>(), [Place::CameraSettings]);
}

/// A camera taken over says what the host wrote, else the phone's own
/// line; a phone with no camera offers joining without it.
#[test]
fn a_camera_taken_or_missing_says_so() {
    let (mut cx, _ticks) = phone();
    let (key, ..) = camera_piece(&cx).unwrap();
    cx.simulate_media_state(key.clone(), status(MediaStatus::Gone));
    has_all(
        &cx,
        &[
            "The camera stopped",
            "A phone call or another app took it over. When that is done, try again.",
        ],
    );
    cx.simulate_click("huddle-camera-retry");
    cx.run_until_parked();
    let (key, ..) = camera_piece(&cx).unwrap();
    cx.simulate_media_state(
        key.clone(),
        MediaState {
            status: MediaStatus::Gone,
            detail: "A FaceTime call took the camera.".into(),
            ..Default::default()
        },
    );
    assert!(cx.has_text("A FaceTime call took the camera."));
    cx.simulate_click("huddle-camera-retry");
    cx.run_until_parked();
    let (key, ..) = camera_piece(&cx).unwrap();
    cx.simulate_media_state(key.clone(), status(MediaStatus::NoDevice));
    has_all(&cx, &["No camera on this device", "Join without camera"]);
    cx.simulate_click("huddle-camera-without");
    assert!(cx.find("huddle-bar").is_some(), "in the room");
    assert!(camera_piece(&cx).is_none(), "joined without the camera");
}

/// In the room a phone with no camera says so, with Try again, and no
/// word of joining: the person has joined already.
#[test]
fn a_missing_camera_in_the_room_offers_no_join() {
    let (mut cx, _ticks) = phone();
    cx.simulate_click("huddle-join");
    let (key, ..) = camera_piece(&cx).unwrap();
    cx.simulate_media_state(key.clone(), status(MediaStatus::NoDevice));
    assert!(cx.has_text("No camera on this device"));
    assert!(cx.find("huddle-camera-retry").is_some());
    assert!(cx.find("huddle-camera-without").is_none());
    assert!(!cx.has_text("Join without camera"));
    cx.simulate_click("huddle-camera-off");
    cx.run_until_parked();
    assert!(cx.find("huddle-camera-trouble").is_none());
    assert_eq!(toggled(&cx, "huddle-camera"), Some(false));
}

/// A microphone in trouble on the check is one line on a row of its own,
/// with Try again under it opening a new piece; the Sound row says nothing
/// of it and the speaker test still sounds, Record and the live loop wait.
#[test]
fn a_microphone_in_trouble_is_one_line_with_try_again() {
    let (mut cx, _ticks) = phone();
    let key = mic_key(&cx);
    cx.simulate_media_state(key.clone(), status(MediaStatus::Denied));
    assert!(cx.has_text("Microphone access is off. Allow it in Settings, then try again."));
    let said = comes_at(&cx, "huddle-mic-trouble");
    assert!(said > comes_at(&cx, "huddle-microphone-row"));
    assert_eq!(cx.interactivity("huddle-sound").aria.description, None);
    assert!(cx.find("huddle-meter").is_none());
    assert!(!disabled(&cx, "huddle-sound-test"), "the speaker sounds");
    for control in ["huddle-record", "huddle-monitor"] {
        assert!(disabled(&cx, control), "{control} waits");
    }
    cx.simulate_click("huddle-microphone-retry");
    cx.run_until_parked();
    let retried = mic_key(&cx);
    assert_ne!(retried, key, "a new piece");
    cx.simulate_media_state(
        retried.clone(),
        MediaState {
            status: MediaStatus::Gone,
            detail: "A phone call took the microphone.".into(),
            ..Default::default()
        },
    );
    assert!(cx.has_text("The microphone stopped. A phone call took the microphone."));
}

/// Where `key` comes in all that is drawn, from the top.
fn comes_at(cx: &TestAppContext, key: &str) -> usize {
    let mut names = Vec::new();
    walk(cx.root(), &mut |node| {
        names.extend(node.identity().and_then(|id| id.name().map(str::to_owned)));
    });
    let at = names.iter().position(|name| name == key);
    at.unwrap_or_else(|| panic!("{key} is not drawn: {names:?}"))
}

/// Its trouble takes lines the level did not, so what works without a microphone stands over it.
#[test]
fn a_microphone_in_trouble_moves_nothing_that_works_without_it() {
    for (mut cx, test) in [
        (opened().0, "huddle-speaker-test"),
        (phone().0, "huddle-sound-test"),
    ] {
        let microphone = mic_key(&cx);
        cx.simulate_media_state(microphone, status(MediaStatus::Denied));
        let said = comes_at(&cx, "huddle-mic-trouble");
        assert!(comes_at(&cx, test) < said, "{test}");
        assert!(said < comes_at(&cx, "huddle-record"));
    }
}

/// Whether others hear you reads the same on your picture as on the microphone's control, on the
/// check as in the room, whatever became of the microphone and whether or not what is said of it was
/// let be.
#[test]
fn your_picture_and_the_control_agree_on_whether_you_are_heard() {
    let joined = |mut cx: TestAppContext| {
        cx.simulate_click("huddle-join");
        cx.run_until_parked();
        cx
    };
    let shown = |cx: &TestAppContext| {
        let is_marked_muted = cx.find("huddle-mark-muted").is_some();
        (toggled(cx, "huddle-mic"), is_marked_muted)
    };
    let fails = |cx: &mut TestAppContext| {
        let microphone = mic_key(cx);
        cx.simulate_media_state(microphone.clone(), live("Built-in"));
        assert_eq!(shown(cx), (Some(true), false));
        cx.simulate_media_state(microphone, status(MediaStatus::Failed));
        assert_eq!(shown(cx), (Some(false), true), "in trouble");
    };
    for mut cx in [opened().0, phone().0] {
        let (camera, ..) = camera_piece(&cx).expect("your camera");
        cx.simulate_media_state(camera, live("Front Camera"));
        fails(&mut cx);
        cx.simulate_click("huddle-camera");
        cx.run_until_parked();
        assert_eq!(shown(&cx), (Some(false), true), "the camera off too");
    }
    for mut cx in [joined(opened().0), in_a_small_window(), joined(phone().0)] {
        fails(&mut cx);
        cx.simulate_click("huddle-microphone-off");
        cx.run_until_parked();
        assert_eq!(shown(&cx), (Some(false), true), "let be");
    }
}

/// The view does not hear that the system's question was answered, so it stops saying the no it
/// heard before, in every place that said it.
#[test]
fn a_try_claims_nothing_of_the_last_one_wherever_trouble_is_said() {
    fn joined(mut cx: TestAppContext) -> TestAppContext {
        cx.simulate_click("huddle-join");
        cx.run_until_parked();
        cx
    }
    let screens: [fn() -> TestAppContext; 5] = [
        || opened().0,
        || phone().0,
        || joined(opened().0),
        || joined(phone().0),
        in_a_small_window,
    ];
    let camera: fn(&TestAppContext) -> String = |cx| camera_piece(cx).expect("a camera piece").0;
    let devices = [
        (camera, Device::Camera, "huddle-camera-retry"),
        (mic_key, Device::Microphone, "huddle-microphone-retry"),
    ];
    let troubles = [
        MediaStatus::Denied,
        MediaStatus::Busy,
        MediaStatus::Gone,
        MediaStatus::NoDevice,
        MediaStatus::Failed,
    ];
    for (at, screen) in screens.into_iter().enumerate() {
        for (piece, device, retry) in devices {
            for trouble in &troubles {
                let mut cx = screen();
                let told = MediaState {
                    detail: "Why it was.".into(),
                    ..status(trouble.clone())
                };
                let titles = [
                    words::trouble(device, &told).0,
                    words::phone_trouble(device, &told).0,
                ];
                let says_why = |cx: &TestAppContext| {
                    let seen = seen(cx, cx.root());
                    let is_why = |said: &String| {
                        titles.iter().any(|title| said.starts_with(title))
                            | said.contains("Why it was.")
                    };
                    seen.iter().any(is_why)
                };
                let is_tried = |cx: &TestAppContext| {
                    let seen = seen(cx, cx.root());
                    seen.iter().filter(|said| *said == "Trying again.").count()
                };
                let which = format!("screen {at}, {device:?} {trouble:?}");
                let first = piece(&cx);
                cx.simulate_media_state(first, told.clone());
                assert!(says_why(&cx), "{which}: {:?}", cx.texts());
                assert_eq!(is_tried(&cx), 0, "{which}");
                cx.simulate_click(retry);
                cx.run_until_parked();
                assert!(!says_why(&cx), "{which}: {:?}", cx.texts());
                assert_eq!(is_tried(&cx), 1, "{which}: {:?}", cx.texts());
                assert!(cx.answers().is_empty(), "{which}: it has not answered yet");
                let second = piece(&cx);
                cx.simulate_media_state(second, told.clone());
                assert!(says_why(&cx), "{which}: {:?}", cx.texts());
                assert_eq!(is_tried(&cx), 0, "{which}");
            }
        }
    }
}

/// The words beside the button may read as they did, so the button says that the try came to nothing.
#[test]
fn a_try_that_fails_again_is_answered_on_the_button_that_was_pressed() {
    for mut cx in [opened().0, phone().0] {
        let (camera, ..) = camera_piece(&cx).expect("a camera piece");
        cx.simulate_media_state(camera, status(MediaStatus::Failed));
        cx.simulate_click("huddle-camera-retry");
        cx.run_until_parked();
        let (camera, ..) = camera_piece(&cx).expect("a camera piece");
        cx.simulate_media_state(camera, status(MediaStatus::Failed));
        assert_eq!(cx.answers(), [(1, "Failed")]);
    }
}

#[test]
fn trouble_stays_said_until_a_device_tried_again_answers() {
    let (mut cx, _ticks) = phone();
    stays_said_until_it_answers(&mut cx);
    cx.simulate_click("huddle-join");
    cx.run_until_parked();
    stays_said_until_it_answers(&mut cx);
}

/// A refused microphone offers Open Settings where the host says its
/// settings can help, and opens exactly the microphone's page; Try again
/// stays beside it (a grant there does not reopen the piece). On the
/// check on the microphone's row; in the room, where it is off, over the stage
/// once a press of its control is refused too.
#[test]
fn a_refused_microphone_offers_settings_where_the_host_can() {
    let (mut cx, _ticks) = phone();
    let key = mic_key(&cx);
    cx.simulate_media_state(key.clone(), status(MediaStatus::Denied));
    assert!(cx.find("huddle-microphone-settings").is_none());
    cx.simulate_click("huddle-microphone-retry");
    cx.run_until_parked();
    let key = mic_key(&cx);
    cx.simulate_media_state(
        key.clone(),
        MediaState {
            status: MediaStatus::Denied,
            opens_settings: true,
            ..Default::default()
        },
    );
    assert!(cx.find("huddle-microphone-retry").is_some());
    cx.simulate_click("huddle-microphone-settings");
    assert_eq!(
        cx.host().requests::<HostShow>(),
        [Place::MicrophoneSettings]
    );

    cx.simulate_click("huddle-join");
    assert!(cx.find("huddle-mic-trouble").is_none(), "said on the check");
    assert_eq!(toggled(&cx, "huddle-mic"), Some(false));
    cx.simulate_click("huddle-mic");
    cx.run_until_parked();
    let key = mic_key(&cx);
    cx.simulate_media_state(
        key.clone(),
        MediaState {
            status: MediaStatus::Denied,
            opens_settings: true,
            ..Default::default()
        },
    );
    assert!(cx.find("huddle-microphone-retry").is_some());
    cx.simulate_click("huddle-microphone-settings");
    assert_eq!(
        cx.host().requests::<HostShow>(),
        [Place::MicrophoneSettings, Place::MicrophoneSettings]
    );
}

#[test]
fn a_microphone_in_trouble_in_the_room_says_so() {
    let (mut cx, _ticks) = phone();
    cx.simulate_click("huddle-join");
    let key = mic_key(&cx);
    cx.simulate_media_state(key.clone(), status(MediaStatus::Busy));
    has_all(&cx, &["Another app is using the microphone.", "Try again"]);
    let mut is_in_the_stage = false;
    walk(cx.find("huddle-stage").expect("the stage"), &mut |node| {
        is_in_the_stage |= node.key() == Some("huddle-mic-trouble");
    });
    assert!(!is_in_the_stage, "your own thumbnail would cover it");
    let told = cx.find("huddle-told-trouble").expect("in the root");
    let told = told.children().first().expect("trouble to tell");
    let told = told.interactivity().expect("its words");
    assert_eq!(told.role, Some(Role::Alert), "said at once");
    assert_eq!(told.aria.live, Some(view::wire::Live::Assertive));
    assert_eq!(
        cx.interactivity("huddle-mic-trouble").aria.live,
        None,
        "and once"
    );
    cx.simulate_click("huddle-microphone-retry");
    cx.run_until_parked();
    assert_ne!(mic_key(&cx), key, "a new piece");
}

#[test]
fn every_square_of_the_bar_gives_way_down_to_the_press_box() {
    let (mut cx, _ticks) = phone_host();
    let view = open(&mut cx);
    cx.update(&view, |view, _, cx| {
        view.prepare_entry(crate::entry::Intent::Private, cx)
    });
    cx.run_until_parked();
    cx.update(&view, |view, _, cx| {
        view.screen_hosted = true;
        cx.notify();
    });
    on_phone(&mut cx);
    cx.simulate_click("huddle-join");
    cx.run_until_parked();
    let ladder = view::design::ladder(true);
    let press_box = view::testing::drawn_px(Some(ladder.hit.into()));
    let mic_width = cx.style("huddle-mic").size.width;
    let squares = [
        "huddle-mic",
        "huddle-camera",
        "huddle-flip",
        "huddle-sound",
        "huddle-share",
        "huddle-leave",
    ];
    for key in squares {
        let style = cx.style(key);
        assert_eq!(
            style.size.width, mic_width,
            "{key} is as wide as the microphone"
        );
        assert_eq!(
            view::testing::drawn_px(style.min_size.width),
            press_box,
            "{key} gives way down to the press box"
        );
        assert_eq!(style.flex_shrink, Some(1.), "{key} shrinks");
    }
}

const LARGEST: (f32, f32) = (125., 271.);

fn scrolls(cx: &TestAppContext, key: &str) -> bool {
    format!("{:?}", cx.style(key).overflow.y) == "Some(Scroll)"
}

fn squares(cx: &TestAppContext) -> Vec<String> {
    let mut held = Vec::new();
    walk(cx.find("huddle-bar").expect("the bar"), &mut |node| {
        let role = node.interactivity().and_then(|node| node.role);
        let is_a_press = role == Some(Role::Button);
        held.extend(node.key().filter(|_| is_a_press).map(str::to_owned));
    });
    held
}

#[test]
fn the_largest_letters_keep_every_control_of_a_call_with_leave_beside_the_microphone() {
    let (mut cx, _ticks) = phone();
    cx.simulate_click("huddle-join");
    let usual = squares(&cx);
    assert_eq!(usual.last().map(String::as_str), Some("huddle-leave"));
    cx.simulate_resize(LARGEST.0, LARGEST.1);
    cx.run_until_parked();
    let large = squares(&cx);
    assert_eq!(large[..2], ["huddle-mic", "huddle-leave"]);
    assert_eq!(large.len(), usual.len());
    assert!(scrolls(&cx, "huddle-bar"));
    assert!(scrolls(&cx, "huddle-room-body"));
    assert!(cx.has_text(words::solo(false)));
}

#[test]
fn a_camera_in_trouble_is_read_whole_and_fixed_at_the_largest_letters() {
    let (mut cx, _ticks) = phone();
    let (camera, ..) = camera_piece(&cx).expect("a camera piece");
    cx.simulate_media_state(camera, status(MediaStatus::Denied));
    let mic = mic_key(&cx);
    cx.simulate_media_state(mic, status(MediaStatus::Busy));
    assert!(cx.style("huddle-camera-card").inset.top.is_some());
    cx.simulate_resize(LARGEST.0, LARGEST.1);
    cx.run_until_parked();
    let card = cx.style("huddle-camera-card");
    assert!(
        card.inset.top.is_none(),
        "it stands in the page, which scrolls"
    );
    let named = |id: &str| cx.interactivity(id).aria.label.as_deref();
    assert_eq!(
        named("huddle-camera-retry"),
        Some("Try again with the camera")
    );
    assert_eq!(
        named("huddle-microphone-retry"),
        Some("Try again with the microphone")
    );
}
