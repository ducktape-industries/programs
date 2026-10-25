mod rollback;
use abi::{
    Origin, Outcome,
    role::{self, validators},
};
use commonware_runtime::{Runner as _, deterministic};
use fixture_wasm::{ACCESS, AWAITS, BLOBS, HALO, IDENTITY, VALSET};
use host::{Block, Founding, Genesis, Host, Layer, Limits, Submission, Tip};
fn id(h: u64) -> [u8; 32] {
    let mut id = [0; 32];
    id[..8].copy_from_slice(&h.to_be_bytes());
    id
}
fn entry(name: &str, code: Vec<u8>, params: Vec<u8>, role: Option<&str>) -> Founding {
    Founding {
        program: name.into(),
        code,
        params,
        roles: role.into_iter().map(str::to_owned).collect(),
    }
}
fn main() {
    deterministic::Runner::default().start(|ctx| async move {
        let args: Vec<_> = std::env::args().collect();
        let script = std::fs::read(&args[1]).unwrap();
        let files = std::fs::read(std::env::var("FILES_WASM").unwrap()).unwrap();
        let roster = std::fs::read(std::env::var("PROGRAMS_WASM").unwrap()).unwrap();
        let genesis = Genesis {
            network: b"experiment".to_vec(),
            validators: vec![validators::Member {
                key: b"v1".to_vec(),
                address: Some("v1:1".into()),
                halo: "v1:1".into(),
            }],
            programs: vec![
                entry("programs", roster, vec![], Some(role::PROGRAMS)),
                entry("valset", VALSET.to_vec(), vec![], Some(role::VALIDATORS)),
                entry(
                    "identity",
                    IDENTITY.to_vec(),
                    abi::encode(&vec![
                        (b"signer".to_vec(), 21u64),
                        (b"intruder".to_vec(), 23u64),
                        (b"#runs/script".to_vec(), 21u64),
                    ]),
                    Some(role::IDENTITY),
                ),
                entry("blobs", BLOBS.to_vec(), vec![], Some(role::BLOBS)),
                entry("awaits", AWAITS.to_vec(), vec![], Some(role::AWAITS)),
                entry(
                    "halo",
                    HALO.to_vec(),
                    abi::encode(&abi::role::halo::Genesis { lanes: vec![] }),
                    Some(role::HALO),
                ),
                entry("access", ACCESS.to_vec(), vec![], Some(role::ACCESS)),
                entry("files", files, vec![], None),
                entry("script", script, vec![], None),
            ],
            views: vec![],
            hooks: vec![],
            limits: Limits {
                fuel: Some(1_000_000_000),
                memory_bytes: None,
            },
            epoch_length: 1000,
            time: 0,
            member_cap: 16,
            queries: validators::QueryPolicy::Signed,
        };
        let dir = tempfile::tempdir().unwrap();
        let init = std::time::Instant::now();
        let (mut host, _) = Host::found(ctx, "experiment", dir.path(), id(0), genesis)
            .await
            .unwrap();
        println!("found_elapsed={:?}", init.elapsed());
        for (index, path) in args[2..].iter().enumerate() {
            let height = index as u64 + 1;
            let source = std::fs::read_to_string(path).unwrap();
            let name = std::path::Path::new(path)
                .file_name()
                .unwrap()
                .to_str()
                .unwrap();
            let is_file_batch = matches!(name, "files-hundred.star" | "files-direct.star");
            let is_denied = name == "access-deny-fail.star";
            let is_failure = matches!(
                name,
                "files-fail.star" | "files-fuel-fail.star" | "access-deny-fail.star"
            );
            let before = host
                .query(
                    Layer::Confirmed,
                    height - 1,
                    Origin::System,
                    "files",
                    abi::encode(&files::Query::Head),
                )
                .await
                .unwrap()
                .unwrap();
            let start = std::time::Instant::now();
            let (target, payload) = if name == "access-delegate.star" {
                ("identity", abi::encode(&(b"#runs/script".to_vec(), 23u64)))
            } else if name == "access-guard.star" {
                let mut payload = vec![1u8];
                payload.extend(abi::encode(&(
                    "files".to_owned(),
                    "/shared/a".to_owned(),
                    Some(abi::role::access::Ownership::Owner),
                )));
                ("access", payload)
            } else {
                ("script", abi::encode(&source))
            };
            let submission = Submission {
                signer: if is_denied {
                    b"intruder".to_vec()
                } else {
                    b"signer".to_vec()
                },
                anchor: Tip {
                    height: height - 1,
                    id: id(height - 1),
                },
                salt: None,
                target: target.into(),
                payload,
                client: None,
            };
            let applied = host
                .apply(Block {
                    height,
                    id: id(height),
                    time: height,
                    submissions: vec![submission],
                })
                .await
                .unwrap();
            println!(
                "case={path} elapsed={:?} outcome={:?}",
                start.elapsed(),
                applied.submissions[0].outcome
            );
            let after = host
                .query(
                    Layer::Confirmed,
                    height,
                    Origin::System,
                    "files",
                    abi::encode(&files::Query::Head),
                )
                .await
                .unwrap()
                .unwrap();
            match &applied.submissions[0].outcome {
                Outcome::Applied { .. } => {
                    assert!(!is_failure);
                    let is_empty = matches!(name, "empty.star" | "empty-direct.star");
                    let is_compute = matches!(name, "compute.star" | "compute-direct.star");
                    let is_stateless = is_empty || is_compute;
                    if is_stateless {
                        let Outcome::Applied { output } = &applied.submissions[0].outcome else {
                            unreachable!()
                        };
                        assert_eq!(
                            output,
                            if is_empty {
                                b"None".as_slice()
                            } else {
                                b"4999950000".as_slice()
                            }
                        );
                        assert_eq!(before, after);
                        println!("PASS compute/empty output with unchanged files Head");
                        continue;
                    }
                    for i in 0..if is_file_batch { 100 } else { 1 } {
                        let bytes = host
                            .query(
                                Layer::Confirmed,
                                height,
                                Origin::System,
                                "files",
                                abi::encode(&files::Query::Read {
                                    path: if is_file_batch {
                                        format!("/shared/bench/{i}")
                                    } else {
                                        "/shared/a".into()
                                    },
                                    at: None,
                                    offset: 0,
                                    len: 100,
                                }),
                            )
                            .await
                            .unwrap()
                            .unwrap();
                        let files::Reply::Contents(contents) = abi::decode(&bytes).unwrap() else {
                            panic!("wrong reply")
                        };
                        assert_eq!(
                            contents.bytes,
                            if is_file_batch {
                                format!("updated {i}").into_bytes()
                            } else {
                                b"world".to_vec()
                            }
                        );
                    }
                    println!(
                        "PASS actual files content; head={:?}",
                        abi::decode::<files::Reply>(&after).unwrap()
                    );
                }
                Outcome::Rejected(_) => {
                    assert!(is_failure);
                    rollback::assert_failure(name, &applied.submissions[0]);
                    assert_eq!(before, after);
                    let bytes = host
                        .query(
                            Layer::Confirmed,
                            height,
                            Origin::System,
                            "files",
                            abi::encode(&files::Query::Stat {
                                path: "/shared/rolled-back".into(),
                                at: None,
                            }),
                        )
                        .await
                        .unwrap()
                        .unwrap();
                    let files::Reply::Stat { entry, .. } = abi::decode(&bytes).unwrap() else {
                        panic!("wrong reply")
                    };
                    assert!(entry.is_none());
                    println!("PASS rejected script leaves Head unchanged and created file absent");
                }
            }
        }
    });
}
