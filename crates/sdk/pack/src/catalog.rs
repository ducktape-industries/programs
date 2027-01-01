//! The catalog a founding offers (`catalog.toml`) and founding.toml, written into the bundle with what
//! each one's code states: what it needs, a role as the offer that fills it, and the roles it fills.
//! What a repository leaves out says why. founding's build script compiles this file, on toml alone.
use std::collections::BTreeMap;

use toml::{Table, Value};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub needs: Vec<String>,
    pub view: Option<String>,
    pub packed: Option<String>,
    pub params: Option<String>,
    pub runs: Option<String>,
    /// Whether its code is here for the networks that run it alone: no founding starts with it.
    pub only_where_it_runs: bool,
}

/// What a program's code states that a bundle is written with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Said {
    /// What it runs beside: the programs it needs and those it split off.
    pub programs: Vec<String>,
    pub roles: Vec<String>,
    pub fills: Vec<String>,
}

impl Offer {
    pub fn code(&self) -> String {
        format!("{}.wasm", self.module())
    }

    pub fn module(&self) -> &str {
        self.view.as_deref().unwrap_or_else(|| self.program())
    }

    /// The crate whose code it runs: the one its id names, or `runs`, for a code that several offers run,
    /// each under a name of its own.
    pub fn program(&self) -> &str {
        let named = || crate_of(&self.id);
        self.runs.as_deref().unwrap_or_else(named)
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
        offers.into_iter().any(|offer| offer.program() == name)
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
    // Only a founding gives a name with no owner, so the networks that run one were founded with it. Where
    // they follow no other network this pack alone has its new code, and every app that calls it waits for
    // that code.
    let bare = left_out.iter().filter(|left| !left.id.contains('/'));
    let bare = bare.map(|left| {
        let id = &left.id;
        format!("{id} is left out, though networks were founded with it: offer it with only_where_it_runs")
    });
    Ok(wrong.chain(unknown).chain(bare).collect())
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
            let only_where_it_runs = program.get("only_where_it_runs").and_then(Value::as_bool);
            let id = text("id")?;
            if only_where_it_runs == Some(true) && id.contains('/') {
                return Err(format!(
                    "catalog.toml: only_where_it_runs is for a name only a founding gives, and {id} has an owner"
                ));
            }
            if program.contains_key("roles") {
                return Err(names_roles("catalog.toml", &id));
            }
            Ok(Offer {
                title: text("title")?,
                summary: text("summary")?,
                needs: strings(program, "needs", &id)?,
                view: optional("view"),
                packed: optional("packed"),
                params: optional("params"),
                runs: optional("runs"),
                only_where_it_runs: only_where_it_runs.unwrap_or_default(),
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

fn names_roles(file: &str, id: &str) -> String {
    format!(
        "{file} names the roles {id} fills, which its code states (Program::FILLS and Program::CROSSPOND)"
    )
}

fn said_by<'a>(said: &'a [(String, Said)], id: &str) -> Option<&'a Said> {
    let its_own = said.iter().find(|(program, _)| program == id);
    its_own.map(|(_, said)| said)
}

pub(crate) fn fills<'a>(said: &'a [(String, Said)], id: &str) -> &'a [String] {
    let its_own = said_by(said, id);
    its_own
        .map(|said| said.fills.as_slice())
        .unwrap_or_default()
}

fn ids_it_needs(
    offer: &Offer,
    offers: &[Offer],
    founded: &[&Table],
    said: &[(String, Said)],
) -> Result<Vec<String>, String> {
    let Some(needs) = said_by(said, &offer.id) else {
        return Ok(Vec::new());
    };
    let founds = founded
        .iter()
        .filter_map(|program| program.get("id")?.as_str());
    let offered = offers.iter().map(|other| other.id.as_str());
    let founded_first: Vec<&str> = founds.chain(offered).collect();
    let mut ids = needs.programs.clone();
    for role in &needs.roles {
        let mut fillers = founded_first.iter();
        let filled_by = fillers
            .find(|id| fills(said, id).contains(role))
            .ok_or_else(|| {
                format!(
                    "{} needs the role {role}, which nothing catalog.toml offers fills",
                    offer.id
                )
            })?;
        let is_listed = ids.iter().any(|id| id == filled_by);
        if !is_listed {
            ids.push((*filled_by).to_owned());
        }
    }
    Ok(ids)
}

fn listed(items: &[String]) -> Value {
    Value::Array(items.iter().cloned().map(Value::from).collect())
}

pub fn founded_in_roles(
    file: &str,
    founding: &str,
    said: &[(String, Said)],
) -> Result<String, String> {
    let table: Table = toml::from_str(founding).map_err(|why| format!("{file}: {why}"))?;
    let programs = founded(&table, "programs");
    let id = |program: &Table| {
        let id = program.get("id").and_then(Value::as_str);
        id.unwrap_or_default().to_owned()
    };
    if let Some(program) = programs
        .iter()
        .find(|program| program.contains_key("roles"))
    {
        return Err(names_roles(file, &id(program)));
    }
    let ids: Vec<String> = programs.into_iter().map(id).collect();
    let mut given: BTreeMap<&str, &str> = BTreeMap::new();
    for id in &ids {
        for role in fills(said, id) {
            if let Some(other) = given.insert(role, id) {
                return Err(format!(
                    "{file} founds {other} and {id}, which both fill the role {role}"
                ));
            }
        }
    }
    let mut founded = ids.iter();
    let mut written = String::new();
    for line in founding.lines() {
        written.push_str(line);
        written.push('\n');
        if line.trim() != "[[programs]]" {
            continue;
        }
        let roles = founded.next().map(|id| fills(said, id));
        let roles = roles.unwrap_or_default();
        if !roles.is_empty() {
            written.push_str(&format!("roles = {}\n", listed(roles)));
        }
    }
    match founded.next() {
        Some(id) => Err(format!(
            "{file} founds {id} in no [[programs]] of its own, where its roles are written"
        )),
        None => Ok(written),
    }
}

// `held` says whether an offer's packed code is there. `whole` asks for every offer; without it, one
// packed outside its repository (`packed`) may be left out, unless founding.toml founds it.
pub fn written(
    catalog: &str,
    founding: &str,
    whole: bool,
    held: impl Fn(&Offer) -> bool,
    said: &[(String, Said)],
) -> Result<String, String> {
    let founding: Table =
        toml::from_str(founding).map_err(|why| format!("founding.toml: {why}"))?;
    let programs = founded(&founding, "programs");
    let mut offers = offers(catalog)?;
    let needed = offers
        .iter()
        .map(|offer| ids_it_needs(offer, &offers, &programs, said));
    let needed = needed.collect::<Result<Vec<_>, String>>()?;
    for (offer, needed) in offers.iter_mut().zip(needed) {
        offer.needs.extend(needed);
    }
    for offer in &offers {
        let offered = |id: &String| {
            let mut others = offers.iter();
            others.any(|other| other.id == *id && !other.only_where_it_runs)
        };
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
        let mut programs = offers.iter().filter(|offer| offer.view.is_none());
        programs.any(|offer| offer.id == id && !offer.only_where_it_runs)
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
        .filter(|offer| !offer.only_where_it_runs)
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
            entry.insert("roles".to_owned(), listed(fills(said, &offer.id)));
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
    use super::{Offer, Said, founded_in_roles, left_out, offers, unanswered, written};

    const FOUNDING: &str = "[[programs]]\nid = \"programs\"\ncode = \"programs.wasm\"\n\n[[programs]]\nid = \"forge\"\ncode = \"forge.wasm\"\nparams = \"forge.params\"\n\n[[blobs]]\nname = \"lens\"\ncode = \"lens_view.wasm\"\n";
    const CATALOG: &str = "[[programs]]\nid = \"programs\"\ntitle = \"Programs\"\nsummary = \"s\"\n\n[[programs]]\nid = \"forge\"\ntitle = \"Forge\"\nsummary = \"s\"\n\n[[programs]]\nid = \"o/town\"\ntitle = \"Town\"\nsummary = \"s\"\nparams = \"town.params\"\n\n[[programs]]\nid = \"lens\"\nview = \"lens_view\"\ntitle = \"Lens\"\nsummary = \"s\"\n\n[[programs]]\nid = \"o/game\"\npacked = \"lab\"\ntitle = \"Game\"\nsummary = \"s\"\n";

    fn stated() -> Vec<(String, Said)> {
        needing("o/town", "forge")
    }

    fn needing(whose: &str, needed: &str) -> Vec<(String, Said)> {
        let mut stated = filling();
        let (_, whose) = stated.iter_mut().find(|(id, _)| id == whose).unwrap();
        whose.programs = vec![needed.to_owned()];
        stated
    }

    fn filling() -> Vec<(String, Said)> {
        let fills = |id: &str, role: &str| {
            let stated = Said {
                fills: vec![role.to_owned()],
                ..Said::default()
            };
            (id.to_owned(), stated)
        };
        vec![
            fills("programs", "programs"),
            ("forge".to_owned(), Said::default()),
            fills("o/town", "town"),
            fills("o/game", "game"),
        ]
    }

    #[test]
    fn a_role_needed_is_written_as_the_offer_that_fills_it_founded_or_not() {
        let states = |role: &str| {
            let mut stated = filling();
            stated[3].1.roles = vec![role.to_owned()];
            stated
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
    fn the_written_catalog_takes_roles_from_code_and_params_from_whichever_file_founds_it() {
        let programs = programs(&written(CATALOG, FOUNDING, true, all, &stated()).unwrap());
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
    fn a_founding_is_written_with_the_roles_each_programs_code_fills_and_every_line_it_had() {
        let noted = format!("# yours to fill\nnetwork = \"\"\n\n{FOUNDING}");
        let founded = founded_in_roles("founding.toml", &noted, &filling()).unwrap();
        let without = founded.replacen("roles = [\"programs\"]\n", "", 1);
        assert_eq!(without, noted);
        let programs = programs(&founded);
        assert_eq!(programs[0]["roles"][0].as_str(), Some("programs"));
        assert!(programs[1].get("roles").is_none());
    }

    #[test]
    fn a_founding_that_says_who_fills_a_role_itself_or_gives_one_twice_is_refused() {
        let refused = |founding: &str, stated: &[(String, Said)]| {
            founded_in_roles("founding.toml", founding, stated).unwrap_err()
        };
        let line = "code = \"forge.wasm\"\n";
        let named = FOUNDING.replace(line, &format!("{line}roles = [\"forge\"]\n"));
        let why = refused(&named, &filling());
        assert!(why.contains("the roles forge fills"), "{why}");
        let mut twice = filling();
        twice[1].1.fills = vec!["programs".to_owned()];
        let why = refused(FOUNDING, &twice);
        assert!(why.contains("programs and forge, which both fill"), "{why}");
        let inline = "programs = [{ id = \"programs\" }]\n";
        let why = refused(inline, &filling());
        assert!(why.contains("in no [[programs]] of its own"), "{why}");
    }

    #[test]
    fn an_offer_packed_outside_is_left_out_only_where_the_whole_catalog_is_not_asked() {
        let here = |offer: &Offer| offer.packed.is_none();
        let programs = programs(&written(CATALOG, FOUNDING, false, here, &stated()).unwrap());
        assert_eq!(programs.len(), 4);
        assert!(programs.iter().all(|p| p["id"].as_str() != Some("o/game")));
        let whole = written(CATALOG, FOUNDING, true, here, &stated());
        let refused = whole.unwrap_err();
        assert!(refused.contains("o/game is offered"), "{refused}");
    }

    #[test]
    fn a_code_offered_under_several_names_is_one_file_and_answers_for_its_crate() {
        let named = |id: &str| {
            format!(
                "\n[[programs]]\nid = \"{id}\"\nruns = \"hosted\"\ntitle = \"T\"\nsummary = \"s\"\n"
            )
        };
        let catalog = format!("{CATALOG}{}{}", named("o/one"), named("o/two"));
        let programs = programs(&written(&catalog, FOUNDING, true, all, &stated()).unwrap());
        let ids: Vec<_> = programs[5..].iter().map(|p| p["id"].as_str()).collect();
        assert_eq!(ids, [Some("o/one"), Some("o/two")]);
        assert!(
            programs[5..]
                .iter()
                .all(|p| p["code"].as_str() == Some("hosted.wasm"))
        );
        assert!(programs[5].get("runs").is_none());
        let built = ["programs", "forge", "town", "game", "hosted"];
        assert_eq!(unanswered(&catalog, built.into_iter()).unwrap(), [""; 0]);
    }

    #[test]
    fn a_bare_offer_the_founding_does_not_found_is_refused() {
        let bare = CATALOG.replace("o/town", "town");
        assert!(
            written(&bare, FOUNDING, true, all, &stated())
                .unwrap_err()
                .contains("offers town")
        );
    }

    #[test]
    fn a_code_kept_for_the_networks_that_run_it_is_written_and_is_neither_founded_nor_needed() {
        let bare = CATALOG.replace("o/town", "town");
        let kept = bare.replace(
            "title = \"Town\"\n",
            "title = \"Town\"\nonly_where_it_runs = true\n",
        );
        let programs = programs(&written(&kept, FOUNDING, true, all, &filling()).unwrap());
        assert_eq!(programs[2]["id"].as_str(), Some("town"));
        assert_eq!(programs[2]["code"].as_str(), Some("town.wasm"));
        let founding = FOUNDING.replace("\"forge\"", "\"town\"");
        let refused = written(&kept, &founding, true, all, &filling()).unwrap_err();
        assert!(refused.contains("founds town"), "{refused}");
        let refused = written(&kept, FOUNDING, true, all, &needing("forge", "town"));
        let refused = refused.unwrap_err();
        assert!(refused.contains("forge needs town"), "{refused}");
        let owned = kept.replace("\"town\"", "\"o/town\"");
        let refused = offers(&owned).unwrap_err();
        assert!(refused.contains("o/town has an owner"), "{refused}");
    }

    #[test]
    fn a_founded_program_or_view_the_catalog_does_not_offer_or_whose_roles_it_names_is_refused() {
        let unoffered = FOUNDING.replace("\"forge\"", "\"board\"");
        assert!(
            written(CATALOG, &unoffered, true, all, &stated())
                .unwrap_err()
                .contains("founds board")
        );
        let unlisted = FOUNDING.replace("\"lens\"", "\"events\"");
        assert!(
            written(CATALOG, &unlisted, true, all, &stated())
                .unwrap_err()
                .contains("view events")
        );
        let named = CATALOG.replacen(
            "summary = \"s\"\n",
            "summary = \"s\"\nroles = [\"programs\"]\n",
            1,
        );
        assert!(
            offers(&named)
                .unwrap_err()
                .contains("the roles programs fills")
        );
        let params = CATALOG.replacen(
            "title = \"Forge\"\n",
            "title = \"Forge\"\nparams = \"f.params\"\n",
            1,
        );
        assert!(
            written(&params, FOUNDING, true, all, &stated())
                .unwrap_err()
                .contains("params of forge")
        );
    }

    #[test]
    fn a_founding_out_of_the_catalogs_order_is_refused() {
        let reordered = "[[programs]]\nid = \"forge\"\ncode = \"forge.wasm\"\n\n[[programs]]\nid = \"programs\"\ncode = \"programs.wasm\"\n";
        assert!(
            written(CATALOG, reordered, true, all, &stated())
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
        let refused = written(CATALOG, FOUNDING, false, but_forge, &stated()).unwrap_err();
        assert!(refused.contains("holds its forge.wasm"), "{refused}");
        let game = "[[programs]]\nid = \"o/game\"\ncode = \"game.wasm\"\n";
        let outside = format!("{FOUNDING}\n{game}");
        written(CATALOG, &outside, true, all, &stated()).unwrap();
        let here = |offer: &Offer| offer.packed.is_none();
        let refused = written(CATALOG, &outside, false, here, &stated()).unwrap_err();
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
        let bare = left.replace("o/speech", "speech");
        let refused =
            unanswered(&bare, ["programs", "forge", "town", "speech"].into_iter()).unwrap();
        assert_eq!(refused.len(), 1, "{refused:?}");
        assert!(refused[0].contains("only_where_it_runs"), "{refused:?}");
        let silent = left.replace("\"its params\"", "\"\"");
        assert!(left_out(&silent).unwrap_err().contains("has no why"));
    }
}
