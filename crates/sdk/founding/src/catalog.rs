//! The catalog a founding offers (`catalog.toml`): each program or view a founder picks, by its
//! network id, with a title, a line, the roles it fills and its params, written into the bundle with
//! what each one's code states it needs, its code file and founding.toml's params and roles.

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

pub type Needs = BTreeMap<String, Vec<String>>;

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

pub fn written(
    catalog: &str,
    founding: &str,
    packed: bool,
    needs: &Needs,
) -> Result<String, String> {
    let mut offers = offers(catalog)?;
    for offer in &mut offers {
        offer
            .needs
            .extend(needs.get(&offer.id).into_iter().flatten().cloned());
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
    let founding: Table =
        toml::from_str(founding).map_err(|why| format!("founding.toml: {why}"))?;
    let programs = founded(&founding, "programs");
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
    let views = founded(&founding, "views");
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
    let listed = |items: &[String]| Value::Array(items.iter().cloned().map(Value::from).collect());
    let entries = offers
        .iter()
        .filter(|offer| packed || offer.packed.is_none())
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
    use super::{Needs, offers, written};

    const FOUNDING: &str = "[[programs]]\nid = \"programs\"\ncode = \"programs.wasm\"\nroles = [\"programs\"]\n\n[[programs]]\nid = \"forge\"\ncode = \"forge.wasm\"\nparams = \"forge.params\"\n\n[[views]]\nname = \"lens\"\ncode = \"lens_view.wasm\"\n";
    const CATALOG: &str = "[[programs]]\nid = \"programs\"\ntitle = \"Programs\"\nsummary = \"s\"\n\n[[programs]]\nid = \"forge\"\ntitle = \"Forge\"\nsummary = \"s\"\n\n[[programs]]\nid = \"o/town\"\ntitle = \"Town\"\nsummary = \"s\"\nroles = [\"town\"]\nparams = \"town.params\"\n\n[[programs]]\nid = \"lens\"\nview = \"lens_view\"\ntitle = \"Lens\"\nsummary = \"s\"\n\n[[programs]]\nid = \"o/game\"\npacked = \"lab\"\nroles = [\"game\"]\ntitle = \"Game\"\nsummary = \"s\"\n";

    fn needs() -> Needs {
        Needs::from([("o/town".to_owned(), vec!["forge".to_owned()])])
    }

    fn programs(written: &str) -> Vec<toml::Value> {
        let catalog: toml::Table = toml::from_str(written).unwrap();
        catalog["programs"].as_array().unwrap().clone()
    }

    #[test]
    fn the_shipped_catalog_offers_every_program_and_view_the_founding_founds() {
        let programs = programs(&crate::offered(None).unwrap());
        let harness = programs
            .iter()
            .find(|p| p["id"].as_str() == Some("ducktape-industries/harness"))
            .unwrap();
        assert_eq!(harness["code"].as_str(), Some("harness.wasm"));
        let forge = programs
            .iter()
            .find(|p| p["id"].as_str() == Some("ducktape-industries/forge"))
            .unwrap();
        assert_eq!(forge["params"].as_str(), Some("forge.params"));
    }

    #[test]
    fn the_shipped_founding_founds_the_workspace_tree_in_its_role_for_each_reader_that_needs_it() {
        let programs = programs(&crate::offered(None).unwrap());
        let offer = |id: &str| {
            programs
                .iter()
                .find(|program| program["id"].as_str() == Some(id))
                .unwrap_or_else(|| panic!("the shipped catalog offers no {id}"))
        };
        let tree = offer(hierarchy::PROGRAM);
        assert_eq!(tree["roles"][0].as_str(), Some(hierarchy::ROLE));
        for reader in [
            chat::PROGRAM,
            pages::PROGRAM,
            task::PROGRAM,
            sidebar::PROGRAM,
        ] {
            let needs = offer(reader)["needs"].as_array().unwrap();
            let needs_the_tree = needs
                .iter()
                .any(|need| need.as_str() == Some(hierarchy::PROGRAM));
            assert!(
                needs_the_tree,
                "{reader} reads the workspace tree but does not need it"
            );
        }
    }

    #[test]
    fn the_written_catalog_takes_founding_tomls_roles_and_params_and_its_own_for_the_rest() {
        let programs = programs(&written(CATALOG, FOUNDING, true, &needs()).unwrap());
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
    fn an_offer_packed_outside_is_written_only_when_its_packed_dir_is_given() {
        let programs = programs(&written(CATALOG, FOUNDING, false, &needs()).unwrap());
        assert_eq!(programs.len(), 4);
        assert!(programs.iter().all(|p| p["id"].as_str() != Some("o/game")));
    }

    #[test]
    fn a_bare_offer_the_founding_does_not_found_is_refused() {
        let bare = CATALOG.replace("o/town", "town");
        assert!(
            written(&bare, FOUNDING, true, &needs())
                .unwrap_err()
                .contains("offers town")
        );
    }

    #[test]
    fn a_founded_program_or_view_the_catalog_does_not_offer_or_whose_roles_it_names_is_refused() {
        let unoffered = FOUNDING.replace("\"forge\"", "\"board\"");
        assert!(
            written(CATALOG, &unoffered, true, &needs())
                .unwrap_err()
                .contains("founds board")
        );
        let unlisted = FOUNDING.replace("\"lens\"", "\"explorer\"");
        assert!(
            written(CATALOG, &unlisted, true, &needs())
                .unwrap_err()
                .contains("view explorer")
        );
        let named = CATALOG.replacen(
            "summary = \"s\"\n",
            "summary = \"s\"\nroles = [\"programs\"]\n",
            1,
        );
        assert!(
            written(&named, FOUNDING, true, &needs())
                .unwrap_err()
                .contains("names programs's roles")
        );
        let params = CATALOG.replacen(
            "title = \"Forge\"\n",
            "title = \"Forge\"\nparams = \"f.params\"\n",
            1,
        );
        assert!(
            written(&params, FOUNDING, true, &needs())
                .unwrap_err()
                .contains("params of forge")
        );
    }

    #[test]
    fn a_founding_out_of_the_catalogs_order_is_refused() {
        let reordered = "[[programs]]\nid = \"forge\"\ncode = \"forge.wasm\"\n\n[[programs]]\nid = \"programs\"\ncode = \"programs.wasm\"\nroles = [\"programs\"]\n";
        assert!(
            written(CATALOG, reordered, true, &needs())
                .unwrap_err()
                .contains("founds forge before programs")
        );
    }

    #[test]
    fn a_founding_that_leaves_out_what_a_founded_program_needs_is_refused() {
        let needing = Needs::from([("forge".to_owned(), vec!["o/town".to_owned()])]);
        assert!(
            written(CATALOG, FOUNDING, true, &needing)
                .unwrap_err()
                .contains("founds forge, which needs o/town")
        );
    }

    #[test]
    fn a_need_the_catalog_does_not_offer_is_refused() {
        let unoffered = Needs::from([("forge".to_owned(), vec!["board".to_owned()])]);
        assert!(
            written(CATALOG, FOUNDING, true, &unoffered)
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
}
