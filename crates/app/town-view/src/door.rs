//! Town's door. Until a computer of the network runs the field there is none to walk in, so this
//! stands in its place: the press that opens Town, what it waits for, or why nobody could run it.
//! sessions keeps that of the room town names, and the press sends town's own `prepare`.
use abi::session::{Failure, unled};
use view::prelude::*;
use view::{Div, Stateful};

use crate::Town;

/// Whether the field can be walked in now, and the press on its way that opens it.
#[derive(Default)]
pub(crate) struct Door {
    standing: Reread<Option<Shut>>,
    opening: Option<Task<()>>,
    refusal: Option<String>,
}

/// Why nobody walks in the field yet.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Shut {
    Unopened,
    Waiting,
    Failed(Failure),
}

impl Door {
    pub(crate) fn is_open(&self) -> bool {
        self.standing.ready() == Some(&None)
    }

    pub(crate) fn is_shut(&self) -> bool {
        self.shut().is_some()
    }

    fn shut(&self) -> Option<&Shut> {
        self.standing.ready()?.as_ref()
    }
}

impl Shut {
    fn says(&self) -> [SharedString; 2] {
        match self {
            Self::Unopened => [
                say!(town_is_not_open_yet).into(),
                say!(open_it_once_and_everyone).into(),
            ],
            Self::Waiting => [
                say!(waiting_for_computer_to_run).into(),
                say!(it_opens_here_by_itself).into(),
            ],
            Self::Failed(failure) => [say!(town_could_not_open).into(), cause(failure).into()],
        }
    }

    fn press(&self) -> Option<SharedString> {
        match self {
            Self::Unopened => Some(say!(open_town).into()),
            Self::Waiting => None,
            Self::Failed(_) => Some(design::TRY_AGAIN.into()),
        }
    }
}

impl Town {
    pub(crate) fn is_outside(&self) -> bool {
        let stay = &self.runtime.stay;
        let keeps_out = stay.door.is_shut() | stay.door.standing.unread().is_some();
        let is_on_screen = stay.controller.as_ref().is_some_and(|field| field.ready());
        keeps_out & !is_on_screen
    }

    pub(crate) fn follow_door(&mut self, cx: &mut Context<Self>) {
        let signed_in = self.runtime.session.account.is_some();
        let unasked = signed_in & self.runtime.stay.door.standing.is_idle();
        if unasked {
            self.read_door(cx);
        }
    }

    fn read_door(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |town| &mut town.runtime.stay.door.standing,
            |_, reading| standing(reading.host()),
            Self::read_door,
            Self::door_landed,
        );
    }

    fn door_landed(&mut self, cx: &mut Context<Self>) {
        let stay = &mut self.runtime.stay;
        stay.door.refusal = None;
        let waits_at_the_door = stay.door.is_shut() & stay.watch.is_none();
        if waits_at_the_door {
            stay.failed = false;
        }
        self.open_watch(cx);
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        let door = &mut self.runtime.stay.door;
        if door.opening.is_some() {
            return;
        }
        let host = cx.host();
        let open = async move {
            let prepare = host.ask::<Submit<town_contract::Contract>>(town_contract::Op::Prepare);
            let answer = prepare.await;
            design::ended(&host.ended(town_contract::PROGRAM, answer).await)
        };
        door.refusal = None;
        door.opening = Some(cx.hear(open, |town, refusal, cx| {
            let lets_go = |town: &mut Self, cx: &mut Context<Self>| {
                town.runtime.stay.door.opening = None;
                cx.notify();
            };
            if refusal.is_none() {
                town.runtime.stay.door.opening = Some(cx.once_read_anew(lets_go));
                return;
            }
            town.runtime.stay.door.refusal = refusal;
            lets_go(town, cx);
        }));
        cx.notify();
    }

    pub(crate) fn door(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        match self.runtime.stay.door.shut() {
            Some(shut) => self.kept_out(shut, window, cx).into_any_element(),
            None => self.unread(window, cx).into_any_element(),
        }
    }

    fn unread(&self, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let (ladder, theme) = (window.ladder(), *cx.global::<Theme>());
        let standing = &self.runtime.stay.door.standing;
        let why = standing.unread().map(design::sentence).unwrap_or_default();
        let said = say!(town_unavailable, why);
        if standing.is_tried() {
            return design::refused_again("town-door", said, &ladder, &theme);
        }
        let again = cx.listener(|town: &mut Town, _: &ClickEvent, _, cx| town.read_door(cx));
        design::refused("town-door", said, &ladder, &theme, again)
    }

    fn kept_out(&self, shut: &Shut, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let (ladder, theme) = (window.ladder(), *cx.global::<Theme>());
        let door = &self.runtime.stay.door;
        let [title, detail] = shut.says();
        let foot = div().mt(design::space::SM);
        let foot = match shut.press() {
            Some(label) => {
                let open = cx.listener(|town: &mut Town, _: &ClickEvent, _, cx| town.open(cx));
                let button = design::button("town-open", label, &ladder, &theme, open);
                let button = button.kind(design::Kind::Primary).small();
                foot.child(button.busy(door.opening.is_some()))
            }
            None => foot.child(design::spinner_after(div().id("town-waits"), &theme)),
        };
        let refusal = door.refusal.clone().map(|why| {
            let line = div().id("town-open-refused").text_center();
            let line = line.text_type(ladder.secondary).text_color(theme.danger);
            design::alerted(line.child(why))
        });
        let screen = design::empty_state("town-door", "map", title, detail, &ladder, &theme);
        design::announced(screen.size_full())
            .child(foot)
            .children(refusal)
    }
}

async fn standing(host: Host) -> Result<Option<Shut>, Error> {
    let room = host.query(town_contract::ask::Room).await?;
    let session = sessions_contract::Session {
        program: room.program,
        room: room.room,
    };
    let row = sessions_contract::ask::Session(session.clone());
    let row = host.query(row).await?.filter(|row| !row.ended);
    let Some(row) = row else {
        return Ok(Some(Shut::Unopened));
    };
    if row.leader.is_some() {
        return Ok(None);
    }
    let failure = sessions_contract::ask::Failure(session);
    let failure = host.query(failure).await?;
    Ok(Some(failure.map_or(Shut::Waiting, Shut::Failed)))
}

fn cause(failure: &Failure) -> String {
    match failure.reason.as_str() {
        unled::CODE_MISSING => say!(this_network_no_longer_holds).into(),
        unled::CODE_REFUSED => say!(towns_code_cannot_run).into(),
        unled::COMMIT_REFUSED => say!(network_refused_to_save_town).into(),
        unled::TOO_LARGE => say!(town_grew_too_large_to).into(),
        _ => failure.detail.clone(),
    }
}

#[cfg(test)]
pub(crate) mod tests;
