//! Whether a program answers what a role is asked (`crates/roles`): each op and query of the role at its
//! own tag, read as it is written, and each query answered by the reply the role says. A feature of the
//! role is there whole, or the program says that it leaves it out. What answers a role calls it not: an
//! update would then wait for what it brings itself. Where computers keep what is read through the role, the
//! program says its rows (`crates/traits/followed`).
use std::collections::{BTreeMap, BTreeSet};

use abi::role;
use borsh::BorshSchema;
use borsh::schema::{BorshSchemaContainer, Definition};
use program::answers::{Routes, read, routes};
use program::schema::{Callee, diff, roots};
use program::{Feature, Interface, LeftOut, Program, features, followed};

/// The last tag a role asks or answers at: a program's own ops, queries and replies come after it.
const LAST: i64 = 127;

/// The roles whose answers code on a computer keeps, or that such an answer is read through. What fills one says
/// of each answer which rows it was read from, or no computer can keep any answer that passes through it.
const KEPT_ON_COMPUTERS: [&str; 6] = [
    role::ACCESS,
    role::HALO,
    role::IDENTITY,
    role::OWNERSHIP,
    role::PROGRAMS,
    role::VALIDATORS,
];

/// Holds the program `P` to the role `R`: `answers::<notifications_role::Contract, Notices>()`.
#[track_caller]
pub fn answers<R: Interface, P: Program>()
where
    R::Op: BorshSchema,
    R::Query: BorshSchema,
    R::Reply: BorshSchema,
    P::Op: BorshSchema,
    P::Query: BorshSchema,
    P::Reply: BorshSchema,
{
    let told = unanswered::<R, P>();
    let told = told.join("\n");
    assert!(
        told.is_empty(),
        "{} does not answer what the role {} is asked:\n{told}",
        <P as Program>::NAME,
        R::NAME
    );
}

/// Each request of the role `R` that `P` reads or answers otherwise, and how, but for those of a feature
/// in its `LEAVES_OUT`.
pub fn unanswered<R: Interface, P: Program>() -> Vec<String>
where
    R::Op: BorshSchema,
    R::Query: BorshSchema,
    R::Reply: BorshSchema,
    P::Op: BorshSchema,
    P::Query: BorshSchema,
    P::Reply: BorshSchema,
{
    let asked = program::schema::contract::<R>();
    let runs = program::schema::interface::<P>();
    let said = |section| read(section).expect("an interface's own routes read");
    let (says, answers) = (said(R::ROUTES), said(routes::<P>()));
    let less = features::less(&asked, &runs);
    let met = diff::met(&less, &runs, &answers).expect("both speak in enums of one tag width");
    let role = roots(&asked).expect("an interface names an op, a query and a reply");
    let own = roots(&runs).expect("a program names an op, a query and a reply");
    let queries = variants(&asked, role.query);
    let mut requests = requested("op", variants(&asked, role.op), variants(&runs, own.op));
    requests.extend(requested("query", queries, variants(&runs, own.query)));
    let met = met.into_iter();
    let met = met.map(|(request, difference)| format!("{request}: {difference}"));
    let mut told: Vec<String> = met.collect();
    let is_named = R::ROLE.is_some_and(|role| R::NAME.strip_suffix("-role") == Some(role));
    if !(R::BY_ROLE & is_named) {
        told.push(format!(
            "{}: a role's own crate is named after the role, with -role behind it, and says BY_ROLE",
            R::NAME
        ));
    }
    let is_the_role =
        |callee: &Callee| matches!(callee, Callee::Role(role) if R::ROLE == Some(role.as_str()));
    let calls = P::calls().unwrap_or_default();
    if calls.iter().any(|(callee, _)| is_the_role(callee)) {
        told.push(format!(
            "{}: the program links this crate for what it answers and says that it calls it: name the role in the ROLE of its own contract, or in FILLS",
            R::NAME
        ));
    }
    let says_its_rows = P::IMPLEMENTS.is_some_and(|implements| {
        let mut traits = implements.traits.iter();
        traits.any(|(name, _)| *name == followed::NAME)
    });
    let is_kept = R::ROLE.is_some_and(|role| KEPT_ON_COMPUTERS.contains(&role));
    if is_kept && !says_its_rows {
        told.push(format!(
            "{}: computers keep answers read through this role, so what fills it implements the trait {}",
            R::NAME,
            followed::NAME
        ));
    }
    let left_out = P::LEAVES_OUT.iter();
    let left_out = left_out.filter(|left_out| R::ROLE == Some(left_out.role));
    let left_out: BTreeSet<&str> = left_out.map(|left_out| left_out.feature.name).collect();
    for feature in R::OPTIONAL {
        let is_left_out = left_out.contains(feature.name);
        told.extend(of_feature(feature, is_left_out, &requests));
    }
    let mut once = BTreeSet::new();
    let of_any = R::OPTIONAL.iter().flat_map(|feature| feature.asked);
    let twice = of_any.filter(|request| !once.insert(**request));
    told.extend(twice.map(|request| format!("{request}: in more than one feature")));
    let every = [
        variants(&asked, role.op),
        queries,
        variants(&asked, role.reply),
    ];
    let late = every.iter().flat_map(|variants| variants.iter());
    let late = late.filter(|(tag, ..)| *tag > LAST);
    told.extend(late.map(|(tag, name, _)| {
        format!("{name}: a role speaks at tags up to {LAST}, and this one is {tag}")
    }));
    let otherwise = queries
        .iter()
        .filter_map(|(_, query, _)| answered_otherwise(query, &says, &answers));
    told.extend(otherwise);
    told
}

/// Whether a program has a feature of the role it fills.
pub(crate) fn has<R: Interface, P: Program>(feature: &str) -> bool {
    let is_it = |left_out: &LeftOut| {
        let is_so_named = left_out.feature.name == feature;
        is_so_named & (R::ROLE == Some(left_out.role))
    };
    !P::LEAVES_OUT.iter().any(is_it)
}

/// Each request of a role by its name, and whether the program has anything at its tag.
fn requested(
    side: &str,
    role: &[(i64, String, String)],
    own: &[(i64, String, String)],
) -> BTreeMap<String, bool> {
    let requests = role.iter().map(|(tag, name, _)| {
        let is_there = own.iter().any(|(has, ..)| has == tag);
        (format!("{side} {name}"), is_there)
    });
    requests.collect()
}

/// How a feature is named otherwise than the role asks, or is there otherwise than the program says.
fn of_feature(
    feature: &Feature,
    is_left_out: bool,
    requests: &BTreeMap<String, bool>,
) -> Vec<String> {
    let name = feature.name;
    let asked = feature.asked.iter().copied();
    let unasked = asked.clone().filter(|asked| !requests.contains_key(*asked));
    let mut told: Vec<String> = unasked
        .map(|asked| format!("{asked}: in the feature {name}, and the role asks no such thing"))
        .collect();
    let there: Vec<&str> = asked
        .filter(|asked| requests.get(*asked) == Some(&true))
        .collect();
    match (is_left_out, there.is_empty()) {
        (true, false) => told.push(format!(
            "{name}: in LEAVES_OUT, and the program has something at the tag of {}",
            there.join(", ")
        )),
        (false, true) => told.push(format!(
            "{name}: the program has nothing of this feature, and does not say so in LEAVES_OUT"
        )),
        _ => {}
    }
    told
}

fn variants<'s>(schema: &'s BorshSchemaContainer, of: &str) -> &'s [(i64, String, String)] {
    match schema.get_definition(of) {
        Some(Definition::Enum { variants, .. }) => variants,
        _ => &[],
    }
}

fn answered_otherwise(query: &str, says: &Routes, answers: &Routes) -> Option<String> {
    let Some(replies) = says.get(query) else {
        return Some(format!(
            "query {query}: the role does not say what answers it, in its Interface's ROUTES"
        ));
    };
    let others = answers.get(query)?.difference(replies);
    let others: Vec<&str> = others.map(String::as_str).collect();
    (!others.is_empty()).then(|| format!("query {query}: answered by {}", others.join(", ")))
}
