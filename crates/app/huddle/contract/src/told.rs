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

pub fn asking_to_join(knocker: &str) -> String {
    format!("{knocker} is asking to join")
}
