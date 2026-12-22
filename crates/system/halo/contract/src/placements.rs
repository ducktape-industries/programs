use crate::PLACED_FOR;

pub fn slots_key(program: &str) -> Vec<u8> {
    PLACED_FOR.key(&program.to_owned())
}
