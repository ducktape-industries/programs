//! What the other programs of the network ask triggers by a trait: of one time a trigger was met as a thing
//! people talk about, to hear that a figure was read, and which figure of its own shows that some trigger is
//! judged no more. Its notices are worded by who keeps them.
use std::future::{Future, ready};

use ::program::{Ctx, Error, ExecCtx, QueryCtx};
use figures_trait::{Definition, Figures, Of, Own, Source, Takes, Tongue, Unit};
use resource_trait::{Access, Described, Resources, What};
use sentence::say;
use subscriber_trait::{Announcement, Subscriber};

use crate::sentences::PACK;
use crate::{Triggers, figures, judging, talked};

impl Resources for Triggers {
    fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
        talked::access(ctx, kind, id)
    }

    fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
        talked::describe(ctx, what)
    }
}

fn heard(ctx: &ExecCtx, activity: &Announcement) -> Result<(), Error> {
    if activity.kind != figures::READ {
        return Ok(());
    }
    for address in &activity.addresses {
        if let Some(figure) = figures::read_at(address) {
            judging::read(ctx, &figure)?;
        }
    }
    Ok(())
}

impl Subscriber for Triggers {
    fn heard(
        ctx: &Ctx,
        activity: Announcement,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        ready(heard(ctx, &activity))
    }
}

impl notifier_trait::Notifier for Triggers {}

/// How long the trigger that waited the longest was not judged. It is one value however many triggers
/// stand, so the one that watches for silent triggers does not fall silent by their number.
fn unjudged_for() -> Definition {
    let words = || (say!(unjudged_for), say!(unjudged_for_means));
    let (title, meaning, also) = Tongue::each(&PACK, words);
    Definition {
        title,
        meaning,
        also,
        unit: Unit::Microseconds,
        of: Of::Network,
        takes: Takes::Since,
        source: Source {
            query: r#""longest_unjudged""#.to_owned(),
            at: "/longest_unjudged/judged".to_owned(),
            thing: None,
            per: None,
        },
    }
}

impl Figures for Triggers {
    fn figures() -> Vec<Own> {
        vec![Own {
            word: "unjudged-for".to_owned(),
            figure: unjudged_for(),
        }]
    }
}
