//! What an agent can answer with, read while a form picks it: the providers whose accounts stand, and
//! the models of the one picked, which harness is asked to list anew as it is picked.
use view::methods::Submitted;
use view::prelude::*;

use crate::log_refused;
use crate::read::{self, Offered, Provided};

#[derive(Default)]
pub(crate) struct Offers {
    pub(crate) providers: Reread<Vec<Provided>>,
    pub(crate) models: Reread<Offered>,
    stands: bool,
    picked: Option<String>,
    listed: Option<String>,
}

impl Offers {
    /// `picked` is what the form that stands holds, `None` once none does.
    pub(crate) fn follow(&mut self, picked: Option<Option<String>>, cx: &mut Context<Self>) {
        let Some(picked) = picked else {
            return self.rest();
        };
        self.picked = picked;
        if !std::mem::replace(&mut self.stands, true) {
            self.read_providers(cx);
        }
        let Some(provider) = self.picked.clone() else {
            return;
        };
        if self.listed.as_ref() != Some(&provider) {
            self.listed = Some(provider.clone());
            let held = self.models.ready();
            if held.is_none_or(|offered| offered.provider != provider) {
                self.models.set_aside();
            }
            self.list(provider, cx);
            self.read_models(cx);
        }
    }

    fn rest(&mut self) {
        self.stands = false;
        self.listed = None;
        self.providers.rest();
        self.models.rest();
    }

    /// The provider was pressed: its models are listed again, though it was the one picked.
    pub(crate) fn pressed(&mut self) {
        self.listed = None;
    }

    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        if self.stands {
            self.read_providers(cx);
            self.read_models(cx);
        }
    }

    fn read_providers(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |offers| &mut offers.providers,
            |_, reading| read::providers(reading.host()),
            Self::read_providers,
        );
    }

    fn read_models(&mut self, cx: &mut Context<Self>) {
        let Some(provider) = self.picked.clone() else {
            return;
        };
        cx.reread(
            self,
            |offers| &mut offers.models,
            move |_, reading| read::models(reading.host(), provider),
            Self::read_models,
        );
    }

    fn list(&mut self, provider: String, cx: &mut Context<Self>) {
        let host = cx.host();
        let list = harness_contract::Op::ListModels { provider };
        let asked = (host.unfelt()).ask::<Submit<harness_contract::Contract>>(list);
        cx.land(asked, move |_, asked, _| match asked {
            Ok(Submitted::Refused { refusal, .. }) | Err(refusal) => {
                log_refused(&host, "a provider's list of models", &refusal)
            }
            Ok(_) => {}
        })
        .detach();
    }
}
