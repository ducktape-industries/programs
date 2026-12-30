//! The camera and the microphone in a view ([`crate::Node::Camera`],
//! [`crate::Node::Microphone`]), and the people a call brings in
//! ([`crate::Node::Remote`]): which device a piece opens, which live track
//! it feeds or plays, what the view asks of it ([`MicCommand`]) and what
//! the host tells back ([`MediaState`]). No picture or sound crosses: the
//! host captures, encodes, publishes, subscribes, decodes, paints and
//! plays, and the view places the pieces and steers them (what follows how
//! loud a voice is, the host moves: [`crate::Follows::voice`]). The devices to
//! pick from are methods (`camera.devices`, `microphone.devices`), their
//! types in [`crate::methods`].
use serde::{Deserialize, Serialize};

pub const TAKES: &str = "mic/Take";

/// One thing the view asks of its microphone piece, applied once by the
/// host when the node's `revision` moves.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MicCommand {
    /// Record `seconds` from the microphone (`0` records one, as `1`
    /// does), then play the recording on the piece's `output`: the person
    /// hears themselves after they stop talking, with no feedback through
    /// the speakers. A recording or playback under way is replaced.
    Record { seconds: u8 },
    /// Ends a recording or its playback, and throws a take away.
    Stop,
    /// Records for the view to keep, until [`MicCommand::Keep`]: the host writes the sound into a
    /// file of its own and tells how loud it is as it goes ([`crate::Event::Level`]). A recording,
    /// its playback or a take under way is replaced.
    Take,
    /// Ends a take and hands it over ([`MediaState::taken`]).
    Keep,
}

/// What the view asks of a piece that plays along a line of time, applied once by the host when the
/// node's `revision` moves: [`crate::Node::Video`], or a picture with [`Plays`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayCommand {
    /// Goes on from there, or stands there while it is held; past its end, at its end.
    GoTo { at_ms: u64 },
    /// Has a picture stand where it is. A video stands by its `paused` alone.
    Hold,
    /// Has a picture go on, though the device has pictures stand still.
    GoOn,
}

/// What a view does with a picture that moves, which plays by itself unless the device has pictures stand
/// still. A picture is at one moment wherever it is drawn, so what one place asks of it holds for every
/// place, and for one that shows it later. Whether it stands is the host's to say: each place hears it at
/// `on_state` as [`MediaState`], and nothing of one that does not move.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plays {
    pub revision: u64,
    pub commands: Vec<PlayCommand>,
    pub on_state: Option<u32>,
}

/// Where a camera or microphone piece's device is, or a remote piece's
/// playing, as the host holds it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaStatus {
    /// Opening the device, or waiting on the person's answer to the
    /// system's permission prompt; a remote piece's track before its first
    /// object.
    #[default]
    Starting,
    /// Capturing: a camera's pictures are drawn, a microphone's level
    /// moves; a remote piece's track flows.
    Live,
    /// The person (or the system's policy) refused this app the device.
    Denied,
    /// Another program holds the device.
    Busy,
    /// The device went away while it was open (unplugged, its driver
    /// unloaded); a remote piece's track ended ([`MediaState::track`] says
    /// why).
    Gone,
    /// There is no such device: none at all, or none by the piece's id.
    NoDevice,
    /// This host captures nothing: a build without camera and microphone
    /// support, or a platform it does not cover; for a remote picture, a
    /// build that decodes no video (a voice still plays).
    Unsupported,
    /// Any other failure; [`MediaState::detail`] says what.
    Failed,
}

/// A microphone piece's recording, as [`MicCommand::Record`] or [`MicCommand::Take`] runs it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Playback {
    #[default]
    Idle,
    Recording,
    Playing,
}

/// A piece's device as the host holds it, sent as
/// [`crate::Event::Media`] whenever any of it changes. `at_ms` is how far
/// a [`crate::Node::Sound`], a [`crate::Node::Video`] or a picture with
/// [`Plays`] has played, told as it begins, whenever its second is another,
/// as it is held still and once it is over. What draws how far it is follows
/// the piece itself ([`crate::Follows::plays`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaState {
    pub status: MediaStatus,
    /// The name of the device the piece opened (the default one's own name
    /// when the piece names none), or empty while none is.
    pub device: String,
    /// A microphone piece's recording; a camera's is always `Idle`. A video's and a picture's with
    /// [`Plays`]: `Playing` while it moves, `Idle` while it is held or the device has pictures stand
    /// still.
    pub playback: Playback,
    /// The host's words for a [`MediaStatus::Failed`], and for a
    /// [`MediaStatus::Denied`] how to allow the device on this platform;
    /// else empty: one line, at most 200 bytes.
    pub detail: String,
    pub speaking: bool,
    /// On [`MediaStatus::Denied`]: whether the host shows the system's page
    /// that allows the device, where a view can send the person with
    /// `host.show` of [`Place::CameraSettings`] or
    /// [`Place::MicrophoneSettings`] (so the view declares `host`, not
    /// `link`, for its button); `false` elsewhere.
    ///
    /// [`Place::CameraSettings`]: crate::methods::Place::CameraSettings
    /// [`Place::MicrophoneSettings`]: crate::methods::Place::MicrophoneSettings
    pub opens_settings: bool,
    /// A microphone's: the host stopped its monitor under the view (the
    /// sound fell to a loudspeaker, where it would howl, or the speaker
    /// failed) and holds it off, whatever the node's `monitor` says, until
    /// a frame sends `monitor: false`. A view turns its own switch off on
    /// it; a camera's is always `false`.
    pub monitor_stopped: bool,
    /// The live track the piece feeds (a camera's, a microphone's or a
    /// screen's `publish`) or plays ([`crate::Node::Remote`]): where it
    /// stands. [`TrackState::None`] on a piece with no track.
    pub track: TrackState,
    /// A screen piece's `audio` track: where it stands, as `track` says of
    /// `publish`. [`TrackState::None`] on every other piece.
    #[serde(default)]
    pub audio: TrackState,
    /// What is wrong with the speaker the piece plays on, in the host's words, for as long as it
    /// holds; else empty: one line, at most 200 bytes. A remote voice's: why no voice sounds, or
    /// that they sound on the system's own speaker while the one the person picked is not there.
    /// A microphone's: why its recording's playback or its monitor did not sound, until it plays,
    /// records or monitors again. `status` and `detail` say nothing of the speaker.
    #[serde(default)]
    pub speaker_problem: String,
    #[serde(default)]
    pub taken: Option<Taken>,
    #[serde(default)]
    pub at_ms: u64,
    #[serde(default)]
    pub picture: Option<[u32; 2]>,
    /// How long the file a piece plays is, once that is known: 0 before.
    #[serde(default)]
    pub length_ms: u64,
}

/// A sound a microphone piece kept: an Ogg Opus file the view holds as it holds one the person
/// picked, and how long it plays. It is told until the piece records again, `None` while a take
/// goes on and after one that heard nothing. A device that goes away or fails keeps the take it
/// was making, as [`MicCommand::Keep`] would.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Taken {
    pub file: crate::methods::Picked,
    pub ms: u64,
}

/// Where a piece's live track stands, as the node has it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrackState {
    /// The piece has no track: a camera or a microphone that publishes
    /// nothing.
    #[default]
    None,
    /// The room's program has not granted the track yet: the node holds
    /// the ask and takes it on the block that writes the row. The view
    /// sends the op that writes it, once per `Waiting`, as it would for a
    /// `live.publish` of its own.
    Waiting,
    /// The node took the track. `subscribers` counts the listeners of a
    /// published track (every node counted); a remote piece's is 0.
    Up { subscribers: u32 },
    /// The track is gone, with the node's refusal code: `not_granted` (the
    /// grant was taken back), `publisher_gone` (the publisher lost its
    /// connection or its grant), `track_ended` (the publisher ended it:
    /// its piece left its frame), `unknown_track` (no one publishes it),
    /// `duplicate_track` (another publishes it), `live_unavailable` (no
    /// live connection). The piece stays: a publishing piece publishes
    /// again on the next frame that still places it; a remote piece
    /// subscribes again when the room announces the track up again, and,
    /// ended `not_granted`, on the next frame that still places it, where
    /// it waits for a row as any ask does.
    Ended { code: String },
}

/// The file a [`crate::Node::Video`] or a [`crate::Node::Sound`] plays: its name, its blobs in
/// order, and how many bytes each holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoFile {
    pub name: String,
    #[serde(with = "crate::codec::bin")]
    pub blobs: Vec<[u8; 32]>,
    #[serde(default)]
    pub lengths: Vec<u64>,
}

const UNNAMED_LENGTH: u64 = 1 << 20;

impl VideoFile {
    pub fn starts(&self) -> Vec<u64> {
        let length = |at: usize| match self.lengths.is_empty() {
            true => UNNAMED_LENGTH,
            false => self.lengths.get(at).copied().unwrap_or(0),
        };
        (0..self.blobs.len())
            .scan(0u64, |end, at| {
                let start = *end;
                *end = end.saturating_add(length(at));
                Some(start)
            })
            .collect()
    }

    pub fn length(&self) -> Option<u64> {
        let named = !self.lengths.is_empty() | self.blobs.is_empty();
        named.then(|| {
            self.lengths
                .iter()
                .fold(0, |sum: u64, one| sum.saturating_add(*one))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(lengths: &[u64]) -> VideoFile {
        VideoFile {
            name: "a.mov".into(),
            blobs: vec![[1; 32], [2; 32], [3; 32]],
            lengths: lengths.to_vec(),
        }
    }

    #[test]
    fn a_blob_starts_where_the_lengths_before_it_end() {
        let named = file(&[4 << 20, 5, 6]);
        assert_eq!(named.starts(), [0, 4 << 20, (4 << 20) + 5]);
        assert_eq!(named.length(), Some((4 << 20) + 11));
    }

    #[test]
    fn a_file_that_names_no_lengths_is_one_an_earlier_view_named() {
        assert_eq!(file(&[]).starts(), [0, 1 << 20, 2 << 20]);
        assert_eq!(file(&[]).length(), None);
    }
}
