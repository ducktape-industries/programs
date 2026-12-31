//! The accounts, groups and programs a view shows. Drawing a name or a face that is not read asks for it
//! (`Names::wanted`): a question stands for each few accounts drawn, so the view draws again when
//! one of them moves and never reads the ones it does not show. `Found` is a search by name.
use std::collections::BTreeMap;

pub use ::design::names::{Holder, Names, Read, unnamed};
use futures::StreamExt;
use identity_role::{AccountNumber, Known, LinkId, Reference, Sort, Which, ask, name};
use ownership_role::{WhichGroup, WhichMembers};
pub use program::Principal;
use program::abi::BlobId;
use program::abi::open::Open;

use crate::faces::{Faces, Portraits, READ_WITH};
use crate::host::{Error, Host};
use crate::methods::{self, Capability, StoreGet, StoreSet, StoreTurn};
use crate::{Context, Standing, Styled, Task, View};

type Answered = Result<Vec<Option<Open<Known>>>, Error>;
type Held = Result<Vec<Option<AccountNumber>>, Error>;

/// Where a view keeps them.
pub type Of<V> = fn(&mut V) -> &mut Accounts;

/// Where a view keeps them, and what it does once one it shows moved.
struct Shown<V> {
    of: Of<V>,
    then: fn(&mut V, &mut Context<V>),
}

impl<V> Clone for Shown<V> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<V> Copy for Shown<V> {}

impl<V: 'static> Shown<V> {
    fn moved(self, view: &mut V, cx: &mut Context<V>) {
        cx.notify();
        (self.then)(view, cx);
    }
}

const ASKED_TOGETHER: usize = ::store::LISTED as usize;

const KEPT: &str = "known";

struct Question<T> {
    of: Vec<T>,
    refused: Option<Error>,
    _standing: Standing,
}

impl<T: PartialEq> Question<T> {
    fn answered(questions: &mut [Question<T>], asked: &[T], refused: Option<Error>) -> bool {
        let question = questions.iter_mut().find(|held| held.of == asked);
        question.is_some_and(|question| {
            let moved = question.refused != refused;
            question.refused = refused;
            moved
        })
    }

    fn unanswered(&self, known: impl Fn(&T) -> bool) -> Option<&Error> {
        let refused = self.refused.as_ref()?;
        self.of.iter().any(|one| !known(one)).then_some(refused)
    }
}

fn to_ask<T: Clone + PartialEq>(
    questions: &mut Vec<Question<T>>,
    mut fresh: Vec<T>,
) -> Vec<Vec<T>> {
    fresh.retain(|one| !questions.iter().any(|question| question.of.contains(one)));
    if fresh.is_empty() {
        return Vec::new();
    }
    if let Some(last) = questions.pop_if(|question| question.of.len() < ASKED_TOGETHER) {
        fresh.splice(..0, last.of);
    }
    fresh.chunks(ASKED_TOGETHER).map(<[T]>::to_vec).collect()
}

#[derive(Default)]
pub struct Accounts {
    faces: Faces,
    questions: Vec<Question<AccountNumber>>,
    keys: Vec<Question<Vec<u8>>>,
    logos: BTreeMap<LinkId, Standing>,
    afar: BTreeMap<(LinkId, AccountNumber), Standing>,
    groups: BTreeMap<u64, Standing>,
    programs: BTreeMap<String, Task<()>>,
    keeps: bool,
    meeting: Option<Task<()>>,
    keeping: Option<Task<()>>,
    asking: Option<Task<()>>,
}

impl Accounts {
    pub fn follow<V: View>(cx: &mut Context<V>, of: Of<V>) -> Accounts {
        Accounts::follow_then(cx, of, |_, _| {})
    }

    pub fn follow_then<V: View>(
        cx: &mut Context<V>,
        of: Of<V>,
        then: fn(&mut V, &mut Context<V>),
    ) -> Accounts {
        let shown = Shown { of, then };
        let mut accounts = Accounts::default();
        accounts.faces.portraits = Some(cx.new(Portraits::new));
        let mut read_with = READ_WITH.into_iter();
        accounts.faces.undeclared = read_with.find(|needed| !V::CAPABILITIES.contains(needed));
        accounts.meet(last_shown(cx));
        let wanted = accounts.names().wanted();
        accounts.keeps = V::CAPABILITIES.contains(&Capability::Store);
        accounts.meeting = accounts.keeps.then(|| {
            let kept = crate::store::get::<Vec<Open<Known>>>(&cx.host(), KEPT);
            cx.spawn(async move |this, cx| {
                let kept = kept.await.ok().flatten().unwrap_or_default();
                let _ = this.update(cx, |view, cx| {
                    let kept = kept.iter().filter_map(Open::read);
                    of(view).faces.names.keep(kept);
                    shown.moved(view, cx);
                });
            })
        });
        accounts.asking = Some(cx.spawn(async move |this, cx| {
            let begun = this.update(cx, |view, cx| shown.moved(view, cx));
            if begun.is_err() {
                return;
            }
            loop {
                let wants = wanted.next().await;
                let asked = this.update(cx, |view, cx| {
                    ask(view, wants.accounts.into_iter().collect(), cx, shown);
                    ask_keys(view, wants.keys.into_iter().collect(), cx, shown);
                    for afar in wants.afar {
                        ask_afar(view, afar, cx, shown);
                    }
                    for link in wants.logos {
                        ask_logo(view, link, cx, shown);
                    }
                    for group in wants.groups {
                        ask_group(view, group, cx, shown);
                    }
                    for program in wants.programs {
                        ask_program(view, program, cx, shown);
                    }
                });
                if asked.is_err() {
                    return;
                }
            }
        }));
        accounts
    }

    pub fn names(&self) -> &Names {
        &self.faces.names
    }

    pub fn faces(&self) -> &Faces {
        &self.faces
    }

    pub fn refused(&self) -> Option<&Error> {
        let names = self.names();
        let mut accounts = self.questions.iter();
        let mut keys = self.keys.iter();
        accounts
            .find_map(|asked| asked.unanswered(|account| names.holds(*account)))
            .or_else(|| keys.find_map(|asked| asked.unanswered(|key| names.holds_holder(key))))
    }

    /// A line that says who, unseen until every one of the `names` it says is read, or a read of
    /// names is refused: a name that came last would push aside what stood after it.
    pub fn once_named<'a, E: Styled>(
        &self,
        line: E,
        names: impl IntoIterator<Item = &'a str>,
    ) -> E {
        let is_coming = names.into_iter().any(str::is_empty) && self.refused().is_none();
        match is_coming {
            true => line.opacity(0.),
            false => line,
        }
    }

    pub fn meet(&mut self, faces: impl IntoIterator<Item = Known>) {
        self.faces.names.keep(faces.into_iter().map(as_drawn));
    }

    pub fn ask_again(&mut self) {
        let refused = self
            .questions
            .extract_if(.., |asked| asked.refused.is_some());
        let refused: Vec<_> = refused.flat_map(|asked| asked.of).collect();
        self.names().want(refused);
        let refused = self.keys.extract_if(.., |asked| asked.refused.is_some());
        let refused: Vec<_> = refused.flat_map(|asked| asked.of).collect();
        self.names().want_holders(refused);
    }

    fn learned(&mut self, asked: &[AccountNumber], answer: Answered) -> bool {
        let faces = answer.into_iter().flatten();
        let faces = faces.map(|face| face?.read().map(as_drawn));
        self.faces.names.learn(asked.iter().copied().zip(faces))
    }

    fn keep<V: View>(&mut self, cx: &mut Context<V>) {
        if !self.keeps {
            return;
        }
        let read = self.names().faces().cloned().collect();
        let added = add_to_kept(cx.host(), read);
        self.keeping = Some(cx.spawn(async move |this, cx| {
            if let Err(refusal) = added.await {
                let _ = this.update(cx, |_, cx| {
                    cx.log_refused("the faces kept on this device", &refusal);
                });
            }
        }));
    }

    fn held(&mut self, asked: &[Vec<u8>], answer: Held) -> bool {
        let refused = answer.as_ref().err().cloned();
        let told = Question::answered(&mut self.keys, asked, refused);
        let holders = answer.into_iter().flatten();
        let held = asked.iter().cloned().zip(holders);
        self.faces.names.learn_held(held) || told
    }
}

impl Accounts {
    pub fn holding(faces: impl IntoIterator<Item = Known>) -> Accounts {
        let mut accounts = Accounts::default();
        accounts.faces.names = Names::of(faces);
        accounts
    }
}

/// Adds `read` to the faces this device keeps, which every view of the program adds to: from what
/// stands there once it is this view's turn. A turn or a read that is refused leaves them as they are.
async fn add_to_kept(host: Host, read: Vec<Known>) -> Result<(), Error> {
    let mut turn = host.subscribe::<StoreTurn>(KEPT.to_owned());
    let Some(turn_came) = turn.next().await else {
        return Ok(());
    };
    turn_came?;
    let kept = host.ask::<StoreGet>(KEPT.to_owned()).await?;
    let kept = kept.and_then(|kept| methods::decode::<Vec<Open<Known>>>(&kept).ok());
    let kept = kept.unwrap_or_default();
    let known = kept.iter().filter_map(Open::read).chain(read);
    let known: BTreeMap<AccountNumber, Known> = known.map(|face| (face.number, face)).collect();
    let known: Vec<Open<Known>> = known.values().map(Open::of).collect();
    host.ask::<StoreSet>((KEPT.to_owned(), Some(methods::encode(&known))))
        .await
}

fn last_shown<V>(cx: &Context<V>) -> Vec<Known> {
    let said = cx.inner.memory.said_of::<ask::Who>();
    let faces = said.into_iter().flatten().flatten();
    faces.filter_map(|face| face.read()).collect()
}

fn numbers(holders: Vec<Option<Open<Known>>>) -> Vec<Option<AccountNumber>> {
    let numbers = holders
        .into_iter()
        .map(|holder| Some(holder?.read()?.number));
    numbers.collect()
}

/// `known` without what moves while the account goes on being drawn as it is, so that no view is drawn
/// again for that.
fn as_drawn(known: Known) -> Known {
    Known {
        bio: None,
        status: None,
        keys: 0,
        departures: 0,
        ..known
    }
}

fn ask<V: View>(view: &mut V, fresh: Vec<AccountNumber>, cx: &mut Context<V>, shown: Shown<V>) {
    for asked in to_ask(&mut (shown.of)(view).questions, fresh) {
        let answered = asked.clone();
        let question = ask::Who {
            are: asked.iter().copied().map(Reference::Account).collect(),
        };
        let standing = cx.watch(question, move |view, answer, cx| {
            let refused = answer.as_ref().err().cloned();
            if let Some(refusal) = &refused {
                cx.log_refused("the accounts shown", refusal);
            }
            let accounts = (shown.of)(view);
            let told = Question::answered(&mut accounts.questions, &answered, refused);
            let learned = accounts.learned(&answered, answer);
            if learned {
                accounts.keep(cx);
            }
            if learned || told {
                shown.moved(view, cx);
            }
        });
        (shown.of)(view).questions.push(Question {
            of: asked,
            refused: None,
            _standing: standing,
        });
    }
}

fn ask_keys<V: View>(view: &mut V, fresh: Vec<Vec<u8>>, cx: &mut Context<V>, shown: Shown<V>) {
    for asked in to_ask(&mut (shown.of)(view).keys, fresh) {
        let answered = asked.clone();
        let question = ask::Who {
            are: asked.iter().cloned().map(Reference::Key).collect(),
        };
        let standing = cx.watch(question, move |view, answer, cx| {
            if let Err(refusal) = &answer {
                cx.log_refused("whose the keys shown are", refusal);
            }
            if (shown.of)(view).held(&answered, answer.map(numbers)) {
                shown.moved(view, cx);
            }
        });
        (shown.of)(view).keys.push(Question {
            of: asked,
            refused: None,
            _standing: standing,
        });
    }
}

fn ask_program<V: View>(view: &mut V, id: String, cx: &mut Context<V>, shown: Shown<V>) {
    if (shown.of)(view).programs.contains_key(&id) {
        return;
    }
    let program = id.clone();
    let named = id.clone();
    let task = cx.keep(
        move |_, reading| {
            let host = reading.host();
            let program = program.clone();
            async move { Ok(crate::schema::program_title(&host, &program).await) }
        },
        move |view, answer, cx| {
            let names = &mut (shown.of)(view).faces.names;
            if names.learn_program(&named, answer.ok().flatten()) {
                shown.moved(view, cx);
            }
        },
    );
    (shown.of)(view).programs.insert(id, task);
}

fn ask_group<V: View>(view: &mut V, group: u64, cx: &mut Context<V>, shown: Shown<V>) {
    if (shown.of)(view).groups.contains_key(&group) {
        return;
    }
    let question = ownership_role::ask::GroupWith {
        of: WhichGroup::Number(group),
        members: WhichMembers::These(Vec::new()),
    };
    let standing = cx.watch(question, move |view, answer, cx| {
        let name = match answer {
            Ok(found) => found.and_then(|found| found.read()).map(|found| found.name),
            Err(refusal) => {
                cx.log_refused("a group's name", &refusal);
                None
            }
        };
        if (shown.of)(view).faces.names.learn_group(group, name) {
            shown.moved(view, cx);
        }
    });
    (shown.of)(view).groups.insert(group, standing);
}

fn ask_logo<V: View>(view: &mut V, link: LinkId, cx: &mut Context<V>, shown: Shown<V>) {
    if (shown.of)(view).logos.contains_key(&link) {
        return;
    }
    let question = profile_trait::ask::LinkedLogos { links: vec![link] };
    let standing = cx.watch(question, move |view, answer, cx| {
        let logo = answer.into_iter().flatten().next().flatten();
        let logo = logo.and_then(|logo| drawn_from(logo.blob));
        if (shown.of)(view).faces.names.learn_logo(link, logo) {
            shown.moved(view, cx);
        }
    });
    (shown.of)(view).logos.insert(link, standing);
}

fn drawn_from(blob: BlobId) -> Option<String> {
    match blob {
        BlobId::Sha256(id) => Some(format!("sha256:{}", abi::hex(&id))),
        BlobId::Sha1(_) => None,
    }
}

fn ask_afar<V: View>(
    view: &mut V,
    afar: (LinkId, AccountNumber),
    cx: &mut Context<V>,
    shown: Shown<V>,
) {
    if (shown.of)(view).afar.contains_key(&afar) {
        return;
    }
    let (link, account) = afar;
    let question = ask::OfForeign { link, account };
    let standing = cx.watch(question, move |view, answer, cx| match answer {
        Ok(here) => {
            if (shown.of)(view).faces.names.learn_issued(afar, here) {
                shown.moved(view, cx);
            }
        }
        Err(refusal) => cx.log_refused("a linked network's account", &refusal),
    });
    (shown.of)(view).afar.insert(afar, standing);
}

/// Who `accounts` are, as identity answers now. Only of these is it known that identity has no such
/// account: any other is still coming.
pub async fn named(
    host: &Host,
    accounts: impl IntoIterator<Item = AccountNumber>,
) -> Result<Names, Error> {
    let accounts: std::collections::BTreeSet<_> = accounts.into_iter().collect();
    let mut names = Names::empty();
    if accounts.is_empty() {
        return Ok(names);
    }
    names.learn(accounts.iter().map(|account| (*account, None)));
    let are = accounts.into_iter().map(Reference::Account).collect();
    let faces = host.query(ask::Who { are }).await?;
    let faces = faces.into_iter().flatten().filter_map(|face| face.read());
    names.learn(faces.map(|face| (face.number, Some(as_drawn(face)))));
    Ok(names)
}

/// Where a view keeps how many accounts there are.
pub type CountsOf<V> = fn(&mut V) -> &mut Counts;

/// How many accounts of each sort this network holds.
#[derive(Default)]
pub struct Counts {
    held: [Option<u64>; Sort::ALL.len()],
    refused: [Option<Error>; Sort::ALL.len()],
    _standing: Vec<Standing>,
}

impl Counts {
    pub fn follow<V: View>(cx: &mut Context<V>, of: CountsOf<V>) -> Counts {
        let standing = Sort::ALL.map(|sort| {
            let question = ask::Find {
                which: Which::Of(sort),
                page: ::store::PageRequest::first(1),
            };
            cx.watch(question, move |view, answer, cx| {
                let counts = of(view);
                let refused = &mut counts.refused[sort as usize];
                match answer {
                    Ok(listed) => {
                        counts.held[sort as usize] = listed.all;
                        *refused = None;
                    }
                    Err(refusal) => {
                        cx.log_refused("how many accounts there are", &refusal);
                        *refused = Some(refusal);
                    }
                }
                cx.notify();
            })
        });
        Counts {
            _standing: standing.into(),
            ..Counts::default()
        }
    }

    pub fn of(&self, sort: Sort) -> Option<u64> {
        self.held[sort as usize]
    }

    pub fn all(&self) -> Option<u64> {
        self.held.iter().copied().sum()
    }

    pub fn refused(&self) -> Option<&Error> {
        self.refused.iter().flatten().next()
    }
}

/// The accounts a reader's text finds by name, read as the text changes: until the next answer, those
/// of the last one that the text typed finds too stay.
#[derive(Default)]
pub struct Found {
    spoken_to: bool,
    starts: Option<String>,
    pages: u64,
    faces: Vec<Known>,
    last: Option<Vec<Known>>,
    /// The faces held are everyone the text typed finds, as they are once a shorter text found no
    /// more than it listed.
    whole: bool,
    held: u64,
    more: bool,
    asking: bool,
    landed: bool,
    refused: Option<Error>,
    standing: Option<Standing>,
}

impl Found {
    pub const PER_PAGE: u64 = ::store::LISTED;

    pub fn who_answer() -> Found {
        Found {
            spoken_to: true,
            ..Found::default()
        }
    }

    pub fn only_who_answer(&mut self, spoken_to: bool) {
        if self.spoken_to != spoken_to {
            self.spoken_to = spoken_to;
            self.close();
        }
    }

    pub fn look<V: View>(
        view: &mut V,
        starts: &str,
        cx: &mut Context<V>,
        found: fn(&mut V) -> &mut Found,
        of: Of<V>,
    ) {
        if found(view).starts.as_deref() == Some(starts) {
            return;
        }
        let held = found(view);
        held.narrow(starts);
        held.starts = Some(starts.to_owned());
        held.pages = 1;
        ask_found(view, cx, found, of);
    }

    pub fn show_more<V: View>(
        view: &mut V,
        cx: &mut Context<V>,
        found: fn(&mut V) -> &mut Found,
        of: Of<V>,
    ) {
        let held = found(view);
        if held.refused.is_none() {
            held.pages += 1;
        }
        ask_found(view, cx, found, of);
        cx.notify();
    }

    pub fn close(&mut self) {
        *self = Found {
            spoken_to: self.spoken_to,
            ..Found::default()
        };
    }

    fn narrow(&mut self, starts: &str) {
        let before = self.starts.as_deref().map(name::key);
        self.whole &= before.is_some_and(|before| name::key(starts).starts_with(&before));
        self.faces = name::found(std::mem::take(&mut self.faces), starts);
    }

    pub fn faces(&self) -> &[Known] {
        &self.faces
    }

    /// Whom the last answer listed, be it nobody, while the text typed finds none of them and is yet
    /// to be answered: a list goes on showing them, so a letter typed does not empty it.
    pub fn before(&self) -> Option<&[Known]> {
        let last = self.last.as_deref();
        last.filter(|_| self.is_loading())
    }

    pub fn finds<'a>(&'a self, text: &str, names: &'a Names) -> Vec<&'a Known> {
        let numbered = text.trim().parse().ok().map(Principal::Account);
        let numbered = numbered.and_then(|number| names.face(&number));
        let numbered = numbered.filter(|face| !face.revoked());
        let named = self.faces.iter();
        let named = named.filter(|face| numbered.is_none_or(|one| one.number != face.number));
        numbered.into_iter().chain(named).collect()
    }

    /// Nobody is held, and whether the text typed finds anyone is not known yet.
    pub fn is_loading(&self) -> bool {
        let is_known = self.whole | (self.landed & !self.asking);
        self.faces.is_empty() && !is_known && self.refused().is_none()
    }

    /// The faces held are what `starts` finds: only then is the first of them the one an Enter means.
    pub fn is_of(&self, starts: &str) -> bool {
        !self.is_out(starts) && self.refused.is_none()
    }

    /// What `starts` finds is yet to be said, or that it was refused.
    pub fn is_out(&self, starts: &str) -> bool {
        self.starts.as_deref() != Some(starts) || (self.asking && !self.whole)
    }

    pub fn goes_on(&self) -> bool {
        self.more
    }

    pub fn reads_further(&self) -> bool {
        !self.asking && self.more && self.held >= Self::PER_PAGE * self.pages
    }

    pub fn further(&self) -> crate::design::Further<'_> {
        let refused = self.refused.as_ref();
        crate::design::Further::of(self.more | refused.is_some(), self.asking, refused)
    }

    pub fn refused(&self) -> Option<&Error> {
        self.refused.as_ref().filter(|_| !self.asking)
    }
}

fn ask_found<V: View>(
    view: &mut V,
    cx: &mut Context<V>,
    found: fn(&mut V) -> &mut Found,
    of: Of<V>,
) {
    let held = found(view);
    let question = ask::Find {
        which: Which::Named {
            starts: held.starts.clone().unwrap_or_default(),
            programs: !held.spoken_to,
        },
        page: ::store::PageRequest::first(Found::PER_PAGE * held.pages),
    };
    let standing = cx.watch(question, move |view, answer, cx| {
        found(view).asking = false;
        match answer {
            Ok(listed) => {
                let page = listed.accounts;
                let faces = page.items.iter().filter_map(|face| face.read());
                let faces: Vec<Known> = faces.map(as_drawn).collect();
                of(view).meet(faces.iter().cloned());
                let found = found(view);
                found.last = Some(faces.clone());
                (found.faces, found.more) = (faces, page.next.is_some());
                (found.held, found.whole) = (page.items.len() as u64, page.next.is_none());
                (found.landed, found.refused) = (true, None);
            }
            Err(refusal) => {
                cx.log_refused("the accounts found by name", &refusal);
                let found = found(view);
                (found.faces, found.held, found.more) = (Vec::new(), 0, false);
                (found.landed, found.whole, found.last) = (false, false, None);
                found.refused = Some(refusal);
            }
        }
        cx.notify();
    });
    let held = found(view);
    (held.standing, held.asking) = (Some(standing), true);
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use identity_role::{Contract, FOREIGN, Kind, Known, Profile, Query, Reference, Reply, mock};
    use profile_trait::Picture;
    use program::abi::BlobId;
    use serde::{Deserialize, Serialize};

    use super::{Accounts, Found, KEPT, Open, Principal};
    use crate::design::Further;
    use crate::host::Error;
    use crate::methods::{self, Capability, StoreGet, StoreSet};
    use crate::testing::TestAppContext;
    use crate::{Context, Entity, IntoElement, ParentElement, Render, View, Window};

    type Identity = methods::Query<Contract>;
    type Logos = methods::Query<profile_trait::Asked>;
    type People = Rc<RefCell<Vec<Known>>>;

    const AFAR: u64 = FOREIGN | 1;

    #[derive(Default, Serialize, Deserialize)]
    struct Door {
        #[serde(skip)]
        accounts: Accounts,
        #[serde(skip)]
        found: Found,
        #[serde(skip)]
        shown: Vec<u64>,
    }

    impl View for Door {
        const NAME: &'static str = "Door";
        const CAPABILITIES: &'static [Capability] = &[Capability::Program, Capability::Host];
        fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
            self.accounts = Accounts::follow(cx, |door| &mut door.accounts);
        }
    }

    impl Render for Door {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let names = self.accounts.names();
            let called = self.shown.iter();
            let called = called.map(|number| names.member(&Principal::Account(*number)));
            crate::div().children(called.collect::<Vec<_>>())
        }
    }

    #[derive(Default, Serialize, Deserialize)]
    struct Keeper {
        #[serde(skip)]
        accounts: Accounts,
    }

    impl View for Keeper {
        const NAME: &'static str = "Keeper";
        const CAPABILITIES: &'static [Capability] =
            &[Capability::Program, Capability::Host, Capability::Store];
        fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
            self.accounts = Accounts::follow(cx, |keeper| &mut keeper.accounts);
        }
    }

    impl Render for Keeper {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let names = self.accounts.names();
            let called = [1, 2, 3, AFAR].map(|number| names.member(&Principal::Account(number)));
            crate::div().children(called)
        }
    }

    fn chief_afar() -> Known {
        let chief = Known::from(Profile {
            number: AFAR,
            name: "chief".into(),
            kind: Kind::Foreign {
                link: 1,
                account: 18,
            },
        });
        Known {
            home: Some("there".into()),
            ..chief
        }
    }

    fn people() -> People {
        people_named(&[(1, "ada"), (2, "grace"), (3, "alan")])
    }

    fn people_named(people: &[(u64, &str)]) -> People {
        let person = |(number, name): &(u64, &str)| {
            Known::from(Profile {
                number: *number,
                name: (*name).into(),
                kind: Kind::User,
            })
        };
        Rc::new(RefCell::new(people.iter().map(person).collect()))
    }

    fn serve(cx: &TestAppContext, people: &People) {
        let people = people.clone();
        cx.host().handle::<Identity>(move |asked| {
            let answer = mock::found(&people.borrow(), &asked);
            answer.ok_or_else(|| Error::new("unasked", "the view asks nothing else"))
        });
    }

    fn show(cx: &mut TestAppContext, door: &Entity<Door>, account: u64) {
        cx.update(door, move |door, _, cx| {
            door.shown.push(account);
            cx.notify();
        });
        cx.run_until_parked();
    }

    fn look(cx: &mut TestAppContext, door: &Entity<Door>, text: &'static str) {
        cx.update(door, move |door, _, cx| {
            Found::look(
                door,
                text,
                cx,
                |door| &mut door.found,
                |door| &mut door.accounts,
            );
        });
        cx.run_until_parked();
    }

    fn found(door: &Entity<Door>) -> Vec<u64> {
        let numbers = |door: &Door| door.found.faces().iter().map(|face| face.number).collect();
        door.read(numbers)
    }

    fn asked(cx: &TestAppContext) -> Vec<Vec<u64>> {
        let every = cx.host().requests::<Identity>().into_iter();
        let number = |named: &Reference| match named {
            Reference::Account(number) => *number,
            other => panic!("an account by its number: {other:?}"),
        };
        let faces = every.filter_map(|asked| match asked {
            Query::Who { are } => Some(are.iter().map(number).collect()),
            _ => None,
        });
        faces.collect()
    }

    #[test]
    fn a_view_asks_for_the_accounts_it_draws_alone_and_draws_again_as_one_moves() {
        let (mut cx, people) = (TestAppContext::new(), people());
        serve(&cx, &people);
        let door = cx.open::<Door>();
        show(&mut cx, &door, 1);
        assert!(cx.has_text("ada"), "{:?}", cx.texts());
        show(&mut cx, &door, 1);
        assert_eq!(asked(&cx), [[1]], "one it holds is not asked again");
        show(&mut cx, &door, 2);
        assert!(cx.has_text("grace"), "{:?}", cx.texts());
        assert_eq!(asked(&cx), [vec![1], vec![1, 2]], "in the one question");
        people.borrow_mut()[0].name = "countess".into();
        cx.host().landed();
        cx.run_until_parked();
        assert!(cx.has_text("countess"), "{:?}", cx.texts());
    }

    #[test]
    fn a_view_opened_again_draws_the_faces_it_left_in_its_first_picture() {
        let mut left = TestAppContext::new();
        let people = people();
        people.borrow_mut().push(chief_afar());
        serve(&left, &people);
        left.host().handle::<StoreGet>(|_| Ok(None));
        left.open::<Keeper>();
        left.run_until_parked();
        let state = left.snapshot().unwrap();
        let mut cx = TestAppContext::new();
        cx.host().never::<Identity>();
        cx.host().never::<StoreGet>();
        cx.restore::<Keeper>(&state).unwrap();
        assert_eq!(cx.texts(), ["ada", "grace", "alan", "there/chief"]);
        let moved_since: usize = cx.reports().iter().map(|tick| tick.patches).sum();
        assert_eq!(moved_since, 0, "it was the first picture");
    }

    #[test]
    fn a_person_afar_stays_found_as_their_name_after_their_networks_is_typed() {
        let mut cx = TestAppContext::new();
        serve(&cx, &Rc::new(RefCell::new(vec![chief_afar()])));
        let door = cx.open::<Door>();
        look(&mut cx, &door, "the");
        assert_eq!(found(&door), [AFAR]);
        cx.host().never::<Identity>();
        for typed in ["there/ch", "there/chief"] {
            look(&mut cx, &door, typed);
            assert_eq!(found(&door), [AFAR], "{typed}");
        }
        look(&mut cx, &door, "there/chiefs");
        assert_eq!(found(&door), Vec::<u64>::new());
        assert!(!door.read(|door| door.found.is_loading()));
    }

    fn opens(device: &TestAppContext, answers: impl Fn(&TestAppContext)) -> TestAppContext {
        let mut cx = TestAppContext::new();
        cx.host().share_store(&device.host());
        answers(&cx);
        cx.open::<Keeper>();
        cx.run_until_parked();
        cx
    }

    fn kept_on(device: &TestAppContext) -> Vec<u64> {
        let kept = device.host().kept::<Vec<Open<Known>>>(KEPT);
        let kept = kept.unwrap_or_default();
        let kept = kept.iter().filter_map(Open::read);
        kept.map(|face| face.number).collect()
    }

    #[test]
    fn what_a_device_keeps_of_who_is_who_only_grows_while_its_network_comes_and_goes() {
        let device = TestAppContext::new();
        let read_by_another_view = Known::from(Profile {
            number: 9,
            name: "mina".into(),
            kind: Kind::User,
        });
        let kept = vec![Open::of(&read_by_another_view)];
        device.host().keep(KEPT, &kept);
        let everyone = people();
        everyone.borrow_mut().push(chief_afar());
        opens(&device, |cx| {
            serve(cx, &everyone);
            let code = methods::refusal::HOST_FAULT;
            cx.host().refuse::<StoreGet>(code, "The disk failed.");
        });
        assert_eq!(
            kept_on(&device),
            [9],
            "what was not read is not written over"
        );
        let drawn = ["ada", "grace", "alan", "there/chief"];
        let is_back = opens(&device, |cx| serve(cx, &everyone));
        assert_eq!(is_back.texts(), drawn);
        assert_eq!(kept_on(&device), [1, 2, 3, 9, AFAR]);
        for _ in 0..2 {
            let is_away = opens(&device, |cx| {
                let code = methods::refusal::NOT_CONNECTED;
                cx.host().refuse::<Identity>(code, "No node answers.");
            });
            assert_eq!(is_away.texts(), drawn);
            assert_eq!(kept_on(&device), [1, 2, 3, 9, AFAR]);
        }
    }

    #[test]
    fn views_that_learn_together_add_to_what_is_kept_one_after_another() {
        let device = TestAppContext::new();
        let mut first = opens(&device, |cx| {
            serve(cx, &people());
            cx.host().never::<StoreSet>();
        });
        let mut second = opens(&device, |cx| serve(cx, &people()));
        let reads = |cx: &TestAppContext| {
            let read = cx.host().requests::<StoreGet>();
            read.iter().filter(|key| *key == KEPT).count()
        };
        assert_eq!(
            (reads(&first), reads(&second)),
            (2, 1),
            "it is not its turn"
        );
        first.close();
        second.run_until_parked();
        assert_eq!(reads(&second), 2);
        assert_eq!(kept_on(&device), [1, 2, 3]);
    }

    #[test]
    fn a_person_afar_wears_the_logo_their_network_shows_and_keeps_their_name_without_one() {
        let picture = Picture {
            blob: BlobId::Sha256([7; 32]),
            len: 1,
            media: "image/png".into(),
        };
        let blob = format!("sha256:{}", "07".repeat(32));
        for (answer, worn) in [
            (Some(Some(picture)), Some(blob)),
            (Some(None), None),
            (None, None),
        ] {
            let mut cx = TestAppContext::new();
            serve(&cx, &Rc::new(RefCell::new(vec![chief_afar()])));
            cx.host().handle::<Logos>(move |asked| {
                let profile_trait::Query::LinkedLogos { links } = asked else {
                    panic!("a linked network's logo alone: {asked:?}");
                };
                assert_eq!(links, [1]);
                let answer = answer.clone();
                let logos = answer.map(|logo| profile_trait::Reply::LinkedLogos(vec![logo]));
                logos.ok_or_else(|| Error::new("not_found", "no such query"))
            });
            let door = cx.open::<Door>();
            show(&mut cx, &door, AFAR);
            assert!(cx.has_text("there/chief"), "{:?}", cx.texts());
            assert!(cx.host().requests::<Logos>().is_empty(), "no mark is drawn");
            let wears = |door: &Door| {
                let names = door.accounts.names();
                let home = names.network(&Principal::Account(AFAR));
                let home = home.expect("the chief is of another network");
                assert_eq!(home.name, "there");
                home.logo.map(str::to_owned)
            };
            assert_eq!(door.read(wears), None, "not read yet");
            cx.run_until_parked();
            assert_eq!(door.read(wears), worn);
        }
    }

    #[test]
    fn a_refused_question_is_said_until_it_is_asked_again() {
        let mut cx = TestAppContext::new();
        cx.host().refuse::<Identity>("refused", "No node answers.");
        let door = cx.open::<Door>();
        show(&mut cx, &door, 1);
        let said = |door: &Entity<Door>| door.read(|door| door.accounts.refused().is_some());
        assert!(said(&door));
        serve(&cx, &people());
        cx.update(&door, |door, _, _| door.accounts.ask_again());
        cx.run_until_parked();
        assert!(cx.has_text("ada"), "{:?}", cx.texts());
        assert!(!said(&door));
    }

    #[test]
    fn a_refused_search_keeps_none_of_what_the_text_before_it_found() {
        let mut cx = TestAppContext::new();
        serve(&cx, &people());
        let door = cx.open::<Door>();
        look(&mut cx, &door, "gra");
        assert_eq!(found(&door), [2]);
        cx.host().refuse::<Identity>("refused", "No node answers.");
        look(&mut cx, &door, "ada");
        assert_eq!(found(&door), Vec::<u64>::new());
        let refused = Error::new("refused", "No node answers.");
        door.read(|door| {
            assert!(!door.found.is_loading() && !door.found.is_out("ada"));
            assert!(
                !door.found.is_of("ada"),
                "it says nothing of whom that finds"
            );
            assert_eq!(door.found.further(), Further::Refused(&refused));
        });
        serve(&cx, &people());
        cx.update(&door, |door, _, cx| {
            Found::show_more(door, cx, |door| &mut door.found, |door| &mut door.accounts);
        });
        cx.run_until_parked();
        assert_eq!(
            found(&door),
            [1],
            "the search refused is what is asked again"
        );
        door.read(|door| assert_eq!(door.found.further(), Further::Ended));
    }

    #[test]
    fn a_letter_more_lists_first_whom_its_answer_lists_first() {
        let mut cx = TestAppContext::new();
        let people = people_named(&[(1, "Ada King"), (2, "Kim Lee")]);
        serve(&cx, &people);
        let door = cx.open::<Door>();
        look(&mut cx, &door, "");
        assert_eq!(found(&door), [1, 2]);
        cx.host().never::<Identity>();
        look(&mut cx, &door, "k");
        assert!(door.read(|door| door.found.is_of("k")));
        assert_eq!(found(&door), [2, 1]);
        serve(&cx, &people);
        cx.host().answer_held::<Identity>();
        cx.run_until_parked();
        assert_eq!(found(&door), [2, 1]);
    }

    #[test]
    fn a_letter_more_keeps_those_it_finds_too_and_waits_only_where_more_may_be_found() {
        for is_cut in [false, true] {
            let mut cx = TestAppContext::new();
            let people = people();
            cx.host().handle::<Identity>(move |asked| {
                let mut answer = mock::found(&people.borrow(), &asked);
                if let Some(Reply::Listed(listed)) = &mut answer {
                    listed.accounts.next = is_cut.then(|| vec![1]);
                }
                answer.ok_or_else(|| Error::new("unasked", "the view asks nothing else"))
            });
            let door = cx.open::<Door>();
            let is_of = |text: &str| door.read(|door| door.found.is_of(text));
            let is_loading = || door.read(|door| door.found.is_loading());
            let before = || {
                door.read(|door| {
                    let last = door.found.before()?.iter();
                    Some(last.map(|face| face.number).collect::<Vec<_>>())
                })
            };
            look(&mut cx, &door, "a");
            assert_eq!(found(&door), [1, 3]);
            assert!(is_of("a"));
            assert_eq!(before(), None, "answered");
            cx.host().never::<Identity>();
            look(&mut cx, &door, "al");
            assert_eq!(found(&door), [3], "cut: {is_cut}");
            assert_eq!(is_of("al"), !is_cut);
            look(&mut cx, &door, "alz");
            assert_eq!(found(&door), Vec::<u64>::new());
            assert_eq!((is_of("alz"), is_loading()), (!is_cut, is_cut));
            look(&mut cx, &door, "g");
            assert!(!is_of("g") && is_loading(), "another word finds others");
            assert_eq!(before(), Some(vec![1, 3]), "whom the last answer listed");
        }
    }
}
