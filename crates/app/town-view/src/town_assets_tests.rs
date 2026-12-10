use super::Role;
use super::*;
use std::collections::BTreeMap;
use view::prelude::*;
use view::testing::{FakeHost, TestAppContext};

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Probe {
    #[serde(skip)]
    result: Option<Result<Inspected, String>>,
    #[serde(skip)]
    task: Option<Task<()>>,
}
impl View for Probe {
    const NAME: &'static str = "Owner-shape probe";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program, Capability::Blob];
}
impl Render for Probe {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
fn fixture(
    host: &FakeHost,
    home_owner: Option<u64>,
    town_owner: Option<u64>,
    leaf_owner: Option<u64>,
) {
    host.handle::<Query<identity::Identity>>(|q| {
        assert!(matches!(q, identity::Query::Get { number: 21 }));
        Ok(identity::Reply::Account(Some(identity::Account {
            number: 21,
            card: identity::Card {
                name: "tech".into(),
                avatar: None,
                bio: None,
                updated_at: 0,
            },
            control: identity::Control::Program {
                category: identity::Category::Agent,
                life: identity::Life::Active { keys: vec![] },
                manager: 17,
                script: None,
            },
        })))
    });
    host.handle::<Query<files::Files>>(move |q| {
        let snapshot = files::BlobId::Sha256([2; 32]);
        match q {
            files::Query::Stat { path, at } => {
                assert!(at.is_none() || at == Some(snapshot));
                let file = path.ends_with(".json");
                Ok(files::Reply::Stat {
                    snapshot: Some(snapshot),
                    entry: Some(files::EntryInfo {
                        path,
                        meta: BTreeMap::new(),
                        node: if file {
                            Node::File {
                                file: files::BlobId::Sha256([3; 32]),
                                size: 2,
                                exec: false,
                            }
                        } else {
                            Node::Dir {
                                tree: files::BlobId::Sha256([4; 32]),
                                entries: 1,
                            }
                        },
                    }),
                })
            }
            files::Query::Owner { path } => Ok(files::Reply::Owner(
                match path.as_str() {
                    "/home/tech" => home_owner,
                    "/home/tech/town" => town_owner,
                    "/home/tech/town/appearance.json" | "/home/tech/town/resident.json" => {
                        leaf_owner
                    }
                    _ => panic!("unexpected owner path {path}"),
                }
                .map(files::Party::Account),
            )),
            files::Query::Guarded { .. } => {
                Ok(files::Reply::Guarded(Some("/home/tech/town".into())))
            }
            _ => panic!("unexpected files query {q:?}"),
        }
    });
    host.handle::<view::methods::BlobGet>(|id| {
        let named = |at: u8| view::pictures::blob_get_id(&files::BlobId::Sha256([at; 32]));
        Ok(match id {
            id if id == named(3) => Some(abi::encode(&files::FileObj {
                size: 2,
                chunks: vec![files::BlobId::Sha256([5; 32])],
                meta: Default::default(),
            })),
            id if id == named(5) => Some(b"{}".to_vec()),
            _ => None,
        })
    });
    host.handle::<Query<ownership::Ownership>>(|q| {
        assert!(matches!(q,ownership::Query::Effective {program,key} if program==files::PROGRAM && key==files::guard_key("/home/tech/town")));
        Ok(ownership::Reply::Policy(Some(ownership::Policy {
            id:16,owner:ownership::Party::Account(21),name:"owner".into(),write:ownership::Writers::Owner,retired:false,switched_to:None,
        })))
    });
}
#[test]
fn residents_accept_network_owned_or_account_owned_home_but_never_foreign_town_or_leaf() {
    for role in [Role::Resident] {
        for (home, town, leaf, expected_error) in [
            (None, Some(21), Some(21), None),
            (Some(21), Some(21), Some(21), None),
            (Some(77), Some(21), Some(21), Some("Home owner mismatch")),
            (None, Some(77), Some(21), Some("Town folder owner mismatch")),
            (None, None, Some(21), Some("Town folder owner mismatch")),
            (None, Some(21), Some(77), Some("Resident owner mismatch")),
            (None, Some(21), None, Some("Resident owner mismatch")),
        ] {
            let mut cx = TestAppContext::new();
            fixture(&cx.host(), home, town, leaf);
            let p = cx.open::<Probe>();
            cx.update(&p, |p, _, cx| {
                let host = cx.host();
                p.task = Some(cx.spawn(async move |this, cx| {
                    let identity = Identity {
                        network: "duckpond#725bcad1".into(),
                        account: 21,
                    };
                    let result = inspect(&host, &identity, role).await;
                    let _ = this.update(cx, |p, cx| {
                        p.result = Some(result);
                        cx.notify();
                    });
                }));
            });
            cx.run_until_parked();
            p.read(
                |p| match (p.result.as_ref().expect("finished"), expected_error) {
                    (Ok(inspected), None) => {
                        assert_eq!(inspected.bytes.as_deref(), Some(b"{}".as_slice()))
                    }
                    (Err(error), Some(expected)) => assert_eq!(error, expected),
                    (result, expected) => panic!(
                        "unexpected acceptance {} expected error {expected:?}",
                        result.is_ok()
                    ),
                },
            );
            assert!(cx.host().requests::<Submit<files::Files>>().is_empty());
            assert!(
                cx.host()
                    .requests::<Submit<ownership::Ownership>>()
                    .is_empty()
            );
        }
    }
}
