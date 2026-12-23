//! The form of what an account's devices keep on chain for one another, sealed: an epoch's archive, a
//! shared secret and the account key. A version leads what is written; bytes with no version are the
//! first form, and each form ever written keeps a saved example in the tests.
use crate::Refused;

const MARK: [u8; 4] = *b"\xffmls";
pub const VERSION: u8 = 1;

pub fn write(content: &[u8]) -> Vec<u8> {
    [MARK.as_slice(), &[VERSION], content].concat()
}

pub fn read(kept: &[u8]) -> Result<&[u8], Refused> {
    let Some(versioned) = kept.strip_prefix(&MARK) else {
        return Ok(kept);
    };
    match versioned.split_first() {
        Some((&VERSION, content)) => Ok(content),
        Some((version, _)) => Err(Refused(format!(
            "form {version} was written by a later version of this app: update it to open this"
        ))),
        None => Err(Refused("a form with no version".to_owned())),
    }
}
