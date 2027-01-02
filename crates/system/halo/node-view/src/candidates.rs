//! Whether more of the network's computers should validate it, from what the network says of each resident (README).
use validators_role::LOSES_TWO_AND_SPARES_ONE;

use crate::queries::{Node, Seating};

/// How many validators a network is better run by.
pub(crate) const ENOUGH: u64 = LOSES_TWO_AND_SPARES_ONE as u64;

/// `caught_up` counts the residents a vote could seat: the node of each said once that it had caught up, and may be off
/// by now. `refused` is why nobody can be voted in here yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Candidates {
    pub(crate) validators: u64,
    pub(crate) caught_up: u64,
    pub(crate) refused: Option<String>,
}

impl Candidates {
    /// None where the network says of some resident nothing of how it stands.
    pub(crate) fn of(members: &[Node]) -> Option<Self> {
        let residents = members.iter().filter(|node| !node.validator);
        let seatings = residents.map(|node| node.seating.as_ref());
        let seatings: Vec<&Seating> = seatings.collect::<Option<_>>()?;
        let refused = refused_alike(&seatings);
        let could_sit = seatings.iter().filter(|seating| match refused {
            Some(_) => seating.caught_up.is_some(),
            None => seating.refused.is_none(),
        });
        Some(Self {
            validators: (members.len() - seatings.len()) as u64,
            caught_up: could_sit.count() as u64,
            refused,
        })
    }

    pub(crate) fn could_validate(&self) -> u64 {
        self.validators + self.caught_up
    }

    pub(crate) fn need_no_vote(&self) -> bool {
        self.could_validate() < ENOUGH
    }

    pub(crate) fn could_grow(&self) -> bool {
        (self.validators < ENOUGH) & !self.need_no_vote()
    }
}

/// A reason the network gives for every one of several residents is its own: what one computer lacks stands on that
/// computer's page.
fn refused_alike(seatings: &[&Seating]) -> Option<String> {
    let (first, others) = seatings.split_first()?;
    let is_everyones = others.iter().all(|other| other.refused == first.refused);
    let refused = first.refused.clone()?;
    (is_everyones & !others.is_empty()).then_some(refused)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(key: u8, seating: Option<Seating>) -> Node {
        Node {
            validator: false,
            seating,
            ..Node::outside(vec![key])
        }
    }

    fn seating(refused: Option<&str>, caught_up: Option<u64>) -> Option<Seating> {
        Some(Seating {
            refused: refused.map(str::to_owned),
            caught_up,
            awaited: None,
        })
    }

    fn stands(validators: u8, residents: Vec<Option<Seating>>) -> Option<Candidates> {
        let validators = (0..validators).map(|key| Node {
            validator: true,
            ..Node::outside(vec![key])
        });
        let residents = residents.into_iter().zip(100..);
        let residents = residents.map(|(seating, key)| member(key, seating));
        let members: Vec<Node> = validators.chain(residents).collect();
        Candidates::of(&members)
    }

    #[test]
    fn a_computer_needs_no_vote_until_enough_can_validate() {
        let of = |validators, caught_up| {
            stands(validators, vec![seating(None, Some(9)); caught_up])
                .expect("each says how it stands")
        };
        for (validators, caught_up) in [(1, 2), (1, 4), (4, 1)] {
            let few = of(validators, caught_up);
            assert!(few.need_no_vote() & !few.could_grow(), "{few:?}");
        }
        for (validators, caught_up) in [(1, 5), (3, 9), (5, 1)] {
            let enough = of(validators, caught_up);
            assert!(enough.could_grow() & !enough.need_no_vote(), "{enough:?}");
        }
        for caught_up in [0, 3] {
            let grown = of(6, caught_up);
            assert!(!grown.could_grow() & !grown.need_no_vote(), "{grown:?}");
        }
    }

    #[test]
    fn what_holds_every_resident_back_is_the_networks_and_what_one_lacks_its_own() {
        let old = || seating(Some("the rules are too old"), Some(9));
        let behind = || seating(Some("its node has not caught up"), None);
        let all = stands(1, vec![old(); 5]).expect("each says how it stands");
        assert_eq!(all.refused.as_deref(), Some("the rules are too old"));
        assert!(all.could_grow());
        for residents in [vec![old()], vec![behind(), seating(None, Some(9)), old()]] {
            let stands = stands(1, residents).expect("each says how it stands");
            assert_eq!(stands.refused, None);
        }
        let told = vec![seating(None, Some(9)), None];
        assert_eq!(stands(1, told), None, "one says nothing");
    }
}
