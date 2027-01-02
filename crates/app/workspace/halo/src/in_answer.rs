//! The asks of one command that are being answered: each goes on beside the wait for the command's
//! next one, so an op that takes a while to land holds up no ask made while it does. The bundle an
//! answer leaves is let go beside them, and holds up neither.
use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::task::{Context, Poll};

use crate::answer::Refused;
use crate::named::{Bundle, LettingGo};

/// Whether the command heard its answer, and the bundle that nothing needs any more since.
pub(crate) struct Answered {
    pub(crate) heard: Result<(), Refused>,
    pub(crate) left: Option<Bundle>,
}

type Answer<'a> = Pin<Box<dyn Future<Output = Answered> + 'a>>;

pub(crate) struct InAnswer<'a, 'c> {
    asks: Vec<(String, Answer<'a>)>,
    letting_go: &'a mut LettingGo<'c>,
}

impl<'a, 'c> InAnswer<'a, 'c> {
    pub(crate) fn none_yet(letting_go: &'a mut LettingGo<'c>) -> InAnswer<'a, 'c> {
        InAnswer {
            asks: Vec::new(),
            letting_go,
        }
    }

    pub(crate) fn held(&self) -> Vec<String> {
        self.asks.iter().map(|(ask, _)| ask.clone()).collect()
    }

    pub(crate) fn takes(&mut self, ask: String, answer: impl Future<Output = Answered> + 'a) {
        self.asks.push((ask, Box::pin(answer)));
    }

    fn go_on(&mut self, context: &mut Context<'_>) -> Result<(), Refused> {
        let mut heard = Ok(());
        self.asks
            .retain_mut(|(_, answer)| match answer.as_mut().poll(context) {
                Poll::Ready(answered) => {
                    if let Some(bundle) = answered.left {
                        self.letting_go.takes(bundle);
                    }
                    if heard.is_ok() {
                        heard = answered.heard;
                    }
                    false
                }
                Poll::Pending => true,
            });
        self.letting_go.go_on(context);
        heard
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
        let mut heard = Ok(());
        poll_fn(|context| {
            let now = self.go_on(context);
            if heard.is_ok() {
                heard = now;
            }
            match self.asks.is_empty() {
                true => Poll::Ready(()),
                false => Poll::Pending,
            }
        })
        .await;
        heard
    }
}
