//! A sound made ready for the engine: its ogg decoded to one channel, where somebody speaks in it,
//! and the pieces it is heard in, cut where nobody does and each written as a WAV.
use std::io::Cursor;
use std::ops::Range;

use earshot::SegmenterOptions;
use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::common::Tier;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia_opus::OpusDecoder;

const VOICED_AT: usize = earshot::SAMPLE_RATE;

pub(crate) struct Sound {
    pub(crate) rate: usize,
    pub(crate) samples: Vec<i16>,
}

pub(crate) fn decoded(bytes: Vec<u8>) -> Result<Sound, String> {
    opus(bytes).map_err(|fault| format!("the sound is no ogg this program reads: {fault}"))
}

fn opus(bytes: Vec<u8>) -> Result<Sound, Error> {
    let mut decoders = CodecRegistry::new();
    decoders.register_audio_decoder_at_tier::<OpusDecoder>(Tier::Standard);
    let source = Box::new(Cursor::new(bytes));
    let source = MediaSourceStream::new(source, MediaSourceStreamOptions::default());
    let mut ogg = symphonia::default::get_probe().probe(
        &Hint::new(),
        source,
        FormatOptions::default(),
        MetadataOptions::default(),
    )?;
    let track = ogg.default_track(TrackType::Audio);
    let track = track.ok_or(Error::Unsupported("it holds no sound"))?;
    let coded = track.codec_params.as_ref().and_then(CodecParameters::audio);
    let coded = coded.ok_or(Error::Unsupported("its codec is not known"))?;
    let mut decoder = decoders.make_audio_decoder(coded, &AudioDecoderOptions::default())?;
    let track = track.id;
    let mut sound = Sound {
        rate: 0,
        samples: Vec::new(),
    };
    let mut block: Vec<f32> = Vec::new();
    while let Some(packet) = ogg.next_packet()? {
        if packet.track_id != track {
            continue;
        }
        let heard = decoder.decode(&packet)?;
        sound.rate = heard.spec().rate() as usize;
        heard.copy_to_vec_interleaved(&mut block);
        let channels = heard.spec().channels().count().max(1);
        let one = |frame: &[f32]| frame.iter().sum::<f32>() / frame.len() as f32;
        (sound.samples).extend(block.chunks(channels).map(|frame| whole(one(frame))));
    }
    match sound.rate {
        0 => Err(Error::Unsupported("nothing was recorded in it")),
        _ => Ok(sound),
    }
}

fn whole(sample: f32) -> i16 {
    (sample * f32::from(i16::MAX)) as i16
}

impl Sound {
    pub(crate) fn pieces(&self, seconds: u32) -> Vec<Range<usize>> {
        let at = |seconds: f32| (f64::from(seconds) * self.rate as f64) as usize;
        let options = SegmenterOptions::default();
        let spoken = earshot::segments(self.voiced().as_slice(), &options)
            .map(|part| at(part.start_secs())..at(part.end_secs()).min(self.samples.len()))
            .collect();
        let longest = seconds as usize * self.rate;
        widened(&joined(spoken, longest), self.rate / 2, self.samples.len())
    }

    fn voiced(&self) -> Vec<i16> {
        let frames = self.samples.len() * VOICED_AT / self.rate;
        let from = |frame: usize| frame * self.rate / VOICED_AT;
        let mean = |frame: usize| {
            let start = from(frame);
            let heard = &self.samples[start..from(frame + 1).clamp(start + 1, self.samples.len())];
            let sum: i64 = heard.iter().map(|sample| i64::from(*sample)).sum();
            (sum / heard.len() as i64) as i16
        };
        (0..frames).map(mean).collect()
    }

    pub(crate) fn wav(&self, piece: &Range<usize>) -> Vec<u8> {
        let samples = &self.samples[piece.clone()];
        let bytes = (samples.len() * 2) as u32;
        let rate = self.rate as u32;
        let mut wav = Vec::with_capacity(44 + samples.len() * 2);
        wav.extend(b"RIFF");
        wav.extend((36 + bytes).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(rate.to_le_bytes());
        wav.extend((rate * 2).to_le_bytes());
        wav.extend(2u16.to_le_bytes());
        wav.extend(16u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend(bytes.to_le_bytes());
        wav.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
        wav
    }
}

pub(crate) fn joined(spoken: Vec<Range<usize>>, longest: usize) -> Vec<Range<usize>> {
    let mut pieces: Vec<Range<usize>> = Vec::new();
    let parts = (spoken.into_iter()).flat_map(|part| {
        let starts = part.clone().step_by(longest);
        starts.map(move |start| start..part.end.min(start + longest))
    });
    for part in parts {
        match pieces.last_mut() {
            Some(piece) if part.end - piece.start <= longest => piece.end = part.end,
            _ => pieces.push(part),
        }
    }
    pieces
}

/// Each piece with the quiet beside it, up to `around` and never past the middle of a pause.
pub(crate) fn widened(pieces: &[Range<usize>], around: usize, length: usize) -> Vec<Range<usize>> {
    let quiet = |pause: usize| around.min(pause / 2);
    let wide = |(place, piece): (usize, &Range<usize>)| {
        let before = place.checked_sub(1).map_or(0, |before| pieces[before].end);
        let after = pieces.get(place + 1).map_or(length, |after| after.start);
        piece.start - quiet(piece.start - before)..piece.end + quiet(after - piece.end)
    };
    pieces.iter().enumerate().map(wide).collect()
}
