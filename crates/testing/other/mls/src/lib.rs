//! A second program in the role `mls`, for tests: an account's key is one row, its secret is drawn from the
//! account's number and the version, and no device shares anything on the chain or leaves a copy for recovery
//! words. It shares nothing with the mls program but the role.
use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use mls_role::{
    ACCOUNT_KEY_KIND, AccountKey, AccountKeyMoved, MOST_ASKED, PageResponse, Query, ROLE, Reply,
    Stand,
};
use program::implements::Traits;
use program::schema::Table;
use program::tools::Tools;
use program::{Error, ExecCtx, Program, QueryCtx, invalid};
use seal::account::{Opening, SCHEME};
use store::Map;
use subscriptions_trait::Announced;

const KEPT: Map<AccountNumber, Kept> = Map::new("kept/");

/// An account's key: its newest version, the highest one that a device has left it since, and the public
/// half of the newest.
#[derive(Clone, Debug, Default, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Kept {
    newest: u32,
    left: u32,
    public: Vec<u8>,
}

impl Kept {
    fn live(&self) -> Option<u32> {
        (self.newest > self.left).then_some(self.newest)
    }

    fn stand(&self, version: u32) -> Stand {
        match version {
            version if (version <= self.left) | (version > self.newest) => Stand::Left,
            version if version < self.newest => Stand::Replaced,
            _ => Stand::Live,
        }
    }
}

/// What becomes of an account's own key, as anybody says.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    program::Described,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// A device of the account makes the next version.
    #[tool_op(ends = at_once, description = "Have the next version of an account's key made. Any account.", example = makes)]
    Makes(AccountNumber) = 128,
    /// A device leaves the account, which had every version until now.
    #[tool_op(ends = at_once, description = "Say that a device left an account, which had every version of its key until now. Any account.", example = loses)]
    LosesADevice(AccountNumber) = 129,
}

fn makes() -> Op {
    Op::Makes(15)
}

fn loses() -> Op {
    Op::LosesADevice(15)
}

pub fn secret(account: AccountNumber, version: u32) -> [u8; 32] {
    let mut secret = [version as u8; 32];
    secret[..8].copy_from_slice(&account.to_le_bytes());
    secret
}

fn kept(ctx: &QueryCtx, account: AccountNumber) -> Result<Kept, Error> {
    Ok(KEPT.get(ctx, &account)?.unwrap_or_default())
}

fn announce(ctx: &ExecCtx, account: AccountNumber, kept: &Kept) {
    let address = ducklink::path(&ctx.env().program, &[&account.to_string()]);
    let moved = AccountKeyMoved {
        account,
        version: kept.live(),
        left: (kept.left > 0).then_some(kept.left),
    };
    let announced = Announced {
        addresses: address.into_iter().collect(),
        kind: ACCOUNT_KEY_KIND.to_owned(),
        by: None,
        text: "a key moved".to_owned(),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: abi::encode(&moved),
    };
    subscriptions_trait::announce(ctx, announced, None);
}

fn few<T>(asked: &[T]) -> Result<(), Error> {
    match asked.len() > MOST_ASKED {
        true => Err(invalid(format!("ask of {MOST_ASKED} at most"))),
        false => Ok(()),
    }
}

pub struct Keyring;

impl Program for Keyring {
    const NAME: &'static str = "keyring";
    const FILLS: &'static [&'static str] = &[ROLE];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [Table] = &[KEPT.table()];
    const ASKS: Traits = program::asks!();

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        let (Op::Makes(account) | Op::LosesADevice(account)) = op;
        let was = kept(ctx, account)?;
        let now = match op {
            Op::Makes(_) => {
                let newest = was.newest + 1;
                Kept {
                    newest,
                    public: Opening::of(&secret(account, newest)).sealing_key(),
                    ..was
                }
            }
            Op::LosesADevice(_) => Kept {
                left: was.newest,
                ..was
            },
        };
        KEPT.put(ctx, &account, &now);
        announce(ctx, account, &now);
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Keys { accounts } => {
                few(&accounts)?;
                let key = |account: &AccountNumber| {
                    let kept = kept(ctx, *account)?;
                    Ok(kept.live().map(|version| AccountKey {
                        version,
                        scheme: SCHEME.to_owned(),
                        public: kept.public,
                    }))
                };
                let keys: Result<_, Error> = accounts.iter().map(key).collect();
                Reply::Keys(keys?)
            }
            Query::Stand { keys } => {
                few(&keys)?;
                let stand = |(account, version): &(AccountNumber, u32)| {
                    Ok(kept(ctx, *account)?.stand(*version))
                };
                let stand: Result<_, Error> = keys.iter().map(stand).collect();
                Reply::Stand(stand?)
            }
            Query::Words { .. } => Reply::Words(PageResponse {
                height: ctx.env().height,
                items: Vec::new(),
                next: None,
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use program::MockChain;
    use program::{MockHost, Origin};

    use super::*;

    #[test]
    fn answers_what_the_mls_role_is_asked() {
        conformance::answers::<mls_role::Contract, Keyring>();
    }

    #[test]
    fn a_version_stands_until_the_next_and_none_that_a_lost_device_had_does() {
        let mut chain = MockChain::founded(MockHost::roles_with(ROLE, Keyring::NAME));
        chain.seat::<Keyring>(Keyring::NAME);
        chain.register(Keyring::NAME, 900);
        chain.hold("key", 15);
        let says = |op: Op| {
            let by = Origin::Signed("key".into());
            chain.submit(by, Keyring::NAME, &op).unwrap();
        };
        let stand = || {
            let keys = (1..=3).map(|version| (15, version)).collect();
            match chain.query(Keyring::NAME, &Query::Stand { keys }).unwrap() {
                Reply::Stand(stand) => stand,
                other => panic!("{other:?}"),
            }
        };
        says(Op::Makes(15));
        assert_eq!(stand(), [Stand::Live, Stand::Left, Stand::Left]);
        says(Op::Makes(15));
        assert_eq!(stand(), [Stand::Replaced, Stand::Live, Stand::Left]);
        says(Op::LosesADevice(15));
        assert_eq!(stand(), [Stand::Left; 3]);
        says(Op::Makes(15));
        assert_eq!(stand(), [Stand::Left, Stand::Left, Stand::Live]);
    }
}
