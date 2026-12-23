//! Whose face stands on the screen and what it is drawn from (`design::face`): one account's as
//! far as it is known, and those of the accounts a view has read.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;

use identity_contract::{Account, AccountNumber, Being};
use program::Principal;
use program::abi::BlobId;

use crate::feed::{Feed, Told};
use crate::host::unanswered;
use crate::methods::{BlobGet, ChainHeads};
use crate::pictures::blob_get_id;
use crate::{AppContext, Context, Entity, Image, Reread, SharedString, Task};

/// An account's picture, as far as it is known.
#[derive(Clone, Debug)]
pub enum Picture {
    /// None is set, or what is set could not be read or drawn.
    Unset,
    /// Whether there is one is not read yet, or its bytes are on their way.
    Coming,
    Drawn(Arc<Image>),
}

impl Picture {
    pub fn drawn(self) -> Option<Arc<Image>> {
        match self {
            Self::Drawn(picture) => Some(picture),
            Self::Unset | Self::Coming => None,
        }
    }
}

impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Unset, Self::Unset) | (Self::Coming, Self::Coming) => true,
            (Self::Drawn(one), Self::Drawn(other)) => Arc::ptr_eq(one, other),
            _ => false,
        }
    }
}

/// What an account is, as far as identity says it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Known {
    /// Not read yet.
    Coming,
    /// Identity was asked and cannot say: no card its linked network sent says it, or it does not know
    /// what the account's category is for.
    Unsaid,
    Is(Being),
}

/// The one a face belongs to. A kept row whose deps hold it draws again when any of it moves.
#[derive(Clone, Debug, PartialEq)]
pub struct Wearer {
    pub being: Known,
    /// The name the account goes by, with nothing a view writes beside it, so one account's
    /// pattern is the same in every view.
    pub name: SharedString,
    pub picture: Picture,
}

impl Wearer {
    pub fn new(being: Being, name: impl Into<SharedString>, picture: Picture) -> Self {
        Self {
            being: Known::Is(being),
            name: name.into(),
            picture,
        }
    }

    /// The one `account` belongs to.
    pub fn of(
        account: &Account,
        portraits: Option<&Entity<Portraits>>,
        cx: &mut impl AppContext,
    ) -> Self {
        Card::of(account).worn(portraits, cx)
    }

    /// No one known: an account not read yet, or a key none holds.
    pub fn unknown() -> Self {
        Self {
            being: Known::Coming,
            name: SharedString::default(),
            picture: Picture::Coming,
        }
    }

    /// A program named by its id, which no account is read for.
    pub fn program(id: impl Into<SharedString>) -> Self {
        Self::new(Being::Program, id, Picture::Unset)
    }

    /// The chain itself, which acts through no account.
    pub fn chain() -> Self {
        Self::program("system")
    }
}

/// What identity's row of an account says of its face.
#[derive(Clone, Debug)]
pub struct Card {
    pub number: AccountNumber,
    /// None where its row does not say it: a linked network's account, which that network's own card
    /// says, or a program account of a category this view does not know.
    pub being: Option<Being>,
    pub name: SharedString,
    pub avatar: Option<BlobId>,
}

impl Card {
    pub fn of(account: &Account) -> Self {
        Self {
            number: account.number,
            being: account.being(),
            name: account.card.name.clone().into(),
            avatar: account.card.avatar,
        }
    }

    /// The one who wears it: `portraits` reads what the row does not hold.
    pub fn worn(&self, portraits: Option<&Entity<Portraits>>, cx: &mut impl AppContext) -> Wearer {
        let Some(portraits) = portraits else {
            return Wearer {
                being: self.being.map_or(Known::Coming, Known::Is),
                name: self.name.clone(),
                picture: Picture::Coming,
            };
        };
        portraits.update(cx, |portraits, cx| portraits.of(self, cx))
    }

    fn shows(&self, account: &Account) -> bool {
        self.being == account.being()
            && *self.name == *account.card.name
            && self.avatar == account.card.avatar
    }
}

/// An entity (`cx.new(|_| Portraits::default())`): what a face takes that its account's row does
/// not hold, its picture's bytes and what a linked network's account is. A view asks it for each
/// face it draws, the first ask reads, and the view redraws when an answer lands.
#[derive(Default)]
pub struct Portraits {
    held: BTreeMap<BlobId, Option<Arc<Image>>>,
    reading: BTreeMap<BlobId, Task<()>>,
    /// Those no node answered for, each asked again at a later block: `heads` stands for that long.
    unanswered: BTreeSet<BlobId>,
    heads: Option<Task<()>>,
    linked: BTreeMap<AccountNumber, Reread<Option<Being>>>,
    accounts: BTreeMap<AccountNumber, Reread<Option<Account>>>,
}

impl Portraits {
    fn of(&mut self, card: &Card, cx: &mut Context<Self>) -> Wearer {
        let being = match card.being {
            Some(being) => Known::Is(being),
            None => self.linked(card.number, cx),
        };
        Wearer {
            being,
            name: card.name.clone(),
            picture: self.picture(card.avatar.as_ref(), cx),
        }
    }

    pub fn worn_by(&mut self, number: AccountNumber, cx: &mut Context<Self>) -> Wearer {
        cx.stand(
            self,
            move |portraits| portraits.accounts.entry(number).or_default(),
            identity_contract::ask::Get { number },
            |account| account,
            |_, _| {},
        );
        let read = (self.accounts.get(&number)).and_then(|read| read.ready());
        let card = read.and_then(|account| account.as_ref().map(Card::of));
        card.map_or_else(Wearer::unknown, |card| self.of(&card, cx))
    }

    /// What a linked network's account is, as that network's last card says it.
    fn linked(&mut self, number: AccountNumber, cx: &mut Context<Self>) -> Known {
        cx.stand(
            self,
            move |portraits| portraits.linked.entry(number).or_default(),
            identity_contract::ask::Being { number },
            |being| being,
            |_, _| {},
        );
        let Some(asked) = self.linked.get(&number) else {
            return Known::Coming;
        };
        match asked.ready() {
            Some(Some(being)) => Known::Is(*being),
            Some(None) => Known::Unsaid,
            None if asked.failed().is_some() => Known::Unsaid,
            None => Known::Coming,
        }
    }

    fn picture(&mut self, avatar: Option<&BlobId>, cx: &mut Context<Self>) -> Picture {
        let Some(blob) = avatar else {
            return Picture::Unset;
        };
        if let Some(read) = self.held.get(blob) {
            return read.clone().map_or(Picture::Unset, Picture::Drawn);
        }
        let asked_again = self.heads.is_some() && self.unanswered.contains(blob);
        if !asked_again && !self.reading.contains_key(blob) {
            self.read(*blob, cx);
        }
        Picture::Coming
    }

    fn read(&mut self, id: BlobId, cx: &mut Context<Self>) {
        let ask = cx.host().ask::<BlobGet>(blob_get_id(&id));
        let task = cx.spawn(async move |this, cx| {
            let answer = ask.await;
            let lost = answer.as_ref().is_err_and(unanswered);
            let picture = answer.ok().flatten().and_then(|bytes| {
                let format = crate::picture::picture_format(&bytes)?;
                Some(Arc::new(Image::from_bytes(format, bytes)))
            });
            let _ = this.update(cx, |portraits, cx| {
                portraits.reading.remove(&id);
                if lost {
                    portraits.unanswered.insert(id);
                    return portraits.follow_heads(cx);
                }
                portraits.unanswered.remove(&id);
                if portraits.unanswered.is_empty() {
                    portraits.heads = None;
                }
                portraits.held.insert(id, picture);
                cx.notify();
            });
        });
        self.reading.insert(id, task);
    }

    fn follow_heads(&mut self, cx: &mut Context<Self>) {
        if self.heads.is_some() {
            return;
        }
        let host = cx.host();
        self.heads = Some(cx.spawn(async move |this, cx| {
            let mut heads = Feed::<ChainHeads>::open((), &host);
            let mut standing = None;
            while let Some(told) = heads.next(&host).await {
                let later = match told {
                    Told::Connected => true,
                    Told::Item(head) => {
                        let stood = standing.replace(head.height);
                        stood.is_some_and(|stood| head.height > stood)
                    }
                };
                if later && this.update(cx, Self::ask_again).is_err() {
                    return;
                }
            }
            let _ = this.update(cx, |portraits, _| portraits.heads = None);
        }));
    }

    fn ask_again(&mut self, cx: &mut Context<Self>) {
        let resting = (self.unanswered.iter()).filter(|id| !self.reading.contains_key(id));
        for id in resting.copied().collect::<Vec<_>>() {
            self.read(id, cx);
        }
    }
}

/// The faces of the accounts a view has read, all of them or one at a time: what identity's rows
/// say, and what was read beside them so far.
#[derive(Clone, Default)]
pub struct Faces {
    cards: Rc<BTreeMap<AccountNumber, Card>>,
    portraits: Option<Entity<Portraits>>,
}

impl Faces {
    pub fn new<V>(cx: &mut Context<V>) -> Self {
        Self {
            cards: Rc::default(),
            portraits: Some(cx.new(|_| Portraits::default())),
        }
    }

    /// Takes the accounts as identity lists them now, and says whether a face moved.
    pub fn list(&mut self, accounts: &[Account]) -> bool {
        let stands = |account: &Account| {
            (self.cards.get(&account.number)).is_some_and(|card| card.shows(account))
        };
        if self.cards.len() == accounts.len() && accounts.iter().all(stands) {
            return false;
        }
        let cards = (accounts.iter()).map(|account| (account.number, Card::of(account)));
        self.cards = Rc::new(cards.collect());
        true
    }

    /// Takes one account beside those known, for a view that reads each as it comes.
    pub fn meet(&mut self, account: &Account) {
        Rc::make_mut(&mut self.cards).insert(account.number, Card::of(account));
    }

    /// The name account `account` goes by, once it is known.
    pub fn name(&self, account: AccountNumber) -> Option<&SharedString> {
        self.cards.get(&account).map(|card| &card.name)
    }

    /// Account `account`'s; its first ask reads what its row does not hold.
    pub fn of(&self, account: AccountNumber, cx: &mut impl AppContext) -> Wearer {
        let card = self.cards.get(&account);
        card.map_or_else(Wearer::unknown, |card| {
            card.worn(self.portraits.as_ref(), cx)
        })
    }

    /// The one who did something: an account's, or the chain's own.
    pub fn by(&self, principal: &Principal, cx: &mut impl AppContext) -> Wearer {
        match principal {
            Principal::Account(account) => self.of(*account, cx),
            Principal::Root => Wearer::chain(),
        }
    }

    pub fn same_as(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.cards, &other.cards)
            && self.portraits.is_some() == other.portraits.is_some()
    }
}
