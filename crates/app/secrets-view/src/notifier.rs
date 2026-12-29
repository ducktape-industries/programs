//! Secrets' notifier, which the app runs whether or not Secrets is open: it keeps this device among
//! its account's others, so that a new one opens the secrets an older one keeps.
use secrets_sealed::{Devices, InApp};
use view::Notifier;
use view::prelude::*;

pub struct SecretsDevices {
    _devices: Entity<Devices<secrets_sealed::Secrets<InApp>>>,
}

impl Notifier for SecretsDevices {
    const NAME: &'static str = crate::sentences::secrets.english();
    const CAPABILITIES: &'static [Capability] =
        Devices::<secrets_sealed::Secrets<InApp>>::CAPABILITIES;

    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            _devices: cx.new(Devices::keep),
        }
    }
}
