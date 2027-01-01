//! The conversation about one time a trigger was met: everyone reads it and posts there, it keeps no
//! threads, whoever has it hears what is said, and it closes once it is over and what it was is written
//! down. Whoever is woken is told there, as a notice that tags them, and that they have it is said to
//! whoever keeps the network's notices.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use messaging_trait::{News, Notice, Post, Said, Status, message_id};
use notifications_trait::{Report, Strength};
use notifier_trait::{Actor, Object, Reason};
use resource_trait::{
    Access, Address, Described, Hearing, Label, Level, Posting, Readers, Resource, What,
};

use crate::state::{FIRINGS, TRIGGERS};
use crate::{FIRING, Firing, Trigger, firing_named, firing_step, telling};

const TRIGGER: &str = "trigger";

fn talked_about(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Firing>, Error> {
    match firing_named(id).filter(|_| kind == FIRING) {
        Some(named) => FIRINGS.get(ctx, &named),
        None => Ok(None),
    }
}

pub(crate) fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
    let firing = talked_about(ctx, kind, id)?;
    Ok(firing.map(|firing| Access {
        readers: Readers::Anyone,
        posting: match firing.is_settled() {
            true => Posting::Closed,
            false => Posting::Anyone,
        },
        hearing: Some(Hearing {
            owner: Some(firing.holder),
            level: Level::All,
        }),
        apart: false,
        threads: false,
        tells_around: false,
        rules: None,
    }))
}

pub(crate) fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
    let (kind, id) = match what {
        What::Object { kind, id, part } if part.is_empty() => (kind, id),
        What::Object { .. } | What::Item { .. } => return Ok(None),
        What::Link { tail } => match <[String; 1]>::try_from(tail) {
            Ok([step]) => (FIRING.to_owned(), step),
            Err(_) => return Ok(None),
        },
    };
    let Some(firing) = talked_about(ctx, &kind, &id)? else {
        return Ok(None);
    };
    let trigger = TRIGGERS.get(ctx, &firing.trigger)?;
    Ok(trigger.map(|trigger| Described {
        at: Address::of(resource(ctx, &firing)),
        seq: None,
        label: Some(Label {
            title: trigger.terms.words,
            path: vec![id],
        }),
    }))
}

pub(crate) fn resource(ctx: &QueryCtx, firing: &Firing) -> Resource {
    crate::resource(ctx.env().program.as_str(), firing.trigger, firing.n)
}

/// What a notice says at a glance, and in full.
pub(crate) struct Words {
    pub glance: String,
    pub whole: String,
}

fn post(ctx: &ExecCtx, trigger: &Trigger, firing: &mut Firing, status: Status, said: Words) {
    let step = firing_step(firing.trigger, firing.n);
    firing.said += 1;
    let notice = Notice {
        kind: TRIGGER.to_owned(),
        group: format!("{TRIGGER}-{step}"),
        subject: trigger.terms.words.clone(),
        link: telling::link(ctx, firing.trigger, firing.n),
        status,
        detail: said.glance,
        concerns: vec![firing.holder],
    };
    let post = Post {
        at: Address::of(resource(ctx, firing)),
        message_id: message_id(&ctx.env().program, &format!("{step}-{}", firing.said)),
        said: Said::Notice {
            notice,
            text: Some(format!("<@{}> {}", firing.holder, said.whole)),
            by: None,
        },
        author: None,
    };
    messaging_trait::post(ctx, post);
}

/// Asks whoever has it to see to it: an agent opens a conversation of its own for what a program asks
/// it at a resource of the program's with work under way.
pub(crate) fn asks(ctx: &ExecCtx, trigger: &Trigger, firing: &mut Firing, said: Words) {
    post(ctx, trigger, firing, Status::Running, said);
}

pub(crate) fn tells(ctx: &ExecCtx, trigger: &Trigger, firing: &mut Firing, said: Words) {
    post(ctx, trigger, firing, Status::Note, said);
}

/// Who may post there, or whose it is, is another by now.
pub(crate) fn changed(ctx: &ExecCtx, firing: &Firing) {
    messaging_trait::try_changed(ctx, resource(ctx, firing), News::Access);
}

/// Says who has it now, or that nobody has it any more.
pub(crate) fn is_with(
    ctx: &ExecCtx,
    trigger: &Trigger,
    firing: &Firing,
    holder: Option<AccountNumber>,
) {
    let step = firing_step(firing.trigger, firing.n);
    let Ok(object) = Object::new(FIRING, step) else {
        return;
    };
    let relations = holder.map(|recipient| {
        let relation = notifications_trait::Relation {
            recipient,
            reason: Reason::Assignment,
            detail: Vec::new(),
        };
        relation.noted(Some(Strength::Quiet))
    });
    let report = Report {
        object,
        actor: Actor::Account(trigger.set.by),
        relations: relations.into_iter().collect(),
    };
    notifications_trait::try_report(ctx, vec![report]);
}
