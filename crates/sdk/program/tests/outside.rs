//! What a placed program reads of a server outside: its answer whole, and no more than a block carries, and
//! of a request sent for a row no more once the row is gone, where its halo knows of that.
use program::abi::role::halo::http::{Head, Method, Opened, While};
use program::abi::role::halo::{HTTP_NEXT, HTTP_OPEN, HTTP_WHILE};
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

struct AsksForARow;

impl Program for AsksForARow {
    const NAME: &'static str = "asks-for-a-row";
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

fn row() -> While {
    While {
        program: "orders".into(),
        under: b"open/".to_vec(),
        key: b"open/7".to_vec(),
    }
}

impl Awaiting for AsksForARow {
    async fn execute(ctx: Ctx, (): ()) -> Result<(), Error> {
        let opened = ctx.http_open_while(&row(), &head(), b"ask").await?;
        assert_eq!(opened.stream, 1);
        Ok(())
    }
}

fn sent_for_a_row(halo: impl Fn(&str) -> Result<(), Error>) -> (Result<(), Error>, Vec<String>) {
    let (ran, calls) = MockHost::default().run_placed::<AsksForARow>(&(), |call| {
        let sent = match call.target.as_str() {
            HTTP_WHILE => abi::encode(&(row(), head(), b"ask".to_vec())),
            _ => abi::encode(&(head(), b"ask".to_vec())),
        };
        assert_eq!(call.payload, sent);
        halo(&call.target).map(|()| {
            abi::encode(&Opened {
                status: 200,
                headers: Vec::new(),
                stream: 1,
            })
        })
    });
    let asked = calls.iter().map(|call| call.target.to_string());
    (ran, asked.collect())
}

#[test]
fn a_request_for_a_row_names_the_row_and_goes_without_it_through_a_halo_from_before() {
    let (ran, asked) = sent_for_a_row(|_| Ok(()));
    ran.unwrap();
    assert_eq!(asked, [HTTP_WHILE]);

    let (ran, asked) = sent_for_a_row(|target| match target {
        HTTP_WHILE => Err(Error::new(code::UNSUPPORTED, "a halo serves no http.while")),
        _ => Ok(()),
    });
    ran.unwrap();
    assert_eq!(asked, [HTTP_WHILE, HTTP_OPEN]);
}

#[test]
fn a_request_whose_row_is_gone_is_refused_and_never_sent_again_without_it() {
    let (ran, asked) = sent_for_a_row(|_| Err(Error::new(code::STALE, "the row is gone")));
    assert_eq!(ran.unwrap_err().code, code::STALE);
    assert_eq!(asked, [HTTP_WHILE]);
}
