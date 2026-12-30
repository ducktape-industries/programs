//! The `profile` program: a network's own profile, named entries each a text or a blob it holds,
//! written by the owners group the validators' vote names. Every ducktape network answers it the
//! same way, and its shapes only ever grow (README.md).
mod by_trait;
mod linked;
mod program;
mod rules;
mod sentences;
mod state;
#[cfg(test)]
mod tests;
mod words;

pub use by_trait::describe_by_trait;
pub use profile_contract::*;
pub use program::Profile;

pub const ROLE: &str = profile_trait::NAME;
pub const OWNED: [&str; 1] = [<state::Say as store::Kind>::KIND];
pub(crate) const LOGO: &str = "logo";

pub fn kinds() -> [(&'static str, Kind); 5] {
    [
        (
            LOGO,
            Kind::Blob {
                media: "image/".to_owned(),
            },
        ),
        ("bio", Kind::Text),
        ("reports", Kind::Text),
        (LINKS, Kind::Text),
        (PUBLISHER, Kind::Text),
    ]
}

pub fn kind_of(name: &str) -> Option<Kind> {
    kinds()
        .into_iter()
        .find(|(taken, _)| *taken == name)
        .map(|(_, kind)| kind)
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::field;
    let (title, fields) = match op {
        Op::Set { name, value } if name == PUBLISHER => (
            "Say where people here get Ducktape".to_owned(),
            got_from(value),
        ),
        Op::Clear { name } if name == PUBLISHER => (
            format!("Have people here get Ducktape from {UNLESS_NAMED}"),
            vec![],
        ),
        Op::Set { name, value } => (
            format!("Set the network's {name}"),
            vec![field("value", shown(value))],
        ),
        Op::Clear { name } => (format!("Clear the network's {name}"), vec![]),
        Op::Exchange { .. } => ("Exchange with linked networks".to_owned(), vec![]),
        Op::Answered { link, .. } => (
            format!("What link {link} answered to this network's logo"),
            vec![],
        ),
        Op::Carried { link, .. } => (format!("Bytes of link {link}'s logo"), vec![]),
        Op::Linked { link: Some(link) } => (
            format!("Exchange logos with link {link}, whose other end is known"),
            vec![],
        ),
        Op::Linked { link: None } => (
            "Exchange logos with every linked network".to_owned(),
            vec![],
        ),
        Op::Say { language, lines } => (
            format!("What the network's screens say in {language}"),
            lines.iter().map(worded).collect(),
        ),
    };
    describe::Description { title, fields }
}

fn got_from(site: &Value) -> Vec<describe::Field> {
    let named = describe::field("site", shown(site));
    let Value::Text(site) = site else {
        return vec![named];
    };
    let script = describe::Value::text(format!("the script at {site}/join"));
    let runs = describe::field("what a computer added here runs", script);
    vec![named, runs]
}

fn worded(wording: &Wording) -> describe::Field {
    let Wording {
        name,
        english,
        line,
        ..
    } = wording;
    let says = match line.is_empty() {
        true => format!("{english}, as the screen itself says it"),
        false => format!("{english} → {line}"),
    };
    describe::field(name, describe::Value::text(says))
}

fn shown(value: &Value) -> describe::Value {
    match value {
        Value::Text(text) => describe::Value::text(text.clone()),
        Value::Blob { media, .. } => describe::Value::text(media.clone()),
    }
}

#[test]
fn names_are_only_added_never_renamed_retyped_or_removed() {
    assert_eq!(
        kinds(),
        [
            (
                "logo",
                Kind::Blob {
                    media: "image/".to_owned()
                }
            ),
            ("bio", Kind::Text),
            ("reports", Kind::Text),
            ("links", Kind::Text),
            ("publisher", Kind::Text),
        ]
    );
}
