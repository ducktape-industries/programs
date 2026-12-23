//! The app's duck, a whole picture per look. The looks differ in the eyes and the bill alone, so one
//! laid over another changes nothing else.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Look {
    Awake,
    Shut,
}

pub const fn picture(look: Look) -> &'static [u8] {
    match look {
        Look::Awake => include_bytes!("../assets/duck/awake.webp"),
        Look::Shut => include_bytes!("../assets/duck/shut.webp"),
    }
}

/// A head going down: turned clockwise about `neck`, then sunk; lengths are shares of the side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nod {
    pub turns: f32,
    pub neck: [f32; 2],
    pub sinks: f32,
}
