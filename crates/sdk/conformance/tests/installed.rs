//! What an app that is installed already stops without. It asks these on its way to something else and can't be changed
//! from here, so no role holds one in a feature that a program may leave out: each has a plain answer there too.
use program::Interface;
use program::tools::{Described, Tools};

/// A query of a role, and what an installed app no longer does where it is refused.
type Stops = (&'static str, &'static str);

fn wrong<R: Interface>(stops: &[Stops]) -> Vec<String>
where
    R::Op: Described,
    R::Query: Described,
{
    let queries = Tools::of::<R::Op, R::Query>().queries;
    let mut wrong = Vec::new();
    for (query, does) in stops {
        let asked = format!("query {query}");
        if !queries.iter().any(|tool| tool.variant == *query) {
            wrong.push(format!(
                "{}: {asked} is gone, and no installed app {does}",
                R::NAME
            ));
        }
        let of_it = R::OPTIONAL
            .iter()
            .filter(|feature| feature.asked.contains(&asked.as_str()));
        wrong.extend(of_it.map(|feature| {
            format!(
                "{}: where {} is left out, no installed app {does}, since it asks {asked}",
                R::NAME,
                feature.name
            )
        }));
    }
    wrong
}

#[test]
fn no_feature_takes_with_it_what_an_installed_app_stops_without() {
    let wrong = [
        wrong::<identity_role::Contract>(&[
            ("OfKey", "says who is signed in"),
            ("Get", "says who is signed in"),
            ("Generation", "enrolls its device for notices"),
        ]),
        wrong::<programs_role::Contract>(&[
            ("Roster", "shows any program"),
            ("Sections", "shows any program"),
            ("Renames", "shows any program"),
            ("Filled", "shows any program"),
        ]),
        wrong::<crosspond_role::Contract>(&[
            ("Links", "ends a network"),
            ("Holder", "ends a network that is linked with another"),
        ]),
    ];
    let wrong = wrong.concat();
    assert!(wrong.is_empty(), "{wrong:#?}");
}
