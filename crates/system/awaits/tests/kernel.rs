//! The kernel's entries for this role carry the bytes its own interface carried, so below the
//! kernel activation the host sends them as this program's `Op` and `Query`.
use abi::kernel;
use awaits::{Op, Query, Reply};

#[test]
fn every_kernel_entry_is_the_bytes_of_awaits_own() {
    let calls = || {
        vec![abi::role::awaits::Call {
            ticket: 7,
            target: "egress".to_owned(),
        }]
    };
    let park = kernel::awaits::Ask::Park {
        frame: 2,
        program: "owner/p".to_owned(),
        calls: calls(),
    };
    let op = Op::Park {
        frame: 2,
        program: "owner/p".to_owned(),
        calls: calls(),
    };
    assert_eq!(abi::encode(&park), abi::encode(&op));
    let refused = abi::Refusal::new("unauthorized", "not yours");
    for answer in [Ok(b"pong".to_vec()), Err(refused)] {
        let resolve = kernel::awaits::Ask::Resolve {
            ticket: 7,
            answer: answer.clone(),
        };
        let op = Op::Resolve { ticket: 7, answer };
        assert_eq!(abi::encode(&resolve), abi::encode(&op));
    }
    assert_eq!(
        abi::encode(&kernel::awaits::Ask::Close { frame: 4 }),
        abi::encode(&Op::Close { frame: 4 })
    );
    assert_eq!(
        abi::encode(&kernel::awaits::Read::Ticket { ticket: 5 }),
        abi::encode(&Query::Ticket { ticket: 5 })
    );
    assert_eq!(
        abi::encode(&kernel::awaits::Reply::Ticket(None)),
        abi::encode(&Reply::Ticket(None))
    );
}
