//! Huddle discovery, explicit device checks, private invitations and live rooms.

#[macro_use(say)]
extern crate view as _;

use identity_role::Known;
use serde::{Deserialize, Serialize};
use view::Paged;
use view::accounts::Accounts;
use view::design::Further;
use view::methods::{FramingGiven, Hosted, KeyState, Method, VoiceLendRoom};
use view::nobody::Nobody;
use view::prelude::*;
use view::wire::NodeKind;

use crate::call::{AtTheDoor, Call};
use crate::words::Device;

mod call;
mod closer;
mod entry;
mod heard;
mod look;
mod people;
mod pointing;
mod sharing;
mod shortcuts;
mod spot;
mod talk;
mod ui;
mod words;

/// How long "Record and play back" records, in seconds.
pub const RECORD_SECONDS: u8 = 5;

/// The float Join asks for: the room laid out 320 by 200, never under 240
/// by 150, kept above other windows.
pub const FLOAT: Float = Float {
    width: 320,
    height: 200,
    min_width: 240,
    min_height: 150,
    on_top: true,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Screen {
    #[default]
    Entry,
    Check,
    Room,
}

/// Where someone at a call's door stands: about to ask, waiting for an
/// answer, turned away, or unanswered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DoorStage {
    Asking,
    Waiting,
    TurnedAway,
    NoAnswer,
}

/// What a pick picks: a camera, a microphone or a speaker, or a person to
/// ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Camera,
    Microphone,
    Speaker,
    Person,
}

/// Which menu: one kind's, the room's sound menu, which lists the
/// microphones and then the speakers, a phone's routes, the people to
/// invite, or the people here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Which {
    Kind(Kind),
    Sound,
    /// A phone's sound sheet: the speakers, which on a phone are the
    /// routes the microphone follows.
    Routes,
    /// The people Invite rings.
    Invite,
    /// Everyone in the room, read and not picked: it has no rows.
    Here,
}

/// How a menu orders its devices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Order {
    /// The system's default first, the rest as the host listed them: a
    /// desktop's picker, whose default stays where it is while one is
    /// picked.
    DefaultFirst,
    /// As the host listed them: a phone's routes, whose default is the
    /// route playing, which moves to the one picked; first, its row would
    /// jump under the finger.
    Listed,
}

impl Which {
    /// The kinds it lists, in order.
    pub(crate) fn kinds(&self) -> &[Kind] {
        match self {
            Which::Kind(kind) => std::slice::from_ref(kind),
            Which::Sound => &[Kind::Microphone, Kind::Speaker],
            Which::Routes => &[Kind::Speaker],
            Which::Invite => &[Kind::Person],
            Which::Here => &[],
        }
    }

    fn order(&self) -> Order {
        match self {
            Which::Kind(_) | Which::Sound => Order::DefaultFirst,
            Which::Routes | Which::Invite | Which::Here => Order::Listed,
        }
    }
}

/// An open device menu: which, the row the arrows are on, and the id of
/// the control that opened it, which takes the keys back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Menu {
    pub(crate) which: Which,
    pub(crate) cursor: usize,
    pub(crate) opener: &'static str,
}

/// The pane on its way into its own window (`floats`) or back out of it, since a press asked for it. The
/// size changes before the host says where the pane is, and what stands then is drawn in it: while the
/// size is still the one it left `from`, the room is laid out for where it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OnItsWay {
    pub(crate) floats: bool,
    pub(crate) from: Size<Pixels>,
}

impl OnItsWay {
    fn to_a_float(floats: bool, cx: &App) -> Self {
        let from = cx.measure(|size| size);
        Self { floats, from }
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Huddle {
    #[serde(skip)]
    pub(crate) entry: entry::Entry,
    #[serde(skip)]
    pub(crate) starting: Option<call::StartRequest>,
    /// What the host lists: cameras, and microphones with speakers.
    #[serde(skip)]
    pub(crate) cameras: Loadable<Vec<CameraDevice>>,
    #[serde(skip)]
    pub(crate) audio: Loadable<AudioDevices>,
    /// The picks, by id; `None`: the system's default.
    pub(crate) camera: Option<String>,
    pub(crate) microphone: Option<String>,
    pub(crate) speaker: Option<String>,
    pub(crate) camera_off: bool,
    pub(crate) muted: bool,
    /// Kept on: a person checking themselves expects a mirror.
    pub(crate) unmirrored: bool,
    /// The live loop, on only while the person keeps it on, on the check.
    #[serde(skip)]
    pub(crate) monitor: bool,
    #[serde(skip)]
    pub(crate) screen: Screen,
    /// What the pieces last told.
    #[serde(skip)]
    pub(crate) camera_state: MediaState,
    #[serde(skip)]
    pub(crate) mic_state: MediaState,
    #[serde(skip)]
    camera_tried: Option<MediaState>,
    #[serde(skip)]
    mic_tried: Option<MediaState>,
    #[serde(skip)]
    pub(crate) takes_done: bool,
    #[serde(skip)]
    pub(crate) screen_hosted: bool,
    #[serde(skip)]
    pub(crate) tells_pictures: bool,
    #[serde(skip)]
    pub(crate) agent_hosted: bool,
    #[serde(skip)]
    pub(crate) speech: view::Seat,
    #[serde(skip)]
    pub(crate) cards: view::Cards,
    #[serde(skip)]
    pub(crate) sharing: bool,
    #[serde(skip)]
    pub(crate) shared: bool,
    #[serde(skip)]
    pub(crate) sharing_trouble: Option<String>,
    /// Which try at its device each piece is: one under a new id is a new
    /// one, so the host opens that device again, and that one alone.
    #[serde(skip)]
    camera_attempt: u32,
    #[serde(skip)]
    mic_attempt: u32,
    #[serde(skip)]
    pub(crate) recorder: MicHandle,
    /// The speaker test asked, until the host answers that it sounded.
    #[serde(skip)]
    pub(crate) chiming: bool,
    /// Why the last speaker test did not sound, as the host said.
    #[serde(skip)]
    pub(crate) speaker_fault: Option<String>,
    #[serde(skip)]
    pub(crate) menu: Option<Menu>,
    /// What the desktop's tree keeps between frames.
    #[serde(skip)]
    pub(crate) desk: ui::Desk,
    /// Who reads, on which network.
    #[serde(skip)]
    pub(crate) session: Session,
    #[serde(skip)]
    pub(crate) session_heard: bool,
    #[serde(skip)]
    pub(crate) key: Option<KeyState>,
    /// The call the room is in.
    #[serde(skip)]
    pub(crate) call: Option<Call>,
    #[serde(skip)]
    pub(crate) window: Option<String>,
    #[serde(skip)]
    pub(crate) lend: Option<call::Lend>,
    /// The call you stand at the door of: a link to a call you were not
    /// asked into.
    #[serde(skip)]
    pub(crate) door: Option<AtTheDoor>,
    /// On the way into a call by a link or to a person. Dropped, nothing of it lands.
    #[serde(skip)]
    pub(crate) arriving: Option<call::Arrival>,
    #[serde(skip)]
    pub(crate) answers: design::Answers,
    /// The calls ringing you, as the program lists them: the rings shown
    /// on the check.
    #[serde(skip)]
    pub(crate) ringing: Reread<call::Rings>,
    #[serde(skip)]
    pub(crate) accounts: Accounts,
    #[serde(skip)]
    pub(crate) invitable: Option<Paged<Known, Huddle>>,
    /// Why the call's last op did not go through: on the check until the
    /// next call, in the room until closed, the next press, or what it was
    /// for coming about.
    #[serde(skip)]
    pub(crate) call_note: Option<call::Note>,
    /// Seconds counted while the room is open or a recording runs, only to
    /// be drawn, and when the room was entered and a recording started, by
    /// them.
    #[serde(skip)]
    pub(crate) ticks: u64,
    #[serde(skip)]
    seconds: Option<Task<()>>,
    #[serde(skip)]
    pub(crate) entered: u64,
    #[serde(skip)]
    pub(crate) recording_since: Option<u64>,
    /// Where the pane is, as the host last said (`host.placement`).
    #[serde(skip)]
    pub(crate) placement: Placement,
    #[serde(skip)]
    pub(crate) placement_heard: bool,
    #[serde(skip)]
    pub(crate) on_its_way: Option<OnItsWay>,
    /// The host answered a float kept on top with none: this platform
    /// keeps no window on top (Wayland), so there is no pin.
    #[serde(skip)]
    pub(crate) no_keep_on_top: bool,
    /// The host cannot float a pane (it refused `host.placement`
    /// `unknown_request`): no pin, and Join stays in place.
    #[serde(skip)]
    pub(crate) no_float: bool,
    /// The line that says so, once per float, until closed or the next
    /// press in the float.
    #[serde(skip)]
    pub(crate) no_keep_on_top_line: bool,
    #[serde(skip)]
    pub(crate) telling: heard::Telling,
}

impl View for Huddle {
    const NAME: &'static str = crate::sentences::huddle.english();
    const GROUP: &'static str = crate::sentences::more.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/video.svg";
    const TINT: Tint = Tint::Red;
    const SHORTCUTS: &'static [view::Shortcut] = shortcuts::SHORTCUTS;
    // `camera` and `microphone`: the pieces and their device lists; `clock`:
    // the room's clock, the recording's countdown and a ring's check;
    // `host`: who reads, the window's title, the float and where the pane
    // is, a call's id, the links opened into the view, the system's page a
    // refused device opens, and the log a refusal nothing waits on goes
    // to; `program` and `op`: the calls, and the ops that start, join and
    // leave them; `live`: the call's tracks, and the pieces that publish
    // and play them; `clipboard`: Copy link; `blob`: the pictures of the
    // people in them
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Camera,
        Capability::Microphone,
        Capability::Chain,
        Capability::Clock,
        Capability::Host,
        Capability::Program,
        Capability::Op,
        Capability::Live,
        Capability::Clipboard,
        Capability::Screen,
        Capability::Voice,
        Capability::Link,
        Capability::Blob,
    ];
    /// The calls, and the names of the people in them.
    /// The check's two columns: the picture and the 272 px settings.
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(560.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow_then(
            cx,
            |view| &mut view.accounts,
            |view, cx| {
                if view.screen == Screen::Room {
                    view.titles_the_room(cx);
                }
            },
        );
        self.watch_calls(cx);
        view::Cards::follow(cx, |view| &mut view.cards);
        cx.follow_seat(
            self,
            voice_agents_trait::NAME,
            |view| &mut view.speech,
            |_, _| {},
        );
        let hosted = cx.host().hosted();
        cx.land(async move { Ok(hosted.await) }, |view, hosted, cx| {
            let hosted = hosted.ok().flatten();
            let hosts = |has: fn(&Hosted) -> bool| hosted.as_ref().is_some_and(has);
            view.screen_hosted = hosts(|hosted| hosted.draws(NodeKind::Screen));
            view.takes_done = hosts(Hosted::takes_done);
            view.tells_pictures = hosts(Hosted::tells_pictures);
            view.agent_hosted =
                hosts(|hosted| hosted.has(VoiceLendRoom::KIND) && hosted.has(FramingGiven::KIND));
            cx.notify();
        })
        .detach();
        cx.observe_self(|view, _, cx| cx.set_draws_unseen(view.on_a_call()))
            .detach();
        cx.follow::<HostPlacement>((), |view, placement, cx| match placement {
            Ok(placement) => {
                view.placement_heard = true;
                if view.placement != placement {
                    view.drops_a_way_not_taken(placement);
                    view.placement = placement;
                    cx.notify();
                }
            }
            Err(refusal) if unknown(&refusal) => {
                view.no_float = true;
                cx.notify();
            }
            Err(refusal) => cx.log_refused("where the pane is", &refusal),
        })
        .detach();
    }
}

/// Whether the host does not answer that kind of request at all: a host
/// without camera and microphone, or one that cannot float a pane.
fn unknown(error: &Error) -> bool {
    error.code == refusal::UNKNOWN_REQUEST
}

/// A device that is not starting or live, said as the view says it.
pub(crate) fn trouble(state: &MediaState) -> bool {
    !matches!(state.status, MediaStatus::Starting | MediaStatus::Live)
}

/// The host's words where it has any.
pub(crate) fn said(words: &str) -> Option<&str> {
    (!words.is_empty()).then_some(words)
}

impl Huddle {
    /// The device lists, read again (the lists on screen stay meanwhile).
    pub(crate) fn list(&mut self, cx: &mut Context<Self>) {
        let cameras = cx.host().ask::<CameraDevices>(());
        self.read(cameras, |view| &mut view.cameras, cx);
        let audio = cx.host().ask::<MicrophoneDevices>(());
        self.read(audio, |view| &mut view.audio, cx);
    }

    /// Reads one device list into the slot `at` finds, as `cx.load` does,
    /// and drops the picks the list landed without.
    fn read<T: 'static>(
        &mut self,
        list: impl Future<Output = Result<T, Error>> + 'static,
        at: fn(&mut Self) -> &mut Loadable<T>,
        cx: &mut Context<Self>,
    ) {
        let landing = cx.land(list, move |view, listed, cx| {
            *at(view) = listed.into();
            view.forget_unlisted();
            cx.notify();
        });
        let slot = at(self);
        *slot = match slot.take() {
            Loadable::Ready(shown) | Loadable::Reloading(shown, _) => {
                Loadable::Reloading(shown, landing)
            }
            _ => Loadable::Loading(landing),
        };
    }

    /// Drops each pick its list no longer holds (a device unplugged since
    /// it was picked, or since the pick was saved): its piece and the
    /// speaker test go back to the system's default, since the host opens
    /// only a device it lists.
    fn forget_unlisted(&mut self) {
        let audio = self.audio.ready();
        let gone = [
            (
                Kind::Camera,
                self.cameras
                    .ready()
                    .is_some_and(|cameras| !holds(cameras, &self.camera)),
            ),
            (
                Kind::Microphone,
                audio.is_some_and(|audio| !holds(&audio.inputs, &self.microphone)),
            ),
            (
                Kind::Speaker,
                audio.is_some_and(|audio| !holds(&audio.outputs, &self.speaker)),
            ),
        ];
        for (kind, gone) in gone {
            if gone {
                self.set_pick(kind, None);
            }
        }
    }

    /// `device` opened again and the lists read again: after it went away,
    /// was refused or was busy. A pick the lists land without is let go
    /// then. The other device goes on as it was, so nothing asks for it.
    pub(crate) fn retry(&mut self, device: Device, cx: &mut Context<Self>) {
        let said = self.trouble_said(device).cloned();
        self.starts_anew(device);
        match device {
            Device::Camera => self.camera_tried = said,
            Device::Microphone => self.mic_tried = said,
        }
        self.list(cx);
        cx.notify();
    }

    /// `device`'s piece a new one, what the last one told gone with it.
    pub(crate) fn starts_anew(&mut self, device: Device) {
        self.forgets(device);
        match device {
            Device::Camera => self.camera_attempt += 1,
            Device::Microphone => {
                self.mic_attempt += 1;
                self.recording_since = None;
            }
        }
    }

    fn forgets(&mut self, device: Device) {
        let (state, tried) = match device {
            Device::Camera => (&mut self.camera_state, &mut self.camera_tried),
            Device::Microphone => (&mut self.mic_state, &mut self.mic_tried),
        };
        (*state, *tried) = (MediaState::default(), None);
    }

    /// What `device` told last: its piece, and while it is tried again the piece before, until the
    /// new one answers. A device that fails again at once then moves nothing.
    fn told(&self, device: Device) -> &MediaState {
        let state = self.state(device);
        let tried = match device {
            Device::Camera => &self.camera_tried,
            Device::Microphone => &self.mic_tried,
        };
        let tried = tried.as_ref();
        tried
            .filter(|_| state.status == MediaStatus::Starting)
            .unwrap_or(state)
    }

    /// The trouble the screen has room for. What stands in that room while `device` is tried again
    /// is `look::why`'s.
    pub(crate) fn trouble_said(&self, device: Device) -> Option<&MediaState> {
        let is_off = match device {
            Device::Camera => self.camera_off,
            Device::Microphone => !self.sends_voice(),
        };
        let told = self.told(device);
        (trouble(told) && !is_off).then_some(told)
    }

    /// `device` answered. One tried again that is in trouble still says so on the control it was
    /// tried by, since the words beside that control may read as they did.
    fn answers_the_try(&mut self, device: Device, cx: &App) {
        let tried = match device {
            Device::Camera => self.camera_tried.take(),
            Device::Microphone => self.mic_tried.take(),
        };
        let failed_again = tried.is_some() && trouble(self.state(device));
        if failed_again {
            self.answers.refuse(look::retry_id(device), cx);
        }
    }

    pub(crate) fn is_tried_again(&self, device: Device) -> bool {
        self.trouble_said(device).is_some() && !self.troubled(device)
    }

    pub(crate) fn no_support(&self) -> bool {
        let captures_nothing = |state: &MediaState| {
            state.status == MediaStatus::Unsupported && state.detail.is_empty()
        };
        matches!(&self.cameras, Loadable::Failed(error) if unknown(error))
            || matches!(&self.audio, Loadable::Failed(error) if unknown(error))
            || captures_nothing(&self.camera_state)
            || captures_nothing(&self.mic_state)
    }

    /// The piece ids: a retry of a device makes its a new one.
    pub(crate) fn camera_key(&self) -> SharedString {
        format!("huddle-camera-{}", self.camera_attempt).into()
    }

    pub(crate) fn mic_key(&self) -> SharedString {
        format!("huddle-microphone-{}", self.mic_attempt).into()
    }

    /// Whether the camera piece is placed: on, and not in trouble (a
    /// refused or vanished camera is let go until Try again).
    pub(crate) fn camera_placed(&self) -> bool {
        !self.camera_off && !trouble(&self.camera_state)
    }

    /// Whether the microphone piece is placed: unmuted, and not in trouble.
    /// In a call always: its track is your presence, kept up muted (the
    /// piece releases the device) and in trouble (nothing is sent).
    pub(crate) fn mic_placed(&self) -> bool {
        self.call.is_some() || (!self.muted && !trouble(&self.mic_state))
    }

    /// The track your `device`'s piece publishes into: yours in the call's
    /// room, or none out of a call.
    pub(crate) fn own_track(&self, device: Device) -> Option<LiveTrack> {
        let (call, me) = (self.call.as_ref()?, self.session.account?);
        let name = match device {
            Device::Camera => huddle_contract::camera_track(me),
            Device::Microphone => huddle_contract::microphone_track(me),
        };
        Some(LiveTrack {
            room: call.id.clone(),
            name,
        })
    }

    /// Whether you are speaking, as your microphone says: never muted.
    pub(crate) fn speaking(&self) -> bool {
        self.sends_voice() && self.mic_placed() && self.mic_state.speaking
    }

    pub(crate) fn speaks(&self) -> Option<people::Speaks> {
        self.speaking().then(|| people::Speaks {
            voice: self.own_track(Device::Microphone),
        })
    }

    /// Whether `device`'s piece is in trouble: switched on, and neither
    /// starting nor live.
    pub(crate) fn troubled(&self, device: Device) -> bool {
        match device {
            Device::Camera => !self.camera_off && trouble(&self.camera_state),
            Device::Microphone => self.sends_voice() && trouble(&self.mic_state),
        }
    }

    /// Whether `device`'s control draws it off: switched off, or in
    /// trouble, when it sends nothing either.
    pub(crate) fn is_off(&self, device: Device) -> bool {
        let switched_off = match device {
            Device::Camera => self.camera_off,
            Device::Microphone => self.is_drawn_muted(),
        };
        switched_off || self.troubled(device)
    }

    /// What `device`'s piece last told.
    pub(crate) fn state(&self, device: Device) -> &MediaState {
        match device {
            Device::Camera => &self.camera_state,
            Device::Microphone => &self.mic_state,
        }
    }

    /// The system's page that lets a refused `device` back, where the host
    /// says its settings can: what Open Settings opens.
    pub(crate) fn settings_page(&self, device: Device) -> Option<Place> {
        let state = self.trouble_said(device)?;
        let helps = state.status == MediaStatus::Denied && state.opens_settings;
        helps.then_some(match device {
            Device::Camera => Place::CameraSettings,
            Device::Microphone => Place::MicrophoneSettings,
        })
    }

    /// Open Settings: the system's page for refused `device`, where the
    /// host can open it.
    pub(crate) fn open_settings(&self, device: Device, cx: &mut Context<Self>) {
        if let Some(page) = self.settings_page(device) {
            cx.host().notify::<HostShow>(page);
        }
    }

    /// Whether the person can join without `device`: the host found none,
    /// and they are on the check (in the room they have joined already).
    pub(crate) fn can_do_without(&self, device: Device) -> bool {
        let said = self.trouble_said(device);
        let is_missing = said.is_some_and(|state| state.status == MediaStatus::NoDevice);
        is_missing && self.screen == Screen::Check
    }

    /// `device` switched off, the camera off or the microphone muted: its
    /// trouble is said no more, and its control starts it anew.
    pub(crate) fn do_without(&mut self, device: Device) {
        match device {
            Device::Camera => self.camera_off = true,
            Device::Microphone => {
                self.lets_go_of_key_held_to_talk();
                self.muted = true;
            }
        }
    }

    /// A device in trouble in the room kept off, until its control is
    /// pressed.
    pub(crate) fn keep_off(&mut self, device: Device, cx: &mut Context<Self>) {
        self.acted();
        self.do_without(device);
        self.telling.results.say(match device {
            Device::Camera => words::camera_now(true),
            Device::Microphone => words::muted_now(true),
        });
        cx.notify();
    }

    pub(crate) fn mic_live(&self) -> bool {
        !self.muted && self.mic_state.status == MediaStatus::Live
    }

    pub(crate) fn camera_opening(&self) -> bool {
        let is_drawn = self.camera_state.picture.is_some() || !self.tells_pictures;
        let is_seen = self.camera_state.status == MediaStatus::Live && is_drawn;
        self.camera_placed() && !is_seen
    }

    /// Whether Record can act: on a live microphone with no speaker test
    /// sounding, or to stop what is under way.
    pub(crate) fn can_record(&self) -> bool {
        (self.mic_live() && !self.chiming) || self.mic_state.playback != Playback::Idle
    }

    /// Whether the speaker test can sound: not over another, nor over a
    /// recording's playback. It works muted, and with the microphone in
    /// trouble: an output, apart from the microphone.
    pub(crate) fn can_test(&self) -> bool {
        self.mic_state.playback == Playback::Idle && !self.chiming
    }

    /// A recording's countdown, `0:SS`: the seconds it has left, at least
    /// one (the host's playback takes over at the end).
    pub(crate) fn countdown(&self) -> String {
        let since = self.recording_since.unwrap_or(self.ticks);
        let left = u64::from(RECORD_SECONDS)
            .saturating_sub(self.ticks.saturating_sub(since))
            .max(1);
        format!("0:{left:02}")
    }

    /// The time in the room, `MM:SS`, `H:MM:SS` past an hour.
    pub(crate) fn clock(&self) -> String {
        let elapsed = self.ticks.saturating_sub(self.entered);
        match elapsed / 3600 {
            0 => format!("{:02}:{:02}", elapsed / 60, elapsed % 60),
            hours => format!("{hours}:{:02}:{:02}", elapsed / 60 % 60, elapsed % 60),
        }
    }

    /// The camera the pieces open: the pick, else the system's default;
    /// `None` before the list lands, or with none in it.
    pub(crate) fn camera_in_use(&self) -> Option<&CameraDevice> {
        in_use(self.cameras.ready()?, self.camera.as_deref())
    }

    /// The speaker the microphone piece plays through (on a phone, the
    /// route the microphone follows): the pick, else the system's default.
    pub(crate) fn speaker_in_use(&self) -> Option<&AudioDevice> {
        in_use(&self.audio.ready()?.outputs, self.speaker.as_deref())
    }

    /// The listed speaker `id` names.
    pub(crate) fn speaker(&self, id: &str) -> Option<&AudioDevice> {
        let outputs = &self.audio.ready()?.outputs;
        outputs.iter().find(|output| output.id == id)
    }

    /// Whether the sound plays where the microphone hears it: through a
    /// loudspeaker, or a speaker not listed yet. A phone refuses the live
    /// loop then, its speaker a hand's width from its microphone.
    pub(crate) fn loops_back(&self) -> bool {
        self.speaker_in_use()
            .is_none_or(|speaker| speaker.kind == AudioKind::Speaker)
    }

    /// Whether the camera in use faces away from the person: a phone's
    /// back camera.
    pub(crate) fn facing_away(&self) -> bool {
        self.camera_in_use()
            .is_some_and(|camera| camera.facing == Facing::Back)
    }

    /// Whether the picture is mirrored: as the person set it, and never
    /// from a camera facing away (text in it would read backwards).
    pub(crate) fn mirrored(&self) -> bool {
        !self.unmirrored && !self.facing_away()
    }

    /// The camera on the other side from the one in use, where the host
    /// lists a front and a back one: what the phone's flip turns to.
    pub(crate) fn other_camera(&self) -> Option<&CameraDevice> {
        let cameras = self.cameras.ready()?;
        let facing = |facing| cameras.iter().find(|camera| camera.facing == facing);
        let (front, back) = (facing(Facing::Front)?, facing(Facing::Back)?);
        match self.camera_in_use()?.facing {
            Facing::Back => Some(front),
            Facing::Front | Facing::External => Some(back),
        }
    }

    /// The camera on the other side picked: its piece opens again on it.
    pub(crate) fn flip(&mut self, cx: &mut Context<Self>) {
        if let Some(other) = self.other_camera() {
            let id = other.id.clone();
            self.set_pick(Kind::Camera, Some(id));
            cx.notify();
        }
    }

    /// Counts seconds for the clocks drawn while there is one: the room's,
    /// or a recording's countdown.
    fn count_seconds(&mut self, cx: &mut Context<Self>) {
        let drawn = self.screen == Screen::Room || self.recording_since.is_some();
        if !drawn {
            self.seconds = None;
            return;
        }
        if self.seconds.is_some() {
            return;
        }
        let counted = cx.follow::<ClockTicks>(1000, |view, tick, cx| match tick {
            Ok(()) => {
                view.ticks += 1;
                cx.notify();
            }
            Err(refusal) => cx.log_refused("the clock", &refusal),
        });
        self.seconds = Some(counted);
    }

    /// A press in the room: what it said of the one before goes.
    pub(crate) fn acted(&mut self) {
        self.no_keep_on_top_line = false;
        self.on_its_way = None;
        if self.screen == Screen::Room {
            self.call_note = None;
        }
    }

    pub(crate) fn close_note(&mut self, cx: &mut Context<Self>) {
        self.call_note = None;
        cx.notify();
    }

    /// The microphone switched over from how its control draws it: one that
    /// did not start is off, so a press starts it anew.
    pub(crate) fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        self.acted();
        self.lets_go_of_key_held_to_talk();
        let turns_off = !self.is_off(Device::Microphone);
        match trouble(&self.mic_state) {
            true => self.retry(Device::Microphone, cx),
            // in a call the piece stays, muted: what it tells still holds
            false if self.call.is_some() => {}
            false => self.forgets(Device::Microphone),
        }
        self.muted = turns_off;
        self.monitor = false;
        self.recording_since = None;
        self.telling.results.say(words::muted_now(turns_off));
        cx.notify();
    }

    /// The camera switched over from how its control draws it: one that did
    /// not start is off, so a press starts it anew.
    pub(crate) fn toggle_camera(&mut self, cx: &mut Context<Self>) {
        self.acted();
        let turns_off = !self.is_off(Device::Camera);
        match trouble(&self.camera_state) {
            true => self.retry(Device::Camera, cx),
            false => self.forgets(Device::Camera),
        }
        self.camera_off = turns_off;
        self.telling.results.say(words::camera_now(turns_off));
        cx.notify();
    }

    pub(crate) fn toggle_sharing(&mut self, cx: &mut Context<Self>) {
        self.acted();
        self.sharing_stops();
        self.sharing = !self.sharing;
        self.sharing_trouble = None;
        cx.notify();
    }

    fn sharing_stops(&mut self) {
        let was_shared = std::mem::take(&mut self.shared) & self.sharing;
        if was_shared {
            self.telling
                .results
                .say(say!(you_stopped_sharing_your_screen));
        }
    }

    pub(crate) fn heard_sharing(&mut self, state: &MediaState, cx: &mut Context<Self>) {
        let refused = matches!(
            state.status,
            MediaStatus::Denied
                | MediaStatus::Busy
                | MediaStatus::NoDevice
                | MediaStatus::Failed
                | MediaStatus::Unsupported
        );
        let stopped_from_the_system = state.status == MediaStatus::Gone;
        if refused {
            self.sharing_trouble = Some(match state.detail.is_empty() {
                true => say!(this_device_cant_share_its).into(),
                false => state.detail.clone(),
            });
        }
        if let Some(call) = &mut self.call {
            call.pointing.yours = state.picture;
        }
        self.shared |= state.status == MediaStatus::Live;
        let ends = refused || stopped_from_the_system;
        if ends {
            self.sharing_stops();
            self.sharing = false;
        }
        let track = match state.audio {
            TrackState::Waiting => &state.audio,
            _ => &state.track,
        };
        self.heard_own_track(track, cx);
        cx.notify();
    }

    pub(crate) fn screen_track(&self) -> Option<LiveTrack> {
        let (call, me) = (self.call.as_ref()?, self.session.account?);
        Some(LiveTrack {
            room: call.id.clone(),
            name: huddle_contract::screen_track(me),
        })
    }

    pub(crate) fn sound_track(&self) -> Option<LiveTrack> {
        let (call, me) = (self.call.as_ref()?, self.session.account?);
        Some(LiveTrack {
            room: call.id.clone(),
            name: huddle_contract::sound_track(me),
        })
    }

    /// Why nobody here can start or join a huddle, and what to do first.
    pub(crate) fn before_joining(&self) -> Option<String> {
        let session = &self.session;
        let nobody = Nobody::of(&session.chain_id, session.account, self.key.as_ref())?;
        Some(nobody.before(say!(start_or_join_huddle)))
    }

    pub(crate) fn reads_only(&self) -> bool {
        self.key == Some(KeyState::Absent)
    }

    /// Into the room where the view is: the room's clock starts, the live
    /// loop ends. A device that did not start on the check is off in the
    /// room until its control is pressed there: the person saw why, and is
    /// not asked for it again. The phone's Join: a phone keeps one window.
    pub(crate) fn enter_room(&mut self, cx: &mut Context<Self>) {
        if self.screen == Screen::Check {
            for device in [Device::Camera, Device::Microphone] {
                if self.troubled(device) {
                    self.do_without(device);
                }
            }
        }
        self.screen = Screen::Room;
        self.follow_entry(cx);
        self.sharing = false;
        self.sharing_trouble = None;
        self.complete_entry(cx);
        // what the last call said stays on the check it was said on
        self.call_note = None;
        self.entered = self.ticks;
        self.monitor = false;
        self.menu = None;
        self.count_seconds(cx);
        self.titles_the_room(cx);
        cx.notify();
    }

    /// Into the room, floated in the same press where the host floats: the
    /// call stays in sight above other windows while the person works
    /// elsewhere.
    pub(crate) fn join(&mut self, cx: &mut Context<Self>) {
        self.enter_room(cx);
        self.desk.joined_in(cx.measure(|size| size));
        if !self.no_float {
            self.float(true, cx);
        }
    }

    fn leave_pressed(&mut self, cx: &mut Context<Self>) {
        if self.takes_done {
            self.leave_room(cx);
            cx.host().notify::<HostNavigate>(Navigation::Done);
        } else if cx.touch() {
            self.leave_room(cx);
        } else {
            self.leave(cx);
        }
    }

    pub(crate) fn leave_room(&mut self, cx: &mut Context<Self>) {
        self.leave_door(cx);
        self.hang_up(cx);
        self.screen = Screen::Entry;
        self.entry.turns_back();
        self.monitor = false;
        self.follow_entry(cx);
        // what the room said stays in the room
        self.call_note = None;
        self.menu = None;
        self.no_keep_on_top_line = false;
        self.count_seconds(cx);
        cx.host().notify::<HostTitle>(say!(huddle).into());
        cx.notify();
    }

    /// Out of the room, the pane back on the desk (asked whether or not
    /// the host has said it floats yet: nothing happens where it does not).
    pub(crate) fn leave(&mut self, cx: &mut Context<Self>) {
        self.leave_room(cx);
        if !self.no_float {
            cx.host().notify::<HostUnfloat>(());
        }
    }

    /// The pane in a window of its own (or, floating already, kept on top
    /// or not): at a press, as the host takes it. A host that keeps nothing
    /// on top says so in its answer, and the float says so once.
    pub(crate) fn float(&mut self, on_top: bool, cx: &mut Context<Self>) {
        let fresh = !self.placement.floating;
        let will_be_told = fresh & self.placement_heard;
        self.on_its_way = will_be_told.then(|| OnItsWay::to_a_float(true, cx));
        cx.notify();
        let floated = cx.host().ask::<HostFloat>(Float { on_top, ..FLOAT });
        cx.land(floated, move |view, floated, cx| match floated {
            Ok(placement) => {
                view.drops_a_way_not_taken(placement);
                if on_top && !placement.on_top {
                    view.no_keep_on_top = true;
                    view.no_keep_on_top_line = fresh;
                }
                cx.notify();
            }
            Err(refusal) => {
                view.on_its_way = None;
                cx.notify();
                cx.log_refused("the float", &refusal)
            }
        })
        .detach();
    }

    /// Where the pane is, or where it is on its way to.
    pub(crate) fn stands(&self) -> Placement {
        let is_elsewhere = |way: &OnItsWay| way.floats != self.placement.floating;
        match self.on_its_way.filter(is_elsewhere) {
            Some(OnItsWay { floats, .. }) => Placement {
                floating: floats,
                on_top: floats,
            },
            None => self.placement,
        }
    }

    fn drops_a_way_not_taken(&mut self, placement: Placement) {
        self.on_its_way
            .take_if(|way| way.floats != placement.floating);
    }

    /// Back to the full window: the call goes on, on the desk.
    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        self.acted();
        let will_be_told = self.placement.floating;
        self.on_its_way = will_be_told.then(|| OnItsWay::to_a_float(false, cx));
        cx.host().notify::<HostUnfloat>(());
        cx.notify();
    }

    /// The pin: floating, kept on top or let among the other windows; on
    /// the desk, float again.
    pub(crate) fn pin(&mut self, cx: &mut Context<Self>) {
        self.acted();
        let on_top = !self.placement.floating || !self.placement.on_top;
        self.float(on_top, cx);
    }

    /// The menu of `which` opened by the control `opener`, its picked row
    /// active, its list read again (a device plugged in since shows, or a
    /// person new on the network).
    pub(crate) fn open_menu(&mut self, which: Which, opener: &'static str, cx: &mut Context<Self>) {
        self.acted();
        let rows = self.rows(which);
        let cursor = rows.iter().position(|row| row.picked).unwrap_or(0);
        self.menu = Some(Menu {
            which,
            cursor,
            opener,
        });
        match which {
            Which::Invite => self.read_invitable(cx),
            Which::Here => {}
            Which::Kind(_) | Which::Sound | Which::Routes => self.list(cx),
        }
        cx.notify();
    }

    /// The open menu closed, and handed back to the one who closed it.
    pub(crate) fn close_menu(&mut self, cx: &mut Context<Self>) -> Option<Menu> {
        cx.notify();
        self.invitable = None;
        self.menu.take()
    }

    pub(crate) fn pick(&mut self, index: usize, cx: &mut Context<Self>) -> Option<Menu> {
        let menu = self.menu?;
        if let Some(row) = self.rows(menu.which).into_iter().nth(index)
            && let Some(id) = row.id
        {
            match (row.kind, id.parse()) {
                (Kind::Person, Ok(account)) => self.invite(account, cx),
                (Kind::Person, Err(_)) => {
                    if let Some(people) = &mut self.invitable {
                        people.more(cx);
                    }
                    return None;
                }
                (kind, _) => self.set_pick(kind, Some(id)),
            }
        }
        self.close_menu(cx)
    }

    fn set_pick(&mut self, kind: Kind, id: Option<String>) {
        match kind {
            Kind::Camera => {
                let is_another = self.camera != id;
                self.camera = id;
                if is_another {
                    self.forgets(Device::Camera);
                }
            }
            Kind::Microphone => {
                let is_another = self.microphone != id;
                self.microphone = id;
                self.monitor = false;
                if is_another {
                    self.forgets(Device::Microphone);
                    self.recording_since = None;
                }
            }
            Kind::Speaker => {
                self.speaker = id;
                self.monitor = false;
            }
            Kind::Person => {}
        }
    }

    /// The rows of menu `which`: each kind's devices in turn, in its order.
    pub(crate) fn rows(&self, which: Which) -> Vec<Row> {
        which
            .kinds()
            .iter()
            .flat_map(|kind| self.rows_of(*kind, which.order()))
            .collect()
    }

    /// The rows of one kind in `order`; one row saying why when there are
    /// none.
    fn rows_of(&self, kind: Kind, order: Order) -> Vec<Row> {
        let audio = self.audio.ready();
        match kind {
            Kind::Camera => rows(
                (kind, order),
                self.cameras.ready().map_or(&[][..], Vec::as_slice),
                self.camera.as_deref(),
                self.unlisted(kind, &self.cameras),
            ),
            Kind::Microphone => rows(
                (kind, order),
                audio.map_or(&[][..], |audio| &audio.inputs),
                self.microphone.as_deref(),
                self.unlisted(kind, &self.audio),
            ),
            Kind::Speaker => rows(
                (kind, order),
                audio.map_or(&[][..], |audio| &audio.outputs),
                self.speaker.as_deref(),
                self.unlisted(kind, &self.audio),
            ),
            Kind::Person => self.people(),
        }
    }

    /// The row where `list` holds no device: that it is still being asked (and so moves), the host's
    /// refusal, or what the system uses by itself. An empty list is no word that there is none (a
    /// browser names no device before it may use one): that is the device's own to tell.
    fn unlisted<T>(&self, kind: Kind, list: &Loadable<T>) -> Row {
        match list {
            Loadable::Idle | Loadable::Loading(_) => Row {
                listing: true,
                ..Row::said(kind, say!(looking_for_devices))
            },
            Loadable::Failed(error) => Row::said(kind, &error.message),
            Loadable::Ready(_) | Loadable::Reloading(..) => Row {
                picked: !self.has_none(kind),
                ..Row::said(kind, self.by_itself(kind))
            },
        }
    }

    fn has_none(&self, kind: Kind) -> bool {
        let device = match kind {
            Kind::Camera => Device::Camera,
            Kind::Microphone => Device::Microphone,
            Kind::Speaker | Kind::Person => return false,
        };
        self.told(device).status == MediaStatus::NoDevice
    }

    /// What the one in use is called where no list names it.
    fn by_itself(&self, kind: Kind) -> &'static str {
        match self.has_none(kind) {
            true => say!(none_found),
            false => say!(system_default),
        }
    }

    fn people(&self) -> Vec<Row> {
        let row = |id: Option<String>, name: String| Row {
            id,
            ..Row::said(Kind::Person, &name)
        };
        let still_listing = || Row {
            listing: true,
            ..row(None, say!(looking_for_people).into())
        };
        let read = self
            .invitable
            .as_ref()
            .filter(|people| !people.is_loading());
        let Some(people) = read else {
            return vec![still_listing()];
        };
        let again = |refusal: &view::host::Error| {
            let again = row(Some(MORE_PEOPLE.into()), say!(try_again).into());
            [row(None, design::sentence(refusal)), again]
        };
        if let Some(refusal) = people.failed() {
            return again(refusal).into();
        }
        let me = self.session.account;
        let others = people.rows().iter();
        let others = others.filter(|person| Some(person.number) != me);
        let mut rows: Vec<Row> = others
            .map(|person| row(Some(person.number.to_string()), person.name.clone()))
            .collect();
        match people.further() {
            Further::Ended => {}
            Further::Offered => rows.push(row(Some(MORE_PEOPLE.into()), say!(show_more).into())),
            Further::Reading => rows.push(still_listing()),
            Further::Refused(refusal) => rows.extend(again(refusal)),
        }
        if rows.is_empty() {
            rows.push(row(None, say!(no_one_else_on_this).into()));
        }
        rows
    }

    /// The name a picker shows: the picked device's, else the default's; none until the list is read.
    pub(crate) fn shown_device(&self, kind: Kind) -> Option<String> {
        let rows = self.rows_of(kind, Order::DefaultFirst);
        if rows.iter().any(|row| row.listing) {
            return None;
        }
        let picked = rows.into_iter().find(|row| row.picked).map(|row| row.name);
        Some(picked.unwrap_or_else(|| self.by_itself(kind).to_owned()))
    }

    /// The speaker test: the host's chime on the picked speaker, apart
    /// from the microphone (it works muted), "Playing" until the host
    /// answers that it sounded.
    pub(crate) fn chime(&mut self, cx: &mut Context<Self>) {
        self.chiming = true;
        self.speaker_fault = None;
        let chimed = cx.host().ask::<MicrophoneChime>(self.speaker.clone());
        cx.land(chimed, |view, chimed, cx| {
            view.chiming = false;
            view.speaker_fault = chimed.err().map(|refused| design::sentence(&refused));
            cx.notify();
        })
        .detach();
        cx.notify();
    }

    /// What the check says under the speaker: why the last test failed, or why a recording or the
    /// live loop did not sound.
    pub(crate) fn speaker_line(&self) -> Option<String> {
        let failed = self.speaker_fault.as_deref().map(words::test_failed);
        failed.or_else(|| said(&self.mic_state.speaker_problem).map(words::unheard))
    }

    /// The camera piece told its state; a call's track waiting asks for
    /// its row.
    pub(crate) fn heard_camera(&mut self, state: &MediaState, cx: &mut Context<Self>) {
        self.camera_state = state.clone();
        if state.status != MediaStatus::Starting {
            self.answers_the_try(Device::Camera, cx);
        }
        self.heard_own_track(&state.track, cx);
    }

    pub(crate) fn heard_mic(&mut self, state: &MediaState, cx: &mut Context<Self>) {
        match state.playback {
            Playback::Recording if self.recording_since.is_none() => {
                self.recording_since = Some(self.ticks);
            }
            Playback::Recording => {}
            _ => self.recording_since = None,
        }
        if state.monitor_stopped {
            self.monitor = false;
        }
        self.mic_state = state.clone();
        if state.status != MediaStatus::Starting {
            self.answers_the_try(Device::Microphone, cx);
        }
        self.heard_own_voice(&state.track, cx);
        self.count_seconds(cx);
    }
}

const MORE_PEOPLE: &str = "more";

/// One row of a device menu.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    pub(crate) kind: Kind,
    pub(crate) id: Option<String>,
    pub(crate) name: String,
    /// The id beside the name, where another device shares the name.
    pub(crate) twin: Option<String>,
    pub(crate) picked: bool,
    /// The row that says the list is still being asked for.
    pub(crate) listing: bool,
}

impl Row {
    fn said(kind: Kind, name: &str) -> Self {
        Self {
            kind,
            id: None,
            name: name.to_owned(),
            twin: None,
            picked: false,
            listing: false,
        }
    }

    /// It names nothing to choose: why there is none, or that it is still asked for.
    pub(crate) fn is_no_choice(&self) -> bool {
        self.id.is_none() & !self.picked
    }
}

/// What a menu reads of a device: a camera and a microphone or speaker
/// alike.
pub(crate) trait Listed {
    fn id(&self) -> &str;
    fn name(&self) -> &str;
    fn default(&self) -> bool;
}

impl Listed for CameraDevice {
    fn id(&self) -> &str {
        &self.id
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn default(&self) -> bool {
        self.default
    }
}

impl Listed for AudioDevice {
    fn id(&self) -> &str {
        &self.id
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn default(&self) -> bool {
        self.default
    }
}

/// The rows of `kind`'s `devices` in `order`, the one in use (`picked`,
/// else the default) checked; `unlisted` alone where there are none.
fn rows<D: Listed>(
    (kind, order): (Kind, Order),
    devices: &[D],
    picked: Option<&str>,
    unlisted: Row,
) -> Vec<Row> {
    if devices.is_empty() {
        return vec![unlisted];
    }
    let in_use = in_use(devices, picked).map(Listed::id);
    let mut ordered: Vec<&D> = devices.iter().collect();
    if order == Order::DefaultFirst {
        ordered.sort_by_key(|device| !device.default());
    }
    ordered
        .into_iter()
        .map(|device| Row {
            kind,
            id: Some(device.id().to_owned()),
            name: device.name().to_owned(),
            twin: twin(devices, device),
            picked: in_use == Some(device.id()),
            listing: false,
        })
        .collect()
}

/// The device `pick` names, else the system's default.
fn in_use<'a, D: Listed>(devices: &'a [D], pick: Option<&str>) -> Option<&'a D> {
    devices
        .iter()
        .find(|device| Some(device.id()) == pick)
        .or_else(|| devices.iter().find(|device| device.default()))
}

/// Whether `devices` lists the device `pick` names (no pick, the system's
/// default, always is).
fn holds<D: Listed>(devices: &[D], pick: &Option<String>) -> bool {
    pick.as_deref()
        .is_none_or(|id| devices.iter().any(|device| device.id() == id))
}

/// Where another device shares its name (a sound card's devices often
/// do), the end of its id that tells the two apart: past the last `:`
/// (`alsa:plughw:CARD=Loopback,DEV=1` is `CARD=Loopback,DEV=1`), at most
/// 20 characters.
pub(crate) fn twin<D: Listed>(devices: &[D], device: &D) -> Option<String> {
    let shared = devices
        .iter()
        .filter(|other| other.name() == device.name())
        .count();
    (shared > 1).then(|| {
        let end = device.id().rsplit(':').next().unwrap_or(device.id());
        let chars: Vec<char> = end.chars().collect();
        match chars.len() > 20 {
            true => format!(
                "\u{2026}{}",
                chars[chars.len() - 19..].iter().collect::<String>()
            ),
            false => end.to_owned(),
        }
    })
}

impl Render for Huddle {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // one wasm, two designs, the model shared: a finger gets the
        // phone's screens, a pointer the desktop's
        if window.touch() {
            ui::phone::render(self, &window.ladder(), cx)
        } else {
            ui::render(self, cx)
        }
    }
}

export_view!(Huddle);

#[cfg(test)]
mod tests;

view::sentences!();
