//! Email's notifier, which the app runs whether or not Email is open: it keeps this device among its
//! account's others, so that a new one opens the mail an older one reads.
use conversations_sealed::{Devices, Sealed};
use view::Notifier;
use view::prelude::*;

use crate::member::Mailboxes;

pub struct EmailDevices {
    _devices: Entity<Devices<Sealed<Mailboxes>>>,
}

impl Notifier for EmailDevices {
    const NAME: &'static str = crate::sentences::email.english();
    const CAPABILITIES: &'static [Capability] = Devices::<Sealed<Mailboxes>>::CAPABILITIES;

    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            _devices: cx.new(Devices::keep),
        }
    }
}
