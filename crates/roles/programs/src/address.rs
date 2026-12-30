//! Where whoever fills the role announces what becomes of a name, and what is about no single one.

const NAMED: &str = "program";

/// A name's address below the program's own: each part of the name is a segment.
pub fn address_of(programs: &str, name: &str) -> Option<String> {
    let tail: Vec<&str> = std::iter::once(NAMED).chain(name.split('/')).collect();
    ducklink::path(programs, &tail)
}

/// The program's own address, for what is about no single name.
pub fn own_address(programs: &str) -> Option<String> {
    ducklink::path(programs, &[])
}

/// The name an address of [`address_of`] is of.
pub fn name_at(address: &str) -> Option<String> {
    let (_, tail) = ducklink::parts(address)?;
    name_in(&tail)
}

pub fn name_in(path: &[String]) -> Option<String> {
    match path {
        [named, name @ ..] if named == NAMED && !name.is_empty() => Some(name.join("/")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_read_back_from_its_address_alone() {
        for name in ["notes", "ducktape-industries/rank"] {
            for programs in ["programs", "acme/roster"] {
                let address = address_of(programs, name).unwrap();
                assert_eq!(ducklink::program_of(&address).as_deref(), Some(programs));
                assert_eq!(name_at(&address).as_deref(), Some(name));
            }
        }
        assert_eq!(address_of("programs", "acme//notes"), None);
        for elsewhere in ["programs", "programs/program", "programs/other/notes"] {
            assert_eq!(name_at(elsewhere), None);
        }
    }
}
