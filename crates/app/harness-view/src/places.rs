//! Where a conversation's place opens: a room in the program that fills the role `rooms`, any other place
//! where the program that owns it shows it, by the title and path of its own that the program answers.
//! harness answers a place as its rows name it (`harness_contract::rooms`), and what is asked or linked
//! goes by the name the program runs under.
use harness_contract::rooms::{named_now, program_now};
use harness_contract::{Place, Spot, ThreadRow};
use resource_trait::{Address, Resource, called};
use view::prelude::*;

/// Whether people talk there of whatever they like, as harness tells a room from what else is
/// discussed.
pub(crate) fn is_a_room(at: &Resource) -> bool {
    Place::of(Address::of(at.clone()), None).is_a_room()
}

/// The program that shows a place, `rooms` being the one that keeps the rooms.
pub(crate) fn shown_by(place: &Place, rooms: Option<&str>) -> String {
    named_now(place.resource(), rooms).program
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Opening {
    pub title: Option<String>,
    words: String,
    program: String,
    path: Vec<String>,
}

impl Opening {
    /// None on a network where no program keeps rooms.
    pub(crate) fn room(rooms: Option<&str>, id: &str, root: Option<u64>) -> Option<Opening> {
        let root = root.map(|root| root.to_string());
        Some(Opening {
            title: None,
            words: say!(open_in_chat).to_owned(),
            program: rooms?.to_owned(),
            path: [id.to_owned()].into_iter().chain(root).collect(),
        })
    }

    pub(crate) async fn of(host: &Host, place: &Place) -> Result<Option<Opening>, Error> {
        let rooms = host.seated(rooms_trait::NAME).await?;
        let rooms = rooms.as_deref();
        let at = match place {
            Place::Channel { channel } | Place::Thread { channel, .. } => {
                return Ok(Opening::room(rooms, channel, place.root()));
            }
            Place::Resource { .. } | Place::Part { .. } => place.address(),
        };
        let resource = named_now(at.resource, rooms);
        let at = Address { resource, ..at };
        let label = view::talk::label(host, &at).await?;
        let resource = at.resource;
        Ok(label.map(|label| Opening {
            title: Some(label.title),
            words: say!(open_resource, resource = called(&resource)),
            program: resource.program,
            path: label.path,
        }))
    }

    /// The message itself where it has an address in the room, otherwise the place.
    pub(crate) fn message(rooms: Option<&str>, spot: &Spot, seq: Option<u64>) -> Option<Opening> {
        spot.label.as_ref()?;
        if let Some(seq) = seq.filter(|_| is_a_room(&spot.resource)) {
            return Self::room(rooms, &spot.resource.id, Some(seq));
        }
        Self::said_at(rooms, spot)
    }

    /// The thread in a room, else the thing the message was said at.
    pub(crate) fn said_at(rooms: Option<&str>, spot: &Spot) -> Option<Opening> {
        let label = spot.label.as_ref()?;
        let post = spot.post.as_ref().filter(|_| is_a_room(&spot.resource));
        let root = post.and_then(|post| post.thread());
        let root = root.map(|root| root.to_string());
        Some(Opening {
            title: Some(label.title.clone()),
            words: say!(open_resource, resource = called(&spot.resource)),
            program: program_now(&spot.resource.program, rooms).to_owned(),
            path: label.path.iter().cloned().chain(root).collect(),
        })
    }

    pub(crate) async fn of_thread(host: &Host, thread: &ThreadRow) -> Option<Opening> {
        let place = Place::of_key(&thread.place)?;
        Opening::of(host, &place).await.ok().flatten()
    }

    pub(crate) fn link(&self, chain: &str) -> Option<String> {
        let path: Vec<&str> = self.path.iter().map(String::as_str).collect();
        ducklink::mint(chain, &self.program, &path)
    }

    pub(crate) fn offered(&self, chain: &str) -> Option<(String, String)> {
        Some((self.words.clone(), self.link(chain)?))
    }
}
