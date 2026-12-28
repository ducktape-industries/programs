//! Where a conversation's place opens: a room in chat, any other place where the program that owns
//! it shows it, by the title and path of its own that conversations' `PlaceLabel` answers.
use conversations_contract::view::called;
use harness_contract::{Place, Spot, ThreadRow};
use view::prelude::*;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Opening {
    pub title: Option<String>,
    words: String,
    program: String,
    path: Vec<String>,
}

impl Opening {
    pub(crate) fn room(channel: &str, root: Option<u64>) -> Opening {
        let root = root.map(|root| root.to_string());
        Opening {
            title: None,
            words: say!(open_in_chat).to_owned(),
            program: chat_contract::PROGRAM.to_owned(),
            path: [channel.to_owned()].into_iter().chain(root).collect(),
        }
    }

    pub(crate) async fn of(host: &Host, place: &Place) -> Result<Option<Opening>, Error> {
        let at = match place {
            Place::Channel { channel } | Place::Thread { channel, .. } => {
                return Ok(Some(Opening::room(channel, place.root())));
            }
            Place::Resource { .. } | Place::Part { .. } => place.address(),
        };
        let resource = at.resource.clone();
        let label = host
            .query(conversations_contract::ask::PlaceLabel { at })
            .await?;
        Ok(label.map(|label| Opening {
            title: Some(label.title),
            words: say!(open_resource, resource = called(&resource)),
            program: resource.program,
            path: label.path,
        }))
    }

    /// Where an ask was said: its thread in a room, else the thing it was said at.
    pub(crate) fn said_at(spot: &Spot) -> Option<Opening> {
        let label = spot.label.as_ref()?;
        let in_a_room = spot.resource.program == chat_contract::PROGRAM;
        let post = spot.post.as_ref().filter(|_| in_a_room);
        let root = post.and_then(|post| post.thread());
        let root = root.map(|root| root.to_string());
        Some(Opening {
            title: Some(label.title.clone()),
            words: say!(open_resource, resource = called(&spot.resource)),
            program: spot.resource.program.clone(),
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
