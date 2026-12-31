//! Where a call is held, as the view goes there: in a room, by the shorter name a room has, or at
//! anything else people look at together, by its address.
use huddle_contract::{Op, Place, Placed, There, ask};
use messaging_trait::{Address, Label};
use view::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Spot {
    Room(Place),
    /// Its name and what opens it, once read, and none for whoever may not read it.
    Thing {
        at: Address,
        label: Option<Label>,
    },
}

/// The call on there now, where one can be held there at all.
pub(crate) struct OnThere {
    pub(crate) spot: Spot,
    pub(crate) on: Option<Placed>,
}

impl Spot {
    pub(crate) fn of(there: There) -> Self {
        match there.place {
            Some(place) => Self::Room(place),
            None => Self::Thing {
                at: there.at,
                label: there.label,
            },
        }
    }

    /// By the rest of a link: `place/<room>`, `place/<room>/<thread>` or `at/<address>`.
    pub(crate) fn linked(route: &[&str]) -> Option<Self> {
        let room = |channel: &str, thread| {
            let channel = channel.to_owned();
            Some(Self::Room(Place { channel, thread }))
        };
        match route {
            ["place", channel] => room(channel, None),
            ["place", channel, thread] => room(channel, Some(thread.parse().ok()?)),
            ["at", address @ ..] => match messaging_trait::link::of(address)? {
                (at, None) => Some(Self::Thing { at, label: None }),
                (_, Some(_)) => None,
            },
            _ => None,
        }
    }

    pub(crate) fn room(&self) -> Option<&Place> {
        match self {
            Self::Room(place) => Some(place),
            Self::Thing { .. } => None,
        }
    }

    /// What it is called: a room goes unnamed, since whoever calls says enough.
    pub(crate) fn title(&self) -> Option<&str> {
        match self {
            Self::Room(_) => None,
            Self::Thing { label, .. } => Some(label.as_ref()?.title.as_str()),
        }
    }

    /// The link that opens the thing itself, on its own program's screen.
    pub(crate) fn link(&self, chain: &str) -> Option<String> {
        let Self::Thing { at, label } = self else {
            return None;
        };
        let path = label.as_ref()?.path.iter();
        let path: Vec<&str> = path.map(String::as_str).collect();
        (!path.is_empty()).then(|| ducklink::mint(chain, &at.resource.program, &path))?
    }

    pub(crate) fn start(self, call: String, invited: Vec<u64>) -> Op {
        match self {
            Self::Room(place) => Op::StartIn {
                call,
                place,
                invited,
            },
            Self::Thing { at, .. } => Op::StartAt { call, at, invited },
        }
    }

    pub(crate) async fn read(self, host: Host) -> Result<Option<OnThere>, Error> {
        match self {
            Self::Room(place) => {
                let asked = place.clone();
                let on = host.query(ask::InPlace { place: asked }).await?;
                let spot = Self::Room(place);
                Ok(Some(OnThere { spot, on }))
            }
            Self::Thing { at, .. } => {
                let there = host.query(ask::OnAt { at }).await?;
                Ok(there.map(|there| OnThere {
                    on: there.on.clone(),
                    spot: Self::of(there),
                }))
            }
        }
    }
}
