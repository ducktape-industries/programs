//! What stands beside a query's reply that is a page of the sdk's (`store::PageResponse`,
//! `store::PageRows`): that it is not all, with the query for what follows ready to send, or that a
//! search found nothing under these words. A page is known by the type its program declares, never by
//! how fields are called: an owner's own page type says itself what an empty one means.
use ::program::schema::Types;
use borsh::BorshSchema;
use borsh::schema::{Definition, Fields};
use borsh_json::{Interface, spelled};
use serde_json::{Map, Value, json};
use store::{PageRequest, PageResponse, PageRows};

use crate::network_list::is_a_search;

const NONE_ON_THIS_PAGE: &str = "this page read a part and found nothing in it, which says nothing of the rest: ask again with next as the page's after, until next is null";
const NOT_ALL: &str = "this is not all of them: what you look for may come after these, so send the query in rest before you say it is not there";
const NO_WORDS_FOUND: &str = "nothing here holds these words as they stand, which does not say it was never written: whoever wrote it may have used others. Ask again with one word alone, with another word for the same thing, and with a name or a word of the question itself";

fn is_a_page(declaration: &str) -> bool {
    let named = |declared: &str| declared.split('<').next().map(str::to_owned);
    [
        PageResponse::<u64>::declaration(),
        PageRows::<u64>::declaration(),
    ]
    .iter()
    .any(|page| named(page) == named(declaration))
}

pub(super) fn a_search_found_nothing(answer: &Value) -> bool {
    answer["note"] == NO_WORDS_FOUND
}

pub(super) fn say_the_rest(interface: &Interface, query: &Value, answer: &mut Value) {
    let Some(page) = page_in(&interface.schema, &interface.reply, &answer["reply"]) else {
        return;
    };
    let is_empty = page["items"].as_array().is_some_and(Vec::is_empty);
    let is_last = page["next"].is_null();
    let is_a_search = asked(query).is_some_and(|(name, _)| is_a_search(&name));
    let note = match (is_last, is_empty) {
        (false, true) => NONE_ON_THIS_PAGE,
        (false, false) => NOT_ALL,
        (true, true) if is_a_search => NO_WORDS_FOUND,
        (true, _) => return,
    };
    let rest = match is_last {
        true => None,
        false => reading_on(interface, query, &page["next"]),
    };
    answer["note"] = json!(note);
    if let Some(rest) = rest {
        answer["rest"] = rest;
    }
}

fn page_in<'v>(schema: &dyn Types, declaration: &str, value: &'v Value) -> Option<&'v Value> {
    if is_a_page(declaration) {
        return value.is_object().then_some(value);
    }
    let within =
        |declaration: &String, value: Option<&'v Value>| page_in(schema, declaration, value?);
    match schema.get_definition(declaration)? {
        Definition::Struct { fields } => match fields {
            Fields::NamedFields(fields) => fields
                .iter()
                .find_map(|(name, declared)| within(declared, value.get(name))),
            Fields::UnnamedFields(fields) => match fields.as_slice() {
                [only] => within(only, Some(value)),
                many => (many.iter().enumerate())
                    .find_map(|(index, declared)| within(declared, value.get(index))),
            },
            Fields::Empty => None,
        },
        Definition::Enum { variants, .. } => {
            variants
                .iter()
                .find_map(|(_, name, declared)| match name.as_str() {
                    "Some" => within(declared, Some(value)),
                    name => within(declared, value.get(spelled(name))),
                })
        }
        _ => None,
    }
}

/// The texts a search looks for, where the fields it is asked with are called what such fields
/// mostly are.
pub(super) fn sought(fields: &Map<String, Value>) -> Vec<&str> {
    let one = (["text", "name", "pattern"].into_iter()).filter_map(|name| fields.get(name));
    let several = (["texts", "patterns"].into_iter())
        .filter_map(|name| fields.get(name)?.as_array())
        .flatten();
    one.chain(several).filter_map(Value::as_str).collect()
}

pub(super) fn asked_with(query: &Value) -> Option<&Map<String, Value>> {
    query.as_object()?.values().next()?.as_object()
}

fn asked(query: &Value) -> Option<(String, Map<String, Value>)> {
    match query {
        Value::String(name) => Some((name.clone(), Map::new())),
        Value::Object(named) => {
            let (name, fields) = named.iter().next()?;
            let fields = fields.as_object().cloned().unwrap_or_default();
            Some((name.clone(), fields))
        }
        _ => None,
    }
}

// The query asked, its page from `next`; none where it takes no page of the sdk's.
fn reading_on(interface: &Interface, query: &Value, next: &Value) -> Option<Value> {
    let (asked, mut fields) = asked(query)?;
    let Definition::Enum { variants, .. } = interface.schema.get_definition(&interface.query)?
    else {
        return None;
    };
    let (_, _, declared) = (variants.iter()).find(|(_, name, _)| spelled(name) == asked)?;
    let Definition::Struct {
        fields: Fields::NamedFields(declared),
    } = interface.schema.get_definition(declared)?
    else {
        return None;
    };
    let (page, _) = (declared.iter()).find(|(_, of)| *of == PageRequest::declaration())?;
    let asked_of_it = fields.get(page).and_then(Value::as_object);
    let mut from_there = asked_of_it.cloned().unwrap_or_default();
    from_there.insert("after".to_owned(), next.clone());
    fields.insert(page.clone(), Value::Object(from_there));
    Some(json!({ asked: fields }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use borsh::BorshSerialize;
    use borsh::schema::BorshSchemaContainer;
    use borsh_json::Schema;
    use std::collections::BTreeMap;

    #[derive(BorshSerialize, BorshSchema)]
    struct Own {
        items: Vec<u64>,
        next: Option<Vec<u8>>,
    }

    #[derive(BorshSerialize, BorshSchema)]
    enum Reply {
        Listed(PageResponse<u64>),
        Within { of: Option<PageRows<u64>>, all: u64 },
        Own(Own),
    }

    #[derive(BorshSerialize, BorshSchema)]
    #[allow(dead_code)]
    enum Query {
        Listed { of: String, list: PageRequest },
        Own { of: String },
        Search { text: String, list: PageRequest },
    }

    fn told(query: Value, reply: Reply) -> Value {
        let mut definitions = BTreeMap::new();
        Reply::add_definitions_recursively(&mut definitions);
        Query::add_definitions_recursively(&mut definitions);
        let container = BorshSchemaContainer::new(Reply::declaration(), definitions);
        let interface = Interface {
            schema: Schema::read(&borsh::to_vec(&container).unwrap()).unwrap(),
            op: Reply::declaration(),
            query: Query::declaration(),
            reply: Reply::declaration(),
            returns: None,
        };
        let bytes = borsh::to_vec(&reply).unwrap();
        let mut answer = json!({ "reply": interface.decode_reply(&bytes).unwrap() });
        say_the_rest(&interface, &query, &mut answer);
        answer
    }

    fn listed(items: Vec<u64>, next: Option<Vec<u8>>) -> PageResponse<u64> {
        PageResponse {
            height: 7,
            items,
            next,
        }
    }

    #[test]
    fn a_page_that_has_more_says_so_with_the_query_for_the_rest() {
        let more = Some(vec![1]);
        let asked = json!({ "listed": { "of": "a" } });
        let rest = json!({ "listed": { "of": "a", "list": { "after": "01" } } });
        let some = told(asked.clone(), Reply::Listed(listed(vec![4], more.clone())));
        assert_eq!((&some["note"], &some["rest"]), (&json!(NOT_ALL), &rest));
        let none = told(asked.clone(), Reply::Listed(listed(vec![], more.clone())));
        assert_eq!(none["note"], NONE_ON_THIS_PAGE);
        assert_eq!(none["rest"], rest);
        let last = told(asked, Reply::Listed(listed(vec![4], None)));
        assert_eq!((&last["note"], &last["rest"]), (&json!(null), &json!(null)));

        let limited = json!({ "listed": { "of": "a", "list": { "after": null, "limit": 2 } } });
        let within = Reply::Within {
            of: Some(listed(vec![4], more.clone()).into()),
            all: 3,
        };
        let rest = &told(limited, within)["rest"];
        assert_eq!(rest["listed"]["list"], json!({ "after": "01", "limit": 2 }));

        let searched = json!({ "search": { "text": "refund" } });
        let nothing = told(searched, Reply::Listed(listed(vec![], None)));
        assert_eq!(nothing["note"], NO_WORDS_FOUND);
        assert_eq!(nothing["rest"], json!(null));

        let unpaged = json!({ "own": { "of": "a" } });
        let told_of = told(
            unpaged.clone(),
            Reply::Listed(listed(vec![4], more.clone())),
        );
        assert_eq!(told_of["note"], NOT_ALL);
        assert_eq!(told_of["rest"], json!(null), "it takes no page");
        let own = Own {
            items: vec![],
            next: more,
        };
        assert_eq!(told(unpaged.clone(), Reply::Own(own))["note"], json!(null));
        let none = Reply::Within { of: None, all: 0 };
        assert_eq!(told(unpaged, none)["note"], json!(null));
        assert!(!is_a_page("PageRequest"));
    }
}
