//! What the other programs of the network ask forge-ci by a trait: to hear what was announced where a
//! workflow file listens, and which of its answers are worth following.
use ::program::{Error, ExecCtx};
use figures_trait::{Figures, Own};
use subscriber_trait::{Announcement, Subscriber};

use crate::{ForgeCi, figures, hearing};

impl Subscriber for ForgeCi {
    fn heard(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
        hearing::announced(ctx, &activity)
    }
}

impl Figures for ForgeCi {
    fn figures() -> Vec<Own> {
        figures::own()
    }
}
