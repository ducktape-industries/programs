//! The asks of one command that are being answered: each goes on beside the wait for the command's
//! next one, so an op that takes a while to land holds up no ask made while it does.
use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::task::{Context, Poll};

use crate::answer::Refused;

type Answer<'a> = Pin<Box<dyn Future<Output = Result<(), Refused>> + 'a>>;

#[derive(Default)]
pub(crate) struct InAnswer<'a>(Vec<(String, Answer<'a>)>);

impl<'a> InAnswer<'a> {
    pub(crate) fn held(&self) -> Vec<String> {
        self.0.iter().map(|(ask, _)| ask.clone()).collect()
    }

    pub(crate) fn takes(
        &mut self,
        ask: String,
        answer: impl Future<Output = Result<(), Refused>> + 'a,
    ) {
        self.0.push((ask, Box::pin(answer)));
    }

    fn go_on(&mut self, context: &mut Context<'_>) -> Result<(), Refused> {
        let mut said = Vec::new();
        self.0
            .retain_mut(|(_, answer)| match answer.as_mut().poll(context) {
                Poll::Ready(answered) => {
                    said.push(answered);
                    false
                }
                Poll::Pending => true,
            });
        said.into_iter().collect()
    }

    pub(crate) async fn beside<T>(
        &mut self,
        waited: impl Future<Output = Result<T, Refused>>,
    ) -> Result<T, Refused> {
        let mut waited = pin!(waited);
        poll_fn(|context| match self.go_on(context) {
            Ok(()) => waited.as_mut().poll(context),
            Err(refused) => Poll::Ready(Err(refused)),
        })
        .await
    }

    pub(crate) async fn over(&mut self) -> Result<(), Refused> {
        let left = self.0.drain(..).map(|(_, answer)| answer);
        program::all(left).await.into_iter().collect()
    }
}
