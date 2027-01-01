//! State transfer into a fresh root entity without replaying construction.
//! The bytes are the view's own serde as the wire's named MessagePack, with what its questions
//! were last answered, the time it last heard, the words it says and where a link landed it as
//! entries beside it, passed over by code that knows none of them. A field the view gained since
//! they were written is the one its `Default` holds.
use crate::asks::Answers;
use crate::speech::Answer;
use crate::{App, Driver, View, wire};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub(crate) struct Remembered {
    #[serde(rename = "$answers", with = "crate::borsh_bytes")]
    pub(crate) answers: Answers,
    #[serde(rename = "$time", default)]
    pub(crate) time: Option<u64>,
    #[serde(
        rename = "$words",
        default,
        with = "crate::borsh_bytes",
        skip_serializing_if = "Option::is_none"
    )]
    pub(crate) words: Option<Answer>,
    #[serde(rename = "$landing", default, skip_serializing_if = "Option::is_none")]
    pub(crate) landing: Option<Landing>,
}

/// What only the view knows of its window's history ([`crate::Visits`]): how many pages over its
/// first one a link landed it, with what the host last said of a visit before.
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub(crate) struct Landing {
    pub(crate) landed: usize,
    pub(crate) before: Option<bool>,
}

impl<V: View> Driver<V> {
    pub fn snapshot(&self) -> Result<Vec<u8>, String> {
        let view = self.entity.read(|view| wire::try_encode(view))?;
        let remembered = Remembered {
            answers: self.app.inner.memory.answers(),
            time: self.app.inner.time.get(),
            words: self.app.words_it_says(),
            landing: self.app.inner.landing.get(),
        };
        remembering(view, &remembered)
    }
    pub(crate) fn from_snapshot_dressed(
        app: App,
        bytes: &[u8],
        dress: fn(&mut V),
    ) -> Result<Self, String> {
        let defaults = wire::try_encode(&V::default())?;
        let view = crate::context::restored_into(&app, || wire::decode_filling(bytes, &defaults))?;
        if let Ok(Remembered {
            answers,
            time,
            words,
            landing,
        }) = wire::decode(bytes)
        {
            app.inner.memory.start_from(answers);
            app.inner.time.set(time);
            app.inner.said_in.replace(words);
            app.inner.landing.set(landing);
        }
        Ok(Self::dressed_in(app, Some(view), dress))
    }
}

pub(crate) fn remembering(view: Vec<u8>, remembered: &Remembered) -> Result<Vec<u8>, String> {
    let Remembered {
        answers,
        time,
        words,
        landing,
    } = remembered;
    if answers.is_empty() && time.is_none() && words.is_none() && landing.is_none() {
        return Ok(view);
    }
    let remembered = wire::try_encode(remembered)?;
    let (Some((fields, view_from)), Some((entries, from))) = (entries(&view), entries(&remembered))
    else {
        return Ok(view);
    };
    let mut bytes = Vec::with_capacity(MAP_32 + view.len() + remembered.len());
    bytes.push(0xdf);
    bytes.extend((fields + entries).to_be_bytes());
    bytes.extend(&view[view_from..]);
    bytes.extend(&remembered[from..]);
    Ok(bytes)
}

const MAP_32: usize = 5;

fn entries(bytes: &[u8]) -> Option<(u32, usize)> {
    match *bytes {
        [marker @ 0x80..=0x8f, ..] => Some((u32::from(marker & 0x0f), 1)),
        [0xde, high, low, ..] => Some((u32::from(u16::from_be_bytes([high, low])), 3)),
        [0xdf, a, b, c, d, ..] => Some((u32::from_be_bytes([a, b, c, d]), MAP_32)),
        _ => None,
    }
}
