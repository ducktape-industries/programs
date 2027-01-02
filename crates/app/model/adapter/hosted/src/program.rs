//! The adapter as a program: whichever company it is asked as, by its own name, is the one it answers for.
use model_adapter_trait::{
    About, Account, Adapter, Answer, Ask, Failure, Heard, Piece, Request, Said, Told,
};

use crate::PROGRAM;
use crate::service::Service;
use crate::services::SERVICES;

const FAMILY: &str = "model-adapter-";

pub struct ModelAdapterHosted(&'static Service);

model_adapter_trait::program!(
    ModelAdapterHosted,
    PROGRAM,
    "Lets the network's agents use the models of one AI company, the one its own name says, by a key of that company's: it puts what model asks into the words the company's service takes and reads the answer back. It keeps nothing, holds no key and sends nothing itself: model asks it on the computer that holds the account. Add it to a network that runs model, and the company is offered in Agents under AI accounts.",
    of_many_names
);

impl Adapter for ModelAdapterHosted {
    fn under(program: &str) -> Option<ModelAdapterHosted> {
        let (_, word) = program.rsplit_once(FAMILY)?;
        let mut services = SERVICES.iter();
        let service = services.find(|service| service.server.provider == word)?;
        Some(ModelAdapterHosted(service))
    }

    fn about(&self) -> About {
        self.0.about()
    }

    fn write(&self, ask: Ask, _account: Account, request: Request) -> Result<Said, Failure> {
        self.0.write(ask, request)
    }

    fn hear(&self, piece: Piece) -> Heard {
        self.0.hear(piece)
    }

    fn read(&self, answer: Answer) -> Told {
        self.0.read(answer)
    }
}
