//! Where people, teams and policies have their pages here, for the links to them.
use ownership_role::link::Place;
use ownership_role::{Party, PolicyId};
use view::host::{Error, Host};

/// The programs whose screens show people, and teams and policies, none where no program does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Screens {
    pub people: Option<String>,
    pub sharing: Option<String>,
}

fn minted(chain: &str, screen: &Option<String>, way: &[String]) -> Option<String> {
    let way: Vec<&str> = way.iter().map(String::as_str).collect();
    ducklink::mint(chain, screen.as_ref()?, &way)
}

impl Screens {
    pub async fn here(host: &Host) -> Result<Screens, Error> {
        let people = host.seated(abi::role::IDENTITY);
        let sharing = host.seated(abi::role::OWNERSHIP);
        let (people, sharing) = futures::try_join!(people, sharing)?;
        Ok(Screens { people, sharing })
    }

    pub fn party(&self, chain: &str, party: &Party) -> Option<String> {
        match party {
            Party::Account(number) => {
                minted(chain, &self.people, &identity_role::link::account(*number))
            }
            Party::Group(group) => minted(chain, &self.sharing, &Place::Group(*group).way()),
            Party::Program(_) | Party::Vote => None,
        }
    }

    pub fn policy(&self, chain: &str, id: PolicyId) -> Option<String> {
        minted(chain, &self.sharing, &Place::Policy(id).way())
    }
}
