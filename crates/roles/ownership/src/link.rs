//! The ways to a team and to a policy on the screen of whichever program fills the role.
use crate::{GroupId, PolicyId};

const GROUP: &str = "group";
const POLICY: &str = "policy";

/// What a way leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Group(GroupId),
    Policy(PolicyId),
}

impl Place {
    pub fn way(self) -> Vec<String> {
        let (kind, id) = match self {
            Place::Group(id) => (GROUP, id),
            Place::Policy(id) => (POLICY, id),
        };
        vec![kind.to_owned(), id.to_string()]
    }

    pub fn at(path: &[&str]) -> Option<Place> {
        match path {
            [GROUP, id] => id.parse().ok().map(Place::Group),
            [POLICY, id] => id.parse().ok().map(Place::Policy),
            _ => None,
        }
    }
}

#[test]
fn a_way_leads_back_to_its_place() {
    for place in [Place::Group(4), Place::Policy(150)] {
        let way = place.way();
        let steps: Vec<&str> = way.iter().map(String::as_str).collect();
        assert_eq!(Place::at(&steps), Some(place));
    }
    assert_eq!(Place::at(&["group", "four"]), None);
    assert_eq!(Place::at(&["12"]), None);
}
