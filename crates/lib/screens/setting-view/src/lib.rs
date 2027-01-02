//! One setting of the whole network on the screen of the program that keeps it: who reads it, the votes that are open, what
//! a press sent and what came of it (README).

#[macro_use(say)]
extern crate view as _;

#[cfg(feature = "testing")]
pub mod testing;
pub mod ui;

use program::Act;
use schedule_view::Reader;
use validators_role::{Motion, act as asks_for};
use view::design::Ladder;
use view::host::{Ended, is_declined};
use view::methods::{FrameLayout, HostSession, Session};
use view::prelude::*;
use view::{Div, Seat, Whose};
use vote_view::open::{self, Open};
use vote_view::voters::Voters;

/// The votes that are open, and whom one started here asks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Votes {
    pub open: Open,
    pub voters: Voters,
}

impl Votes {
    /// Whether a vote the reader starts passes as it is asked for.
    pub fn pass_at_once(&self) -> bool {
        self.voters.pass_at_once(self.open.needed)
    }
}

#[derive(Default)]
pub struct Setting {
    pub chain: String,
    pub reader: Reader,
    pub votes: Reread<Votes>,
    /// The program that shows what the network runs.
    software: Seat,
    problems: Vec<String>,
    /// How the screen that frames this one lays it out.
    layout: FrameLayout,
    whose: Whose,
    /// The press that is on its way, by its id.
    busy: Option<String>,
    acting: Option<Task<()>>,
    pub results: design::Results,
}

/// A screen of one setting.
pub trait Keeps: View {
    fn setting(&self) -> &Setting;

    fn setting_mut(&mut self) -> &mut Setting;

    /// Lets go of what was read of another network or for another account.
    fn forget(&mut self);

    /// Reads what its own program says of the setting.
    fn read(&mut self, cx: &mut Context<Self>);

    /// What is said over the content, right under the title, such as that a link opened nothing here.
    fn over_content(&self, _: &Ladder, _: &Theme, _: &Context<Self>) -> Option<Div> {
        None
    }
}

impl Setting {
    /// The setting of the network `chain` as `reader` sees it, for a page that hears itself who reads.
    pub fn of(chain: String, reader: Reader) -> Self {
        Self {
            chain,
            reader,
            ..Self::default()
        }
    }

    pub fn is_busy(&self) -> bool {
        self.busy.is_some()
    }

    pub fn is_busy_with(&self, press: &str) -> bool {
        self.busy.as_deref() == Some(press)
    }

    /// What the reader is told once a vote that does what `does` says was asked for.
    pub fn asked_for(&self, does: &str) -> String {
        match self.votes.ready().is_some_and(Votes::pass_at_once) {
            true => say!(sent_does, does),
            false => say!(asked_for_approval_does, does),
        }
    }

    /// The page of the last press closes: what that press waited for is heard no more, and why it was refused goes too.
    pub fn stops(&mut self) {
        self.busy = None;
        self.acting = None;
        self.problems = Vec::new();
    }

    /// Takes the session told, and says whether somebody else reads now and whether anything has to be read again.
    fn seated(&mut self, session: &Session) -> (bool, bool) {
        let is_another = self.whose.changes(session);
        if is_another {
            *self = Self {
                layout: self.layout,
                whose: std::mem::take(&mut self.whose),
                ..Self::default()
            };
        }
        let reader = Reader::of(session);
        let is_as_it_was = (&self.chain, &self.reader) == (&session.chain_id, &reader);
        self.chain.clone_from(&session.chain_id);
        self.reader = reader;
        (is_another, !is_as_it_was)
    }
}

pub fn attach<V: Keeps>(cx: &mut Context<V>) {
    cx.follow::<HostSession>((), |view: &mut V, session, cx| match session {
        Ok(session) => seated(view, &session, cx),
        Err(refusal) => cx.log_refused("the session", &refusal),
    })
    .detach();
    cx.follow_framing(|view, framing, cx| match framing {
        Ok(framing) => {
            view.setting_mut().layout = framing.layout;
            cx.notify();
        }
        Err(refusal) => cx.log_refused("the frame", &refusal),
    })
    .detach();
}

fn seated<V: Keeps>(view: &mut V, session: &Session, cx: &mut Context<V>) {
    let (is_another, reads) = view.setting_mut().seated(session);
    if is_another {
        view.forget();
    }
    if reads {
        cx.host().ask_refused_anew();
        cx.follow_seat(
            view,
            software_trait::NAME,
            |view| &mut view.setting_mut().software,
            |_, _| {},
        );
        read_votes(view, cx);
        view.read(cx);
    }
    cx.notify();
}

pub fn read_votes<V: Keeps>(view: &mut V, cx: &mut Context<V>) {
    cx.reread(
        view,
        |view| &mut view.setting_mut().votes,
        |view, reading| {
            let (host, account) = (reading.host(), view.setting().reader.account);
            async move {
                let (open, voters) =
                    futures::try_join!(open::read(&host, account), Voters::read(&host, account))?;
                Ok(Votes { open, voters })
            }
        },
        read_votes,
    );
}

/// Has each validator's person asked for `motion`, with `note` for whoever approves it. `does` is what the reader is told it
/// does.
pub fn asks<V: Keeps>(
    view: &mut V,
    press: String,
    (motion, note): (Motion, String),
    does: &str,
    cx: &mut Context<V>,
) {
    let done = view.setting().asked_for(does);
    let from = None;
    let work = sends(cx.host(), asks_for::Propose { motion, note, from });
    act(view, press, done, work, cx);
}

/// Sends an op of a role to the program that fills it, and answers why it was not kept, or a refusal where the reader
/// declined it.
pub async fn sends<A: Act>(host: Host, op: A) -> Result<Vec<String>, Error> {
    match host.act(op).await {
        Ended::Unsent(refusal) if is_declined(&refusal) => Err(refusal),
        ended => Ok(design::ended(&ended).into_iter().collect()),
    }
}

/// Does what the press of the id `press` asks for, one at a time. `done` is said once the page has read what came of it.
pub fn act<V: Keeps>(
    view: &mut V,
    press: String,
    done: String,
    work: impl Future<Output = Result<Vec<String>, Error>> + 'static,
    cx: &mut Context<V>,
) {
    run(
        view,
        press,
        work,
        |view, ended, cx| came(view, ended, done, cx),
        cx,
    );
}

/// Does the `work` of the press of the id `press`, one at a time, for a page that goes on by itself from what `landed`
/// hears of it. The press stays busy until [`came`] or [`Setting::stops`].
pub fn run<V: Keeps, T: 'static>(
    view: &mut V,
    press: String,
    work: impl Future<Output = T> + 'static,
    landed: impl FnOnce(&mut V, T, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) {
    let setting = view.setting_mut();
    if setting.is_busy() {
        return;
    }
    setting.busy = Some(press);
    setting.problems = Vec::new();
    setting.acting = Some(cx.hear(work, landed));
    cx.notify();
}

/// What a press came to: why it was refused, a line each and none where it was done, or a refusal where the reader
/// declined it. `done` is said once the page has read what came of it.
pub fn came<V: Keeps>(
    view: &mut V,
    ended: Result<Vec<String>, Error>,
    done: String,
    cx: &mut Context<V>,
) {
    let setting = view.setting_mut();
    cx.notify();
    setting.problems = match ended {
        Ok(problems) => problems,
        Err(refusal) if is_declined(&refusal) => {
            setting.busy = None;
            return;
        }
        Err(refusal) => vec![design::sentence(&refusal)],
    };
    let is_done = setting.problems.is_empty();
    if !is_done {
        setting.busy = None;
    }
    setting.acting = Some(cx.once_read_anew(move |view: &mut V, cx| {
        if is_done {
            let setting = view.setting_mut();
            setting.busy = None;
            setting.results.say(done);
        }
        cx.notify();
    }));
}

view::sentences!();
