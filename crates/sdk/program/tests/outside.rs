//! What a placed program reads of a server outside: its answer whole, and no more than a block carries.
use program::abi::role::halo::http::{Head, Method, Opened};
use program::abi::role::halo::{HTTP_NEXT, HTTP_OPEN};
use program::abi::{self, BLOCK_BYTES};
use program::{Awaiting, Ctx, Error, MockHost, Program, QueryCtx, code};

struct Asks;

impl Program for Asks {
    const NAME: &'static str = "asks";
    type Op = Vec<u8>;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

fn head() -> Head {
    Head {
        method: Method::Post,
        target: "https://example.com/".to_owned(),
        headers: Vec::new(),
    }
}

impl Awaiting for Asks {
    async fn execute(ctx: Ctx, wanted: Vec<u8>) -> Result<(), Error> {
        let answer = ctx.http(&head(), b"ask").await?;
        assert_eq!((answer.status, answer.body), (200, wanted));
        Ok(())
    }
}

fn read(wanted: &[u8], sends: impl Fn(usize) -> Option<Vec<u8>>) -> (Result<(), Error>, usize) {
    let mut pieces = 0;
    let (ran, _) = MockHost::default().run_placed::<Asks>(&wanted.to_vec(), |call| {
        Ok(match call.target.as_str() {
            HTTP_OPEN => {
                assert_eq!(call.payload, abi::encode(&(head(), b"ask".to_vec())));
                abi::encode(&Opened {
                    status: 200,
                    headers: Vec::new(),
                    stream: 1,
                })
            }
            HTTP_NEXT => {
                pieces += 1;
                abi::encode(&sends(pieces - 1))
            }
            other => panic!("a request outside asks its halo for no {other}"),
        })
    });
    (ran, pieces)
}

#[test]
fn an_answer_in_pieces_is_read_whole() {
    let sends = |piece: usize| [b"one ", b"two "].get(piece).map(|sent| sent.to_vec());
    let (ran, _) = read(b"one two ", sends);
    ran.unwrap();
}

#[test]
fn a_server_that_sends_without_end_is_read_no_further_than_a_block_carries() {
    const PIECE: usize = 1 << 20;
    let (ran, pieces) = read(b"", |_| Some(vec![0; PIECE]));
    assert_eq!(ran.unwrap_err().code, code::CAPACITY);
    assert_eq!(pieces, BLOCK_BYTES / PIECE + 1);
}
