pub const ASK: &str = "ask";
pub const RING: &str = "ring";
pub const KNOCK: &str = "knock";
pub const LET_IN: &str = "in";

pub fn calling(caller: &str) -> String {
    format!("{caller} is calling")
}

/// How many are asked into a call, when it is more than two.
pub fn huddle_with(people: usize) -> String {
    match people {
        0..=2 => String::new(),
        people => format!("Huddle with {people} people"),
    }
}

/// What a ring says under who calls: the thing the call is held at, and how many are asked in when it is
/// more than two.
pub fn rung_about(thing: Option<&str>, people: usize) -> String {
    let with = huddle_with(people);
    let said = thing.into_iter().chain([with.as_str()]);
    let said: Vec<&str> = said.filter(|words| !words.is_empty()).collect();
    said.join(" \u{b7} ")
}

pub fn asking_to_join(knocker: &str) -> String {
    format!("{knocker} is asking to join")
}
