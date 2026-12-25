//! What a request to a bucket carries, by AWS's own published examples, where an address leads, how
//! a server's own time and region are found, and what each of its refusals means.
use std::cell::{Cell, RefCell};
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use abi::role::halo::http::Response;
use sha2::{Digest, Sha256};

use crate::server::{Refused, Server};
use crate::signed::{Asked, Key, Scope, answered, headers};
use crate::time::{stamp, told};

const MAY_24_2013: u64 = 1_369_353_600;
const SECRET: &str = "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY";

fn scope(region: &str) -> Scope {
    Scope {
        at: MAY_24_2013,
        region: region.into(),
    }
}

fn get<'a>(host: &'a str, path: &'a str, scope: &'a Scope) -> Asked<'a> {
    Asked {
        method: "GET",
        host,
        scope,
        path,
        digest: Sha256::digest(b"").into(),
        range: None,
    }
}

#[test]
fn a_request_is_signed_as_awss_example_of_a_ranged_read() {
    let key = Key {
        id: "AKIAIOSFODNN7EXAMPLE".into(),
        secret: SECRET.into(),
    };
    let first = scope("us-east-1");
    let asked = Asked {
        range: Some("bytes=0-9"),
        ..get("examplebucket.s3.amazonaws.com", "/test.txt", &first)
    };
    let empty = abi::hex(&asked.digest);
    let published = "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3/aws4_request, SignedHeaders=host;range;x-amz-content-sha256;x-amz-date, Signature=f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41";
    let carried = [
        ("authorization", published),
        ("range", "bytes=0-9"),
        ("x-amz-content-sha256", &empty),
        ("x-amz-date", "20130524T000000Z"),
    ];
    let carried = carried.map(|(name, value)| (name.to_owned(), value.to_owned()));
    assert_eq!(headers(&asked, &key), carried);
}

#[test]
fn a_request_carries_its_signature_time_and_digest() {
    let key = Key {
        id: "AKIAIOSFODNN7EXAMPLE".into(),
        secret: SECRET.into(),
    };
    let first = scope("us-east-1");
    let asked = get(
        "s3.us-east-1.example.com",
        "/attic/duckpond-1/label",
        &first,
    );
    let empty = abi::hex(&asked.digest);
    let signed = "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3/aws4_request, SignedHeaders=host;x-amz-content-sha256;x-amz-date, Signature=bc3bfa32dfd211fb5a09259839512c4c84d01650793156dcd3988155ef38bc91";
    let carried = [
        ("authorization", signed),
        ("x-amz-content-sha256", &empty),
        ("x-amz-date", "20130524T000000Z"),
    ];
    let carried = carried.map(|(name, value)| (name.to_owned(), value.to_owned()));
    assert_eq!(headers(&asked, &key), carried);
}

#[test]
fn a_time_is_stamped_and_read_back_from_a_servers_date() {
    for (at, stamped, date) in [
        (
            MAY_24_2013,
            "20130524T000000Z",
            "Fri, 24 May 2013 00:00:00 GMT",
        ),
        (0, "19700101T000000Z", "Thu, 01 Jan 1970 00:00:00 GMT"),
        (
            951_782_400,
            "20000229T000000Z",
            "Tue, 29 Feb 2000 00:00:00 GMT",
        ),
        (
            1_798_761_599,
            "20261231T235959Z",
            "Thu, 31 Dec 2026 23:59:59 GMT",
        ),
    ] {
        assert_eq!(stamp(at), stamped);
        assert_eq!(told(&[("Date".into(), date.into())]), Some(at));
    }
    assert_eq!(told(&[("date".into(), "soon".into())]), None);
}

#[test]
fn an_address_leads_to_a_host_and_the_region_it_is_signed_for_first() {
    for (address, host, region) in [
        (
            "https://3f1c09.r2.cloudflarestorage.com",
            "3f1c09.r2.cloudflarestorage.com",
            "auto",
        ),
        (
            "https://3f1c09.r2.cloudflarestorage.com/attic",
            "3f1c09.r2.cloudflarestorage.com",
            "auto",
        ),
        (
            "s3.eu-west-1.amazonaws.com/",
            "s3.eu-west-1.amazonaws.com",
            "eu-west-1",
        ),
        ("https://s3.amazonaws.com", "s3.amazonaws.com", "us-east-1"),
        (
            "https://s3.us-west-004.backblazeb2.com",
            "s3.us-west-004.backblazeb2.com",
            "us-west-004",
        ),
        (
            "http://minio.example.com:9000",
            "minio.example.com:9000",
            "us-east-1",
        ),
    ] {
        let server = Server::named(address, "attic").unwrap();
        assert_eq!((server.host.as_str(), server.region()), (host, region));
        assert_eq!(server.path("duckpond-1/label"), "/attic/duckpond-1/label");
    }
    for wrong in [
        "",
        "ftp://files.example.com",
        "https://",
        "https://s3.amazonaws.com/other",
    ] {
        assert!(Server::named(wrong, "attic").is_err(), "{wrong}");
    }
}

fn now<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(done) => done,
        Poll::Pending => panic!("the server here answers at once"),
    }
}

/// A server of `region` whose clock reads `at`: it refuses a request signed for another as S3 does,
/// by its clock first.
fn server(region: &str, at: u64, signed: &Scope) -> Response {
    let named = format!("<Region>{region}</Region>");
    let (status, code, named) = if signed.at != at {
        (403, "RequestTimeTooSkewed", "")
    } else if signed.region != region {
        (400, "AuthorizationHeaderMalformed", named.as_str())
    } else {
        (200, "", "")
    };
    Response {
        status,
        headers: vec![("date".into(), "Thu, 31 Dec 2026 23:59:59 GMT".into())],
        body: format!("<Error><Code>{code}</Code>{named}</Error>").into_bytes(),
    }
}

#[test]
fn a_server_is_asked_again_by_the_clock_and_for_the_region_it_tells_and_then_right_at_once() {
    let at = 1_798_761_599;
    for (address, region) in [
        ("https://s3.home.example.com", "us-east-1"),
        ("https://s3.dualstack.us-west-2.amazonaws.com", "us-west-2"),
        ("http://garage.example.com:3900", "garage"),
    ] {
        let first = Server::named(address, "attic").unwrap();
        let known = RefCell::new(scope(first.region()));
        let asks = Cell::new(0);
        let sent = async |signed: Scope| {
            asks.set(asks.get() + 1);
            Ok::<_, ()>(server(region, at, &signed))
        };
        assert_eq!(now(answered(&known, &sent)).unwrap().status, 200);
        assert_eq!(
            asks.get(),
            3,
            "{address}: as we have it, by its clock, for its region"
        );
        assert_eq!(now(answered(&known, &sent)).unwrap().status, 200);
        assert_eq!(asks.get(), 4, "{address}");
    }
}

#[test]
fn a_server_that_names_another_region_each_time_is_not_asked_for_ever() {
    let known = RefCell::new(scope("us-east-1"));
    let asks = Cell::new(0);
    let sent = async |_: Scope| {
        asks.set(asks.get() + 1);
        let named = ("x-amz-bucket-region".to_owned(), asks.get().to_string());
        Ok::<_, ()>(Response {
            status: 400,
            headers: vec![named],
            body: Vec::new(),
        })
    };
    assert_eq!(now(answered(&known, &sent)).unwrap().status, 400);
    assert_eq!(asks.get(), 3);
}

fn refused(status: u16, headers: &[(&str, &str)], code: &str) -> Option<Refused> {
    let server = Server::named("https://s3.eu-west-1.amazonaws.com", "attic").unwrap();
    let headers = headers.iter();
    let xml = format!("<Error><Code>{code}</Code><Message>No.</Message></Error>");
    server.refused(&Response {
        status,
        headers: headers
            .map(|(name, value)| ((*name).into(), (*value).into()))
            .collect(),
        body: xml.into_bytes(),
    })
}

#[test]
fn a_missing_object_a_large_one_and_a_place_that_fails_are_told_apart() {
    assert_eq!(refused(204, &[], ""), None);
    assert!(matches!(
        refused(404, &[], "NoSuchKey"),
        Some(Refused::NoObject(_))
    ));
    assert!(matches!(
        refused(404, &[], "NoSuchBucket"),
        Some(Refused::Other(_))
    ));
    assert!(matches!(
        refused(400, &[], "EntityTooLarge"),
        Some(Refused::TooLarge(_))
    ));
    let Some(Refused::Other(why)) = refused(503, &[], "SlowDown") else {
        panic!("a server that is busy is no fault of one body");
    };
    assert_eq!(why, "s3.eu-west-1.amazonaws.com answered 503 SlowDown No.");
    let elsewhere = [("x-amz-bucket-region", "us-west-2")];
    let Some(Refused::Other(why)) = refused(301, &elsewhere, "PermanentRedirect") else {
        panic!("a bucket elsewhere is found by none of its bodies");
    };
    assert!(why.contains("us-west-2"), "{why}");
}
