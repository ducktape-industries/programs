//! Whether an approval asks for the reader first, and whether this device can: the keys of their account that sign
//! only then, as identity says them (`Guards`), beside how the app checks who is there.
use identity_contract::{Key, PageRequest, RECOVERY_KEY_LABEL, ask};
use view::prelude::*;

use crate::Requests;

#[derive(Default)]
pub(crate) struct Guarded {
    here: GuardHere,
    guards: Reread<Vec<Key>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Approves {
    WithAnyKey,
    /// Each signature here asks for the reader.
    OnceChecked,
    /// No key of this device does what their account wants, and `why` names those that do.
    Elsewhere {
        why: String,
    },
}

impl Guarded {
    pub(crate) fn approves(&self) -> Approves {
        let guards = self.guards.ready().map(Vec::as_slice).unwrap_or_default();
        if guards.is_empty() {
            return Approves::WithAnyKey;
        }
        let is_here = |guard: &Key| {
            let label = guard.label.as_deref();
            let is_a_passkey = identity_contract::is_a_passkey(guard.scheme, label);
            self.here.signs_with(&guard.key, is_a_passkey)
        };
        if guards.iter().any(is_here) {
            return Approves::OnceChecked;
        }
        let keys = named(guards);
        let could = matches!(
            self.here.check,
            Some(PersonCheck::Face | PersonCheck::Finger)
        );
        let why = match could {
            true => say!(this_device_doesnt_approve_yet, keys),
            false => say!(this_device_cant_check_you, keys),
        };
        Approves::Elsewhere { why }
    }
}

/// What the reader knows the keys by, without the words on paper wherever something else does it too.
fn named(guards: &[Key]) -> String {
    let labels = || guards.iter().filter_map(|guard| guard.label.as_deref());
    let devices: Vec<&str> = labels()
        .filter(|label| *label != RECOVERY_KEY_LABEL)
        .collect();
    match devices.is_empty() {
        true => labels().collect::<Vec<_>>().join(", "),
        false => devices.join(", "),
    }
}

impl Requests {
    pub(crate) fn follow_guard(&mut self, cx: &mut Context<Self>) {
        cx.follow::<WatchGuard>((), |view, here, cx| match here {
            Ok(here) => {
                view.guarded.here = here;
                cx.notify();
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("how this device checks its person", &refused),
        })
        .detach();
    }

    pub(crate) fn read_guards(&mut self, cx: &mut Context<Self>) {
        self.guarded.guards = Reread::default();
        let Some(account) = self.reader else {
            return;
        };
        let page = PageRequest::default();
        cx.stand(
            self,
            |view| &mut view.guarded.guards,
            ask::Guards { account, page },
            |guards| guards.items,
            |_, _| {},
        );
    }
}
