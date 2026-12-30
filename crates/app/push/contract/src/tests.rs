//! What the relay reads of a batch, and what an installed app reads of its enrollment.
use super::*;

#[test]
fn the_signed_header_reads_back_from_its_http_header_and_nothing_else_does() {
    let signed = Signed {
        header: Header {
            path: Path::Local {
                network: b"net".to_vec(),
            },
            destination: [1; 32],
            sequence: 4,
            bytes: 9,
            digest: [2; 32],
        },
        signature: vec![3; 64],
    };
    assert_eq!(read_header(&header_value(&signed)), Some(signed));
    assert_eq!(read_header("not base64!"), None);
    assert_eq!(read_header("AAAA"), None);
}

#[test]
fn an_installed_app_reads_its_registration_in_the_bytes_it_was_built_for() {
    let row = Registration {
        generation: 7,
        sender: [1; 32],
        order: 2,
        sealed: vec![9],
    };
    let answered = abi::encode(&Reply::Registration(Some(row)));
    let as_installed = [vec![3, 1], abi::encode(&(7u64, [1u8; 32], 2u64, vec![9u8]))];
    assert_eq!(answered, as_installed.concat());
}
