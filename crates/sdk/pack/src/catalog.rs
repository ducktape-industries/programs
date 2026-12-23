//! The catalog a founding offers (`catalog.toml`): each program or view a founder picks, by its
//! network id, with a title, a line, the roles it fills and its params, written into the bundle with
//! what each one's code states it needs, a role as the offer that fills it, its code file and
//! founding.toml's params and roles; and each program its repository leaves out, with why.
use std::collections::BTreeMap;

use toml::{Table, Value};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub needs: Vec<String>,
    pub roles: Vec<String>,
    pub view: Option<String>,
    pub packed: Option<String>,
    pub params: Option<String>,
}

/// What a program's code states it cannot run without: programs by id, and roles.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Needed {
    pub programs: Vec<String>,
    pub roles: Vec<String>,
}

pub type Needs = BTreeMap<String, Needed>;

impl Offer {
    pub fn code(&self) -> String {
        match &self.view {
            Some(module) => format!("{module}.wasm"),
            None => format!("{}.wasm", crate_of(&self.id)),
        }
    }
}

pub fn crate_of(id: &str) -> &str {
    id.rsplit_once('/').map_or(id, |(_, name)| name)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftOut {
    pub id: String,
    pub why: String,
}

pub fn left_out(catalog: &str) -> Result<Vec<LeftOut>, String> {
    let table: Table = toml::from_str(catalog).map_err(|why| format!("catalog.toml: {why}"))?;
    founded(&table, "left_out")
        .into_iter()
        .map(|entry| {
            let text = |key: &str| {
                entry
                    .get(key)
                    .and_then(Value::as_str)
                    .filter(|text| !text.is_empty())
                    .map(str::to_owned)
                    .ok_or_else(|| format!("catalog.toml: a [[left_out]] entry has no {key}"))
            };
            Ok(LeftOut {
                id: text("id")?,
                why: text("why")?,
            })
        })
        .collect()
}

// Each of `built`, a repository's program crates, that `catalog` neither offers nor leaves out, or
// does both of, and each id it leaves out that is none of them.
pub fn unanswered<'a>(
    catalog: &str,
    built: impl Iterator<Item = &'a str>,
) -> Result<Vec<String>, String> {
    let (offers, left_out) = (offers(catalog)?, left_out(catalog)?);
    let offered = |name: &str| {
        let offers = offers.iter().filter(|offer| offer.view.is_none());
        offers.into_iter().any(|offer| crate_of(&offer.id) == name)
    };
    let left = |name: &str| left_out.iter().any(|left| crate_of(&left.id) == name);
    let built: Vec<&str> = built.collect();
    let wrong = built
        .iter()
        .filter_map(|name| match (offered(name), left(name)) {
            (false, false) => Some(format!("{name} is neither offered nor left out")),
            (true, true) => Some(format!("{name} is both offered and left out")),
            _ => None,
        });
    let unknown = left_out
        .iter()
        .filter(|left| !built.contains(&crate_of(&left.id)))
        .map(|left| format!("{} is left out and is no program built here", left.id));
    Ok(wrong.chain(unknown).collect())
}

fn strings(program: &Table, key: &str, id: &str) -> Result<Vec<String>, String> {
    let Some(listed) = program.get(key) else {
        return Ok(Vec::new());
    };
    let listed = listed
        .as_array()
        .ok_or_else(|| format!("catalog.toml: {id}'s {key} is no list"))?;
    listed
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("catalog.toml: {id}'s {key} lists a non-string"))
        })
        .collect()
}

pub fn offers(catalog: &str) -> Result<Vec<Offer>, String> {
    let table: Table = toml::from_str(catalog).map_err(|why| format!("catalog.toml: {why}"))?;
    let programs = table
        .get("programs")
        .and_then(Value::as_array)
        .ok_or("catalog.toml offers no [[programs]]")?;
    let offers = programs
        .iter()
        .map(|program| {
            let program = program
                .as_table()
                .ok_or("catalog.toml: a [[programs]] entry is no table")?;
            let text = |key: &str| {
                program
                    .get(key)
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .ok_or_else(|| format!("catalog.toml: an entry has no {key}"))
            };
            let optional = |key: &str| program.get(key).and_then(Value::as_str).map(str::to_owned);
            let id = text("id")?;
            Ok(Offer {
                title: text("title")?,
                summary: text("summary")?,
                needs: strings(program, "needs", &id)?,
                roles: strings(program, "roles", &id)?,
                view: optional("view"),
                packed: optional("packed"),
                params: optional("params"),
                id,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let states_its_own =
        |offer: &&Offer| offer.view.is_none() && offer.packed.is_none() && !offer.needs.is_empty();
    if let Some(offer) = offers.iter().find(states_its_own) {
        return Err(format!(
            "catalog.toml names what {} needs, which its code states (Program::REQUIRES)",
            offer.id
        ));
    }
    Ok(offers)
}

fn founded<'a>(founding: &'a Table, key: &str) -> Vec<&'a Table> {
    founding
        .get(key)
        .and_then(Value::as_array)
        .map(|listed| listed.iter().filter_map(Value::as_table).collect())
        .unwrap_or_default()
}

fn ids_it_needs(
    offer: &Offer,
    offers: &[Offer],
    founded: &[&Table],
    needs: &Needs,
) -> Result<Vec<String>, String> {
    let Some(Needed { programs, roles }) = needs.get(&offer.id) else {
        return Ok(Vec::new());
    };
    let founded_in = |role: &str| {
        let fills = |program: &&&Table| {
            let roles = program.get("roles").and_then(Value::as_array);
            roles.is_some_and(|roles| roles.iter().any(|filled| filled.as_str() == Some(role)))
        };
        let program = founded.iter().find(fills)?;
        program.get("id").and_then(Value::as_str)
    };
    let offered_in = |role: &str| {
        let fills = |other: &&Offer| other.roles.iter().any(|filled| filled == role);
        offers.iter().find(fills).map(|other| other.id.as_str())
    };
    let mut ids = programs.clone();
    for role in roles {
        let filled_by = founded_in(role)
            .or_else(|| offered_in(role))
            .ok_or_else(|| {
                format!(
                    "{} needs the role {role}, which nothing catalog.toml offers fills",
                    offer.id
                )
            })?;
        let is_listed = ids.iter().any(|id| id == filled_by);
        if !is_listed {
            ids.push(filled_by.to_owned());
        }
    }
    Ok(ids)
}

// `held` says whether an offer's packed code is there. `whole` asks for every offer; without it, one
// packed outside its repository (`packed`) may be left out, unless founding.toml founds it.
pub fn written(
    catalog: &str,
    founding: &str,
    whole: bool,
    held: impl Fn(&Offer) -> bool,
    needs: &Needs,
) -> Result<String, String> {
    let founding: Table =
        toml::from_str(founding).map_err(|why| format!("founding.toml: {why}"))?;
    let programs = founded(&founding, "programs");
    let mut offers = offers(catalog)?;
    let needed = offers
        .iter()
        .map(|offer| ids_it_needs(offer, &offers, &programs, needs));
    let needed = needed.collect::<Result<Vec<_>, String>>()?;
    for (offer, needed) in offers.iter_mut().zip(needed) {
        offer.needs.extend(needed);
    }
    for offer in &offers {
        let offered = |id: &String| offers.iter().any(|other| other.id == *id);
        if let Some(need) = offer.needs.iter().find(|need| !offered(need)) {
            return Err(format!(
                "{} needs {need}, which catalog.toml does not offer",
                offer.id
            ));
        }
    }
    let named =
        |entry: &Table, key: &str| entry.get(key).and_then(Value::as_str).map(str::to_owned);
    let as_program = |id: &str| {
        offers
            .iter()
            .any(|offer| offer.id == id && offer.view.is_none())
    };
    let as_view = |id: &str| {
        offers
            .iter()
            .any(|offer| offer.id == id && offer.view.is_some())
    };
    for program in &programs {
        let id = named(program, "id").unwrap_or_default();
        if !as_program(&id) {
            return Err(format!(
                "founding.toml founds {id}, which catalog.toml does not offer"
            ));
        }
    }
    let views = founded(&founding, "blobs");
    for view in &views {
        let name = named(view, "name").unwrap_or_default();
        if !as_view(&name) {
            return Err(format!(
                "founding.toml lists the view {name}, which catalog.toml does not offer"
            ));
        }
    }
    let place = |program: &Table| {
        let id = named(program, "id").unwrap_or_default();
        (offers.iter().position(|offer| offer.id == id), id)
    };
    for pair in programs.windows(2) {
        let ((before, first), (after, then)) = (place(pair[0]), place(pair[1]));
        if after < before {
            return Err(format!(
                "founding.toml founds {first} before {then}, which catalog.toml offers first: a founding founds in the catalog's order, each after what its init calls"
            ));
        }
    }
    let founds = |id: &str| {
        let is = |entry: &Table, key: &str| named(entry, key).as_deref() == Some(id);
        programs.iter().any(|program| is(program, "id"))
            || views.iter().any(|view| is(view, "name"))
    };
    let unmet = offers
        .iter()
        .filter(|offer| founds(&offer.id))
        .find_map(|offer| Some((offer, offer.needs.iter().find(|need| !founds(need))?)));
    if let Some((offer, need)) = unmet {
        return Err(format!(
            "founding.toml founds {}, which needs {need}, which it does not found",
            offer.id
        ));
    }
    let unfounded = offers
        .iter()
        .find(|offer| !offer.id.contains('/') && !founds(&offer.id));
    if let Some(offer) = unfounded {
        return Err(format!(
            "catalog.toml offers {}, an id with no owner that founding.toml does not found, and programs refuses a new one after founding",
            offer.id
        ));
    }
    let missing = offers
        .iter()
        .find(|offer| !held(offer) && (whole || offer.packed.is_none() || founds(&offer.id)));
    if let Some(offer) = missing {
        return Err(format!(
            "{} is offered, and no packed folder holds its {}",
            offer.id,
            offer.code()
        ));
    }
    let listed = |items: &[String]| Value::Array(items.iter().cloned().map(Value::from).collect());
    let entries = offers
        .iter()
        .filter(|offer| held(offer))
        .map(|offer| {
            let founded_as = programs
                .iter()
                .find(|program| named(program, "id").as_deref() == Some(offer.id.as_str()));
            let mut entry = Table::new();
            entry.insert("id".to_owned(), offer.id.clone().into());
            entry.insert("code".to_owned(), offer.code().into());
            let roles = match founded_as {
                Some(_) if !offer.roles.is_empty() => {
                    return Err(format!(
                        "catalog.toml names {}'s roles, which founding.toml names",
                        offer.id
                    ));
                }
                Some(program) => program.get("roles").cloned().unwrap_or_else(|| listed(&[])),
                None => listed(&offer.roles),
            };
            let params = match founded_as {
                Some(_) if offer.params.is_some() => {
                    return Err(format!(
                        "catalog.toml names the params of {}, which founding.toml founds",
                        offer.id
                    ));
                }
                Some(program) => program.get("params").cloned(),
                None => offer.params.clone().map(Value::from),
            };
            if let Some(params) = params {
                entry.insert("params".to_owned(), params);
            }
            if offer.view.is_some() {
                entry.insert("view".to_owned(), true.into());
            }
            entry.insert("roles".to_owned(), roles);
            entry.insert("title".to_owned(), offer.title.clone().into());
            entry.insert("summary".to_owned(), offer.summary.clone().into());
            entry.insert("needs".to_owned(), listed(&offer.needs));
            Ok(Value::Table(entry))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let mut written = Table::new();
    written.insert("programs".to_owned(), Value::Array(entries));
    Ok(written.to_string())
}

#[cfg(test)]
mod tests {
    use super::{Needed, Needs, Offer, left_out, offers, unanswered, written};

    const FOUNDING: &str = "[[programs]]\nid = \"programs\"\ncode = \"programs.wasm\"\nroles = [\"programs\"]\n\n[[programs]]\nid = \"forge\"\ncode = \"forge.wasm\"\nparams = \"forge.params\"\n\n[[blobs]]\nname = \"lens\"\ncode = \"lens_view.wasm\"\n";
    const CATALOG: &str = "[[programs]]\nid = \"programs\"\ntitle = \"Programs\"\nsummary = \"s\"\n\n[[programs]]\nid = \"forge\"\ntitle = \"Forge\"\nsummary = \"s\"\n\n[[programs]]\nid = \"o/town\"\ntitle = \"Town\"\nsummary = \"s\"\nroles = [\"town\"]\nparams = \"town.params\"\n\n[[programs]]\nid = \"lens\"\nview = \"lens_view\"\ntitle = \"Lens\"\nsummary = \"s\"\n\n[[programs]]\nid = \"o/game\"\npacked = \"lab\"\nroles = [\"game\"]\ntitle = \"Game\"\nsummary = \"s\"\n";

    fn needs() -> Needs {
        needing("o/town", "forge")
    }

    fn needing(whose: &str, needed: &str) -> Needs {
        let needed = Needed {
            programs: vec![needed.to_owned()],
            roles: Vec::new(),
        };
        Needs::from([(whose.to_owned(), needed)])
    }

    #[test]
    fn a_role_needed_is_written_as_the_offer_that_fills_it_in_either_file() {
        let states = |role: &str| {
            let needed = Needed {
                programs: Vec::new(),
                roles: vec![role.to_owned()],
            };
            Needs::from([("o/game".to_owned(), needed)])
        };
        let needs_of_game = |role: &str| {
            let written = written(CATALOG, FOUNDING, true, all, &states(role)).unwrap();
            programs(&written)[4]["needs"].clone()
        };
        assert_eq!(needs_of_game("programs")[0].as_str(), Some("programs"));
        assert_eq!(needs_of_game("town")[0].as_str(), Some("o/town"));
        let refused = written(CATALOG, FOUNDING, true, all, &states("push")).unwrap_err();
        assert!(refused.contains("needs the role push"), "{refused}");
    }

    fn all(_: &Offer) -> bool {
        true
    }

    fn programs(written: &str) -> Vec<toml::Value> {
        let catalog: toml::Table = toml::from_str(written).unwrap();
        catalog["programs"].as_array().unwrap().clone()
    }

    #[test]
    fn the_written_catalog_takes_founding_tomls_roles_and_params_and_its_own_for_the_rest() {
        let programs = programs(&written(CATALOG, FOUNDING, true, all, &needs()).unwrap());
        assert_eq!(programs[0]["roles"].as_array().unwrap().len(), 1);
        assert_eq!(programs[1]["params"].as_str(), Some("forge.params"));
        assert_eq!(programs[2]["code"].as_str(), Some("town.wasm"));
        assert_eq!(programs[2]["roles"][0].as_str(), Some("town"));
        assert_eq!(programs[2]["needs"][0].as_str(), Some("forge"));
        assert_eq!(programs[2]["params"].as_str(), Some("town.params"));
        assert!(programs[3].get("params").is_none());
        assert_eq!(programs[3]["code"].as_str(), Some("lens_view.wasm"));
        assert_eq!(programs[3]["view"].as_bool(), Some(true));
        assert_eq!(programs[4]["code"].as_str(), Some("game.wasm"));
    }

    #[test]
    fn an_offer_packed_outside_is_left_out_only_where_the_whole_catalog_is_not_asked() {
        let here = |offer: &Offer| offer.packed.is_none();
        let programs = programs(&written(CATALOG, FOUNDING, false, here, &needs()).unwrap());
        assert_eq!(programs.len(), 4);
        assert!(programs.iter().all(|p| p["id"].as_str() != Some("o/game")));
        let whole = written(CATALOG, FOUNDING, true, here, &needs());
        let refused = whole.unwrap_err();
        assert!(refused.contains("o/game is offered"), "{refused}");
    }

    #[test]
    fn a_bare_offer_the_founding_does_not_found_is_refused() {
        let bare = CATALOG.replace("o/town", "town");
        assert!(
            written(&bare, FOUNDING, true, all, &needs())
                .unwrap_err()
                .contains("offers town")
        );
    }

    #[test]
    fn a_founded_program_or_view_the_catalog_does_not_offer_or_whose_roles_it_names_is_refused() {
        let unoffered = FOUNDING.replace("\"forge\"", "\"board\"");
        assert!(
            written(CATALOG, &unoffered, true, all, &needs())
                .unwrap_err()
                .contains("founds board")
        );
        let unlisted = FOUNDING.replace("\"lens\"", "\"explorer\"");
        assert!(
            written(CATALOG, &unlisted, true, all, &needs())
                .unwrap_err()
                .contains("view explorer")
        );
        let named = CATALOG.replacen(
            "summary = \"s\"\n",
            "summary = \"s\"\nroles = [\"programs\"]\n",
            1,
        );
        assert!(
            written(&named, FOUNDING, true, all, &needs())
                .unwrap_err()
                .contains("names programs's roles")
        );
        let params = CATALOG.replacen(
            "title = \"Forge\"\n",
            "title = \"Forge\"\nparams = \"f.params\"\n",
            1,
        );
        assert!(
            written(&params, FOUNDING, true, all, &needs())
                .unwrap_err()
                .contains("params of forge")
        );
    }

    #[test]
    fn a_founding_out_of_the_catalogs_order_is_refused() {
        let reordered = "[[programs]]\nid = \"forge\"\ncode = \"forge.wasm\"\n\n[[programs]]\nid = \"programs\"\ncode = \"programs.wasm\"\nroles = [\"programs\"]\n";
        assert!(
            written(CATALOG, reordered, true, all, &needs())
                .unwrap_err()
                .contains("founds forge before programs")
        );
    }

    #[test]
    fn a_founding_that_leaves_out_what_a_founded_program_needs_is_refused() {
        let needing = needing("forge", "o/town");
        assert!(
            written(CATALOG, FOUNDING, true, all, &needing)
                .unwrap_err()
                .contains("founds forge, which needs o/town")
        );
    }

    #[test]
    fn a_need_the_catalog_does_not_offer_is_refused() {
        let unoffered = needing("forge", "board");
        assert!(
            written(CATALOG, FOUNDING, true, all, &unoffered)
                .unwrap_err()
                .contains("needs board")
        );
    }

    #[test]
    fn a_catalog_that_names_a_built_programs_needs_itself_is_refused() {
        let named = CATALOG.replacen(
            "title = \"Forge\"\n",
            "title = \"Forge\"\nneeds = [\"o/town\"]\n",
            1,
        );
        assert!(
            offers(&named)
                .unwrap_err()
                .contains("which its code states")
        );
    }

    #[test]
    fn a_founded_program_or_one_built_here_whose_code_is_nowhere_is_refused() {
        let but_forge = |offer: &Offer| offer.id != "forge";
        let refused = written(CATALOG, FOUNDING, false, but_forge, &needs()).unwrap_err();
        assert!(refused.contains("holds its forge.wasm"), "{refused}");
        let game = "[[programs]]\nid = \"o/game\"\ncode = \"game.wasm\"\n";
        let outside = format!("{FOUNDING}\n{game}");
        let catalog = CATALOG.replace("roles = [\"game\"]\n", "");
        written(&catalog, &outside, true, all, &needs()).unwrap();
        let here = |offer: &Offer| offer.packed.is_none();
        let refused = written(&catalog, &outside, false, here, &needs()).unwrap_err();
        assert!(refused.contains("holds its game.wasm"), "{refused}");
    }

    #[test]
    fn every_program_a_repository_builds_is_offered_or_left_out_with_a_reason() {
        let left = format!("{CATALOG}\n[[left_out]]\nid = \"o/speech\"\nwhy = \"its params\"\n");
        let answered = |built: &[&str]| unanswered(&left, built.iter().copied()).unwrap();
        assert!(answered(&["programs", "forge", "town", "speech"]).is_empty());
        assert_eq!(
            answered(&["huddle"]),
            [
                "huddle is neither offered nor left out",
                "o/speech is left out and is no program built here"
            ]
        );
        let twice = left.replace("o/speech", "o/town");
        assert_eq!(
            unanswered(&twice, ["town"].into_iter()).unwrap(),
            ["town is both offered and left out"]
        );
        let silent = left.replace("\"its params\"", "\"\"");
        assert!(left_out(&silent).unwrap_err().contains("has no why"));
    }
}
