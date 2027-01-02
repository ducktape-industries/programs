//! The reader's own direct rooms are the only places where Chat can answer for a talk with an agent.
use conversations_sealed::talk::keys::{TalkAnswers, Talks};
use encryption_role::Resource;
use view::prelude::{Error, Host};

pub type RoomAnswers = TalkAnswers<OfRoom>;
pub struct OfRoom;

impl Talks for OfRoom {
    const PROGRAM: &'static str = chat_contract::PROGRAM;
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);

    fn conversation_with_agent(agent: String) -> String {
        say!(conversation_with_agent, agent)
    }

    async fn agent_in(_host: &Host, place: &Resource, person: u64) -> Result<Option<u64>, Error> {
        if place.kind != chat_contract::ROOM {
            return Ok(None);
        }
        Ok(chat_sealed::talk::with(&place.id, person).map(|with| with.agent))
    }
}
