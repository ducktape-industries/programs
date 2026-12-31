//! What brings a person or a device in: the invite just made (the host's text, kept on identity until
//! a device uses it or it is withdrawn), the reader's invites nobody used, and what leads a device
//! here from elsewhere. It is read while its page is shown.
use identity_contract::{AccountNumber, LONGEST_INVITE_MINUTES, Op, UnusedInvite, ask};
use meeting_view::Way;
use store::PageRequest;
use validators_role::QueryPolicy;
use view::prelude::*;
use view::{Ended, Paged, Published, Task};

use crate::approvals::ended;
use crate::{Members, words};

pub(crate) const COPY: &str = "invites/device/copy";

impl meeting_view::Meets for Members {
    fn meeting(&mut self) -> &mut meeting_view::Meeting {
        &mut self.meeting
    }

    fn way_was_read(&mut self, cx: &mut Context<Self>) {
        match &self.device.next {
            Next::None if self.device.prepares() => self.prepare_invite(cx),
            Next::Preparing { way, .. } | Next::Ready { way, .. } if *way != self.meeting.way() => {
                self.prepare_invite(cx)
            }
            _ => {}
        }
    }
}

/// How long a new invite works, of what Invites offers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Lasts {
    Hour,
    Day,
    #[default]
    Longest,
}

impl Lasts {
    pub(crate) const ALL: [Lasts; 3] = [Lasts::Hour, Lasts::Day, Lasts::Longest];

    fn minutes(self) -> u32 {
        match self {
            Lasts::Hour => 60,
            Lasts::Day => 24 * 60,
            Lasts::Longest => LONGEST_INVITE_MINUTES,
        }
    }

    pub(crate) fn said(self) -> &'static str {
        match self {
            Lasts::Hour => say!(one_hour),
            Lasts::Day => say!(one_day),
            Lasts::Longest => say!(three_days),
        }
    }
}

/// The account the page is shown to; how long the next invite will work; the invite just made;
/// those that account made that still stand on identity, each with its end and withdrawn by its
/// key; the one write out, the one withdrawn last, which the read before it still names, what
/// refused one, and the copy.
#[derive(Default)]
pub(crate) struct DeviceInviting {
    maker: Option<AccountNumber>,
    queries: Reread<Option<QueryPolicy>>,
    pub(crate) published: Published,
    pub(crate) lasts: Lasts,
    pub(crate) made: Option<MadeInvite>,
    pub(crate) standing: Option<Paged<UnusedInvite, Members>>,
    pub(crate) next: Next,
    pub(crate) out: Option<InviteWrite>,
    pub(crate) withdrawn: Option<Vec<u8>>,
    pub(crate) problem: Option<InviteRefused>,
    pub(crate) uncopied: Option<String>,
    pub(crate) answers: design::Answers,
}

/// A local key, not an invitation until the person asks to keep it on identity.
#[derive(Default)]
pub(crate) enum Next {
    #[default]
    None,
    Preparing {
        way: Way,
        _read: Task<()>,
    },
    Ready {
        way: Way,
        invite: DeviceInvite,
    },
    Unsupported,
    Refused(String),
}

/// What an invite's write was refused for: the making of one, or the withdrawal of the one whose
/// key it names.
pub(crate) struct InviteRefused {
    pub(crate) withdraws: Option<Vec<u8>>,
    pub(crate) said: String,
}

/// Where on Invites a device invite stands: the one just made, or those made before.
#[derive(PartialEq)]
pub(crate) enum InvitePart {
    Made,
    Unused,
}

/// An invite's write on its way, by the key of its invite: the one being made, or one being withdrawn.
pub(crate) struct InviteWrite {
    pub(crate) key: Vec<u8>,
    pub(crate) withdraws: bool,
    pub(crate) _sending: Task<()>,
}

impl DeviceInviting {
    pub(crate) fn anyone_reads(&self) -> bool {
        matches!(
            (self.queries.ready(), self.queries.refused()),
            (Some(Some(QueryPolicy::Open | QueryPolicy::Signed)), None)
        )
    }

    fn prepares(&self) -> bool {
        self.maker.is_some() && !self.makes()
    }

    pub(crate) fn makes(&self) -> bool {
        (self.out.as_ref()).is_some_and(|out| !out.withdraws)
    }

    pub(crate) fn withdraws(&self, key: &[u8]) -> bool {
        (self.out.as_ref()).is_some_and(|out| out.withdraws && out.key == key)
    }

    pub(crate) fn has_made(&self, key: &[u8]) -> bool {
        (self.made.as_ref()).is_some_and(|made| made.invite.key == key)
    }

    /// Whether the key's invite stands among the others. The one being made doesn't: identity lists it before its
    /// write answers, and its card comes only with that answer.
    pub(crate) fn lists(&self, key: &[u8]) -> bool {
        let is_gone = self.withdrawn.as_deref() == Some(key);
        let is_being_made = self.makes() && self.out.as_ref().is_some_and(|out| out.key == key);
        !(is_gone | is_being_made | self.has_made(key))
    }

    /// The refusal of a write pressed in `part`.
    pub(crate) fn refused(&self, part: InvitePart) -> Option<&str> {
        let refused = self.problem.as_ref()?;
        let pressed_in = match &refused.withdraws {
            Some(key) if !self.has_made(key) => InvitePart::Unused,
            _ => InvitePart::Made,
        };
        (pressed_in == part).then_some(refused.said.as_str())
    }
}

/// The invite just made: when it ends, its code where its text is a link, whether it brings in only a
/// device on a network of its own with a computer of this one, which it then names, and whether it was
/// used, which `_stands` hears: identity says so apart from its having run out.
pub(crate) struct MadeInvite {
    pub(crate) invite: DeviceInvite,
    pub(crate) until: u64,
    pub(crate) code: Option<design::Qr>,
    pub(crate) nearby: bool,
    pub(crate) used: bool,
    pub(crate) _stands: Standing,
}

/// `stray` is what is said of an invite that says nowhere where a computer is, where no server leads here either: it
/// would bring nobody in, so none is kept.
async fn device_invite(
    host: Host,
    made: DeviceInvite,
    lasts: Lasts,
    stray: Option<String>,
) -> Result<Option<(DeviceInvite, u64)>, String> {
    if let Some(why) = stray.filter(|_| !meeting_view::says_where(&made.text)) {
        return Err(why);
    }
    let keep = Op::InviteFor {
        key: made.key.clone(),
        minutes: lasts.minutes(),
    };
    let ended = ended(host, keep).await;
    if ended.is_declined() {
        return Ok(None);
    }
    let Ended::Applied(output) = &ended else {
        return Err(design::ended(&ended).unwrap_or_default());
    };
    let until = abi::decode(output).map_err(|fault| fault.sentence)?;
    Ok(Some((made, until)))
}

impl Members {
    pub(crate) fn add_computer(&mut self, cx: &mut Context<Self>) {
        let computers = self.computers.program();
        let link =
            computers.and_then(|at| ducklink::mint(&self.chain, at, &[halo_role::link::ADD]));
        if let Some(link) = link {
            cx.host().open_link(&link);
        }
    }

    pub(crate) fn invites_last(&mut self, lasts: Lasts, cx: &mut Context<Self>) {
        self.device.lasts = lasts;
        cx.notify();
    }

    pub(crate) fn make_device_invite(&mut self, cx: &mut Context<Self>) {
        let busy = self.device.out.is_some() || self.meeting.is_reading();
        if busy {
            return;
        }
        let invite = match std::mem::take(&mut self.device.next) {
            Next::Ready { invite, .. } => invite,
            other => {
                self.device.next = other;
                return;
            }
        };
        let key = invite.key.clone();
        let network = words::network(&self.chain);
        let names_no_server = self.meeting.names_no_server();
        let stray = names_no_server.then(|| meeting_view::ui::says_no_where(network));
        let making = device_invite(cx.host(), invite, self.device.lasts, stray);
        let making = cx.hear(making, |view: &mut Self, made, cx| {
            view.device.out = None;
            match made {
                Ok(None) => {}
                Ok(Some(made)) => {
                    view.device.uncopied = None;
                    view.device.answers.rest();
                    view.device.made = Some(Self::made_invite(made, cx));
                    view.results.say(say!(invite_made));
                }
                Err(said) => {
                    view.device.problem = Some(InviteRefused {
                        withdraws: None,
                        said,
                    })
                }
            }
            view.prepare_invite(cx);
        });
        self.device.problem = None;
        self.device.out = Some(InviteWrite {
            key,
            withdraws: false,
            _sending: making,
        });
        cx.notify();
    }

    fn made_invite((invite, until): (DeviceInvite, u64), cx: &mut Context<Self>) -> MadeInvite {
        let key = invite.key.clone();
        let stands = cx.watch(ask::UnusedInvite { key }, |view: &mut Self, unused, cx| {
            if let (Ok(None), Some(made)) = (unused, view.device.made.as_mut()) {
                made.used = true;
                cx.notify();
            }
        });
        let is_link = invite.text.contains("://");
        MadeInvite {
            code: is_link.then(|| design::Qr::of(&invite.text)).flatten(),
            nearby: meeting_view::says_where(&invite.text),
            until,
            invite,
            used: false,
            _stands: stands,
        }
    }

    /// Reads them while their page is shown, and rests them otherwise; the one made and a write on
    /// its way stay.
    pub(crate) fn follow_invites(&mut self, is_shown: bool, cx: &mut Context<Self>) {
        let maker = self.me.filter(|_| is_shown);
        if self.device.maker == maker {
            return;
        }
        self.device.maker = maker;
        self.read_device_invites(cx);
        if maker.is_none() {
            self.device.queries = Reread::default();
            self.device.published = Published::default();
            return;
        }
        cx.stand(
            self,
            |view| &mut view.device.queries,
            validators_role::ask::Settings { at_height: None },
            |settings| settings.read().map(|settings| settings.queries),
            |_, _| {},
        );
        cx.follow_publisher(self, |view| &mut view.device.published);
        meeting_view::read(self, cx);
    }

    pub(crate) fn prepare_invite(&mut self, cx: &mut Context<Self>) {
        self.device.next = if self.device.prepares() {
            let way = self.meeting.way();
            let under = way.clone();
            let invite = cx.host().ask::<InviteDevice>(());
            let read = cx.hear(invite, move |view: &mut Self, result, cx| {
                view.device.next = match result {
                    Ok(invite) => Next::Ready { way: under, invite },
                    Err(error) if error.code == refusal::INVITE_UNSUPPORTED => Next::Unsupported,
                    Err(error) => Next::Refused(design::sentence(&error)),
                };
                cx.notify();
            });
            Next::Preparing { way, _read: read }
        } else {
            Next::None
        };
        cx.notify();
    }

    fn read_device_invites(&mut self, cx: &mut Context<Self>) {
        let maker = self.device.maker;
        self.device.next = Next::None;
        self.device.standing = maker.map(|maker| {
            Paged::new(
                move |reading, after| {
                    let page = PageRequest { after, limit: None };
                    let host = reading.host();
                    async move {
                        let invites = host.query(ask::UnusedInvites { maker, page }).await?;
                        let read = invites.items.iter().filter_map(|invite| invite.read());
                        Ok((read.collect(), invites.next))
                    }
                },
                |view: &mut Members| view.device.standing.as_mut(),
                cx,
            )
        });
    }

    pub(crate) fn device_invites_again(&mut self, cx: &mut Context<Self>) {
        if let Some(standing) = &mut self.device.standing {
            standing.reread(cx);
        }
    }

    pub(crate) fn more_device_invites(&mut self, cx: &mut Context<Self>) {
        if let Some(standing) = &mut self.device.standing {
            standing.more(cx);
        }
    }

    pub(crate) fn withdraw_device_invite(&mut self, key: Vec<u8>, cx: &mut Context<Self>) {
        if self.device.out.is_some() {
            return;
        }
        let op = Op::WithdrawInvite { key: key.clone() };
        let withdrawn = key.clone();
        let sending = cx.hear(ended(cx.host(), op), move |view: &mut Self, ended, cx| {
            view.device.out = None;
            let refused = design::ended(&ended);
            let is_gone = refused.is_none();
            view.device.problem = refused.map(|said| InviteRefused {
                withdraws: Some(withdrawn.clone()),
                said,
            });
            if is_gone {
                view.results.say(say!(invite_withdrawn));
                view.device.withdrawn = Some(withdrawn.clone());
            }
            let was_made =
                (view.device.made.as_ref()).is_some_and(|made| made.invite.key == withdrawn);
            if is_gone & was_made {
                view.device.made = None;
                view.device.uncopied = None;
                view.device.answers.rest();
            }
            cx.notify();
        });
        self.device.out = Some(InviteWrite {
            key,
            withdraws: true,
            _sending: sending,
        });
        self.device.problem = None;
        cx.notify();
    }

    pub(crate) fn copy_device_invite(&mut self, cx: &mut Context<Self>) {
        let Some(made) = self.device.made.as_ref() else {
            return;
        };
        let ask = cx.host().ask::<ClipboardWrite>(made.invite.text.clone());
        self.device.uncopied = None;
        let landed = cx.land(ask, |view, written, cx| {
            match written {
                Ok(()) => view.device.answers.give(COPY, cx),
                Err(refusal) => view.device.uncopied = Some(design::sentence(&refusal)),
            }
            cx.notify();
        });
        landed.detach();
    }
}
