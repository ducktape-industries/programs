use super::*;
use view::prelude::*;
use view::testing::TestAppContext;

fn account(number: u64, name: &str, person: bool) -> identity::Account {
    identity::Account {
        number,
        card: identity::Card {
            name: name.into(),
            avatar: None,
            bio: None,
            updated_at: 0,
        },
        control: if person {
            identity::Control::User { keys: vec![] }
        } else {
            identity::Control::Program {
                manager: 17,
                category: identity::Category::Agent,
                life: identity::Life::Active { keys: vec![] },
                script: Some(identity::Script {
                    calls: harness::PROGRAM.into(),
                    config: "/config".into(),
                }),
            }
        },
    }
}

fn session(id: u64, agent: u64, place: &str) -> harness::Session {
    harness::Session {
        row: harness::ThreadRow {
            id,
            agent,
            manager: 17,
            place: place.into(),
            title: format!("conversation {id}"),
            opened: 1,
            closed: false,
            frames: 0,
            last_input: 0,
            seen: 0,
            last_stop: None,
            asking: harness::Asking::Idle,
            open_calls: 0,
            held: 0,
            sealed: 0,
            base: 1,
            tail_from: 1,
            summary: None,
            context: harness::Context::Measured(0),
            compact_before: None,
            last_height: 10,
            last_time: 100,
        },
        topic: Some(format!("topic {id}")),
        tally: None,
        kept: None,
        window: harness::Window::Unasked,
    }
}

fn card(agent: u64) -> harness::AgentCard {
    harness::AgentCard {
        setup: harness::AgentSetup {
            agent,
            manager: 17,
            standing: harness::Standing::Active,
            path: "/config".into(),
            configured: harness::Configured::External,
            current: Some(1),
        },
        open: 2,
        closed: 0,
        last_time: 100,
        newest: None,
        asking: vec![],
        serving: None,
    }
}

fn agent_rows(agent: u64) -> AgentRows {
    let sessions = vec![
        session(2, agent, "chat/j-785/14"),
        session(1, agent, "chat/town"),
    ];
    AgentRows {
        card: card(agent),
        bound: sessions.iter().map(|s| s.row.clone()).collect(),
        sessions,
    }
}

fn offered(provider: u64, name: &str, state: resources::OfferState) -> resources::OfferView {
    resources::OfferView {
        offer: resources::OfferRow {
            provider,
            offer: resources::Offer {
                name: name.into(),
                kind: "compute".into(),
                labels: vec![("runner".into(), "landlock".into())],
                capacity: 4,
                reach: resources::Reach::Direct,
                terms: resources::Terms {
                    serves: None,
                    notarizes: false,
                },
                isolation: resources::Isolation::Landlock { abi: 6 },
            },
            state,
            busy: 2,
            idle_since: None,
            since: 10,
        },
        beat: None,
        admitted: true,
    }
}

#[test]
fn roster_keeps_exact_conversations_and_distinct_identities_with_the_same_name() {
    let rows = Rows {
        accounts: vec![
            account(21, "same", false),
            account(98, "same", false),
            account(18, "same", true),
        ],
        agents: vec![agent_rows(98), agent_rows(21)],
        ..Rows::default()
    };
    let result = Snapshot::from_rows(rows);
    assert_eq!(
        result.people,
        vec![Person {
            account: 18,
            name: "same".into()
        }]
    );
    assert_eq!(
        result.agents.iter().map(|a| a.account).collect::<Vec<_>>(),
        [21, 98]
    );
    assert_ne!(bound_ids(&result.agents[0]), bound_ids(&result.agents[1]));
    assert_eq!(result.agents[0].conversations[1].place, "chat/j-785/14");
    assert_eq!(
        result.agents[0].conversations[1].topic.as_deref(),
        Some("topic 2")
    );
}

#[test]
fn same_place_is_not_permission_to_merge_distinct_conversations() {
    let mut rows = agent_rows(21);
    rows.sessions[0].row.place = "chat/town".into();
    rows.bound[0].place = "chat/town".into();
    let result = Snapshot::from_rows(Rows {
        accounts: vec![account(21, "tech", false)],
        agents: vec![rows],
        ..Rows::default()
    });
    assert_eq!(bound_ids(&result.agents[0]), [(21, 1), (21, 2),]);
}

#[test]
fn closed_rows_and_foreign_identity_cannot_become_conversation_actions() {
    let mut rows = agent_rows(21);
    rows.sessions[1].row.closed = true;
    rows.sessions.push(session(3, 98, "chat/secret"));
    rows.card.setup.current = Some(3);
    let result = Snapshot::from_rows(Rows {
        accounts: vec![account(21, "tech", false)],
        agents: vec![rows],
        ..Rows::default()
    });
    let agent = &result.agents[0];
    assert_eq!(bound_ids(agent), [(21, 2)]);
    assert_eq!(agent.current, None);
    assert!(!agent.conversations.iter().any(|c| c.place == "chat/secret"));
    assert!(result.warnings.contains(&Warning::ForeignConversation {
        agent: 21,
        conversation: 3,
        owner: 98
    }));
    assert!(result.warnings.contains(&Warning::OpenCountChanged {
        agent: 21,
        reported: 2,
        observed: 1
    }));
}

#[test]
fn stale_binding_requires_same_owner_place_and_open_row() {
    let mut rows = agent_rows(21);
    rows.bound[0].place = "chat/old".into();
    rows.bound[1].agent = 98;
    let result = Snapshot::from_rows(Rows {
        accounts: vec![account(21, "tech", false)],
        agents: vec![rows],
        ..Rows::default()
    });
    assert!(result.agents[0].conversations.iter().all(|c| !c.bound));
    assert!(result.warnings.contains(&Warning::StaleBinding {
        agent: 21,
        conversation: 2
    }));
}

#[test]
fn closed_tombstone_wins_over_duplicate_open_row_regardless_of_input_order() {
    for reverse in [false, true] {
        let mut rows = agent_rows(21);
        let mut closed = rows.sessions[0].clone();
        closed.row.closed = true;
        rows.sessions.push(closed);
        if reverse {
            rows.sessions.reverse();
        }
        let result = Snapshot::from_rows(Rows {
            accounts: vec![account(21, "tech", false)],
            agents: vec![rows],
            ..Rows::default()
        });
        assert_eq!(bound_ids(&result.agents[0]), [(21, 1)]);
    }
}

#[test]
fn names_and_input_order_do_not_move_stable_ids() {
    let mut first = agent_rows(21);
    let before = Snapshot::from_rows(Rows {
        accounts: vec![account(21, "old", false)],
        agents: vec![agent_rows(21)],
        ..Rows::default()
    });
    first.sessions.reverse();
    let after = Snapshot::from_rows(Rows {
        accounts: vec![account(21, "new", false)],
        agents: vec![first],
        ..Rows::default()
    });
    assert_eq!(bound_ids(&before.agents[0]), bound_ids(&after.agents[0]));
}

#[test]
fn missing_or_non_agent_identity_is_not_a_phantom_npc() {
    let result = Snapshot::from_rows(Rows {
        accounts: vec![account(18, "eddy", true)],
        agents: vec![agent_rows(17), agent_rows(18)],
        ..Rows::default()
    });
    assert!(result.agents.is_empty());
    assert_eq!(result.people.len(), 1);
    assert!(result.warnings.contains(&Warning::MissingAgentIdentity(17)));
    assert!(result.warnings.contains(&Warning::NonAgentIdentity(18)));
}

#[test]
fn resources_preserve_reported_state_without_fabricated_health() {
    let states = [
        resources::OfferState::Ready,
        resources::OfferState::Missed,
        resources::OfferState::Lapsed,
        resources::OfferState::Draining,
        resources::OfferState::Gone,
    ];
    let mut offers: Vec<_> = states
        .into_iter()
        .enumerate()
        .map(|(i, s)| offered(i as u64 + 1, "machine", s))
        .collect();
    offers[0].beat = Some(resources::BeatRow {
        height: 5,
        free: 7,
        readings: vec![],
    });
    offers[0].admitted = false;
    let mut not_compute = offered(100, "model", resources::OfferState::Ready);
    not_compute.offer.offer.kind = "model".into();
    offers.push(not_compute);
    let result = Snapshot::from_rows(Rows {
        offers,
        ..Rows::default()
    });
    assert_eq!(result.objects.len(), 5);
    assert_eq!(
        result.objects.iter().map(|o| o.status).collect::<Vec<_>>(),
        [
            ObjectStatus::Ready,
            ObjectStatus::Missed,
            ObjectStatus::Lapsed,
            ObjectStatus::Draining,
            ObjectStatus::Gone
        ]
    );
    assert_eq!(
        result.objects[0].last_beat,
        Some(Beat {
            height: 5,
            reported_free: 7
        })
    );
    assert!(!result.objects[0].admitted);
    assert_eq!(result.objects[1].last_beat, None);
    assert_eq!(result.objects[0].capacity, 4);
    assert_eq!(result.objects[0].busy, 2);
    assert_ne!(result.objects[0].id, result.objects[1].id);
}

#[test]
fn identity_standing_and_configuration_errors_remain_visible() {
    let mut who = account(17, "chief", false);
    if let identity::Control::Program { life, .. } = &mut who.control {
        *life = identity::Life::Suspended { keys: vec![] };
    }
    let mut rows = agent_rows(17);
    rows.card.setup.configured = harness::Configured::Unreadable {
        reason: "permission denied".into(),
    };
    let result = Snapshot::from_rows(Rows {
        accounts: vec![who],
        agents: vec![rows],
        ..Rows::default()
    });
    assert_eq!(result.agents[0].standing, super::Standing::Suspended);
    assert!(
        result.agents[0]
            .configuration_problem
            .as_deref()
            .unwrap()
            .contains("permission denied")
    );
}

// Exercise the actual asynchronous reader at the typed host boundary, not a second reader.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Probe {
    #[serde(skip)]
    result: Option<Result<Snapshot, ReadError>>,
}

impl View for Probe {
    const NAME: &'static str = "Village data test";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let host = cx.host();
        cx.spawn(async move |this, cx| {
            let answer = super::read(&host).await;
            let _ = this.update(cx, |view, cx| {
                view.result = Some(answer);
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child("Village data test")
    }
}

fn paged<T>(items: Vec<T>, more: bool) -> harness::PageResponse<T> {
    harness::PageResponse {
        height: 10,
        items,
        next: more.then(|| vec![1]),
    }
}

fn harness_pages(query: harness::Query) -> Result<harness::Reply, Error> {
    use harness::{Query as Q, Reply as R};
    match query {
        Q::Cards { page } => Ok(R::Cards(paged(
            if page.after.is_none() {
                vec![card(21)]
            } else {
                vec![]
            },
            page.after.is_none(),
        ))),
        Q::Sessions {
            agent,
            status,
            page,
        } => {
            assert_eq!(agent, 21);
            assert_eq!(status, Some(harness::SessionStatus::Live));
            let id = if page.after.is_none() { 1 } else { 2 };
            Ok(R::Sessions(paged(
                vec![session(id, 21, &format!("chat/job/{id}"))],
                page.after.is_none(),
            )))
        }
        Q::Bound { page, .. } => {
            let id = if page.after.is_none() { 1 } else { 2 };
            Ok(R::Threads(paged(
                vec![session(id, 21, &format!("chat/job/{id}")).row],
                page.after.is_none(),
            )))
        }
        _ => panic!("unexpected query: {query:?}"),
    }
}

fn net() -> TestAppContext {
    let cx = TestAppContext::new();
    cx.host()
        .handle::<Query<identity::Identity>>(|query| match query {
            identity::Query::List { page } => Ok(identity::Reply::Accounts(paged(
                if page.after.is_none() {
                    vec![account(18, "eddy", true)]
                } else {
                    vec![account(21, "tech", false)]
                },
                page.after.is_none(),
            ))),
            _ => panic!("unexpected query: {query:?}"),
        });
    cx.host().handle::<Query<harness::Harness>>(harness_pages);
    cx.host()
        .handle::<Query<resources::Resources>>(|query| match query {
            resources::Query::Offers { kind, page } => {
                assert_eq!(kind, "compute");
                let provider = if page.after.is_none() { 104 } else { 105 };
                Ok(resources::Reply::Offers(paged(
                    vec![offered(provider, "machine", resources::OfferState::Ready)],
                    page.after.is_none(),
                )))
            }
            _ => panic!("unexpected query: {query:?}"),
        });
    cx
}

fn run(mut cx: TestAppContext) -> Result<Snapshot, ReadError> {
    let probe = cx.open::<Probe>();
    cx.run_until_parked();
    cx.update(&probe, |probe, _, _| {
        probe.result.clone().expect("read did not complete")
    })
}

#[test]
fn async_reader_traverses_all_pages_of_every_listing() {
    let result = run(net()).unwrap();
    assert_eq!(result.people.len(), 1);
    assert_eq!(result.agents.len(), 1);
    assert_eq!(result.agents[0].conversations.len(), 2);
    assert!(result.agents[0].conversations.iter().all(|c| c.bound));
    assert_eq!(result.objects.len(), 2);
}

#[test]
fn failure_on_second_offer_page_does_not_return_a_partial_village() {
    let cx = net();
    cx.host()
        .handle::<Query<resources::Resources>>(|query| match query {
            resources::Query::Offers { page, .. } if page.after.is_none() => {
                Ok(resources::Reply::Offers(paged(
                    vec![offered(104, "machine", resources::OfferState::Ready)],
                    true,
                )))
            }
            _ => Err(Error::new("forbidden", "second page refused")),
        });
    let error = run(cx).unwrap_err();
    assert_eq!(error.source, ReadSource::ComputeOffers);
    assert_eq!(error.code, "forbidden");
    assert_eq!(error.message, "second page refused");
}

#[test]
fn failure_on_second_session_page_is_not_an_empty_crowd() {
    let cx = net();
    cx.host().handle::<Query<harness::Harness>>(|query| {
        if matches!(&query, harness::Query::Sessions { page, .. } if page.after.is_some()) {
            return Err(Error::new("unavailable", "conversations unreadable"));
        }
        harness_pages(query)
    });
    let error = run(cx).unwrap_err();
    assert_eq!(error.source, ReadSource::Conversations(21));
}

#[test]
fn successful_empty_listings_are_a_real_empty_snapshot() {
    let cx = net();
    cx.host().handle::<Query<identity::Identity>>(|_| {
        Ok(identity::Reply::Accounts(paged(vec![], false)))
    });
    cx.host()
        .handle::<Query<harness::Harness>>(|_| Ok(harness::Reply::Cards(paged(vec![], false))));
    cx.host().handle::<Query<resources::Resources>>(|_| {
        Ok(resources::Reply::Offers(paged(vec![], false)))
    });
    assert_eq!(run(cx).unwrap(), Snapshot::default());
}

#[test]
fn stale_cursor_restart_discards_the_abandoned_offer_page() {
    let cx = net();
    let mut attempt = 0;
    cx.host()
        .handle::<Query<resources::Resources>>(move |query| match query {
            resources::Query::Offers { page, .. } => {
                if page.after.is_none() {
                    attempt += 1;
                    let provider = if attempt == 1 { 999 } else { 104 };
                    return Ok(resources::Reply::Offers(paged(
                        vec![offered(provider, "machine", resources::OfferState::Ready)],
                        true,
                    )));
                }
                if attempt == 1 {
                    return Err(Error::new("stale", "listing changed"));
                }
                Ok(resources::Reply::Offers(paged(
                    vec![offered(105, "machine", resources::OfferState::Ready)],
                    false,
                )))
            }
            _ => panic!("unexpected query: {query:?}"),
        });
    let result = run(cx).unwrap();
    assert_eq!(
        result
            .objects
            .iter()
            .map(|o| o.id.provider)
            .collect::<Vec<_>>(),
        [104, 105]
    );
}

#[test]
fn no_open_conversations_does_not_invent_a_bound_action() {
    let mut rows = agent_rows(21);
    rows.sessions.clear();
    let result = Snapshot::from_rows(Rows {
        accounts: vec![account(21, "tech", false)],
        agents: vec![rows],
        ..Rows::default()
    });
    assert!(bound_ids(&result.agents[0]).is_empty());
    assert_eq!(result.agents[0].current, None);
}

#[test]
fn accounts_cards_and_bindings_failures_keep_their_source() {
    for source in [
        ReadSource::Accounts,
        ReadSource::Agents,
        ReadSource::Bindings(21),
    ] {
        let cx = net();
        match source {
            ReadSource::Accounts => cx.host().handle::<Query<identity::Identity>>(|_| {
                Err(Error::new("forbidden", "identity refused"))
            }),
            ReadSource::Agents => cx.host().handle::<Query<harness::Harness>>(|_| {
                Err(Error::new("unavailable", "cards refused"))
            }),
            ReadSource::Bindings(_) => cx.host().handle::<Query<harness::Harness>>(|query| {
                if matches!(&query, harness::Query::Bound { .. }) {
                    return Err(Error::new("unavailable", "bindings refused"));
                }
                harness_pages(query)
            }),
            _ => unreachable!(),
        }
        assert_eq!(run(cx).unwrap_err().source, source);
    }
}

#[test]
fn duplicate_agent_and_offer_rows_are_not_duplicate_scene_identities() {
    let result = Snapshot::from_rows(Rows {
        accounts: vec![account(21, "tech", false)],
        agents: vec![agent_rows(21), agent_rows(21)],
        offers: vec![
            offered(104, "machine", resources::OfferState::Ready),
            offered(104, "machine", resources::OfferState::Lapsed),
        ],
    });
    assert_eq!(result.agents.len(), 1);
    assert_eq!(result.objects.len(), 1);
    assert!(result.warnings.contains(&Warning::DuplicateAgent(21)));
    assert!(result.warnings.contains(&Warning::DuplicateOffer(ObjectId {
        provider: 104,
        name: "machine".into()
    })));
}

macro_rules! domain_probe {
    ($probe:ident, $result:ty, $reader:path) => {
        #[derive(Default, serde::Serialize, serde::Deserialize)]
        struct $probe {
            #[serde(skip)]
            result: Option<Result<$result, ReadError>>,
        }
        impl View for $probe {
            const NAME: &'static str = stringify!($probe);
            const CAPABILITIES: &'static [Capability] = &[Capability::Program];
            fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
                let host = cx.host();
                cx.spawn(async move |this, cx| {
                    let answer = $reader(&host).await;
                    let _ = this.update(cx, |view, cx| {
                        view.result = Some(answer);
                        cx.notify();
                    });
                })
                .detach();
            }
        }
        impl Render for $probe {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().child(stringify!($probe))
            }
        }
    };
}

domain_probe!(AgentProbe, AgentSnapshot, super::read_agents);
domain_probe!(ObjectProbe, ObjectSnapshot, super::read_objects);

fn run_agents(mut cx: TestAppContext) -> Result<AgentSnapshot, ReadError> {
    let probe = cx.open::<AgentProbe>();
    cx.run_until_parked();
    cx.update(&probe, |probe, _, _| {
        probe.result.clone().expect("agent read did not complete")
    })
}

fn run_objects(mut cx: TestAppContext) -> Result<ObjectSnapshot, ReadError> {
    let probe = cx.open::<ObjectProbe>();
    cx.run_until_parked();
    cx.update(&probe, |probe, _, _| {
        probe.result.clone().expect("object read did not complete")
    })
}

#[test]
fn resource_only_refresh_never_reads_harness() {
    let cx = net();
    cx.host()
        .handle::<Query<harness::Harness>>(|_| panic!("a resource heartbeat read harness"));
    let result = run_objects(cx).unwrap();
    assert_eq!(result.objects.len(), 2);
}

#[test]
fn agent_only_refresh_never_reads_resources() {
    let cx = net();
    cx.host()
        .handle::<Query<resources::Resources>>(|_| panic!("an agent update read resources"));
    let result = run_agents(cx).unwrap();
    assert_eq!(result.agents[0].conversations.len(), 2);
    assert_eq!(result.people.len(), 1);
}

#[test]
fn full_read_equals_independent_domains_and_keeps_warnings_stable() {
    let combined = Snapshot::from_domains(run_agents(net()).unwrap(), run_objects(net()).unwrap());
    assert_eq!(run(net()).unwrap(), combined);
}

#[test]
fn independent_domain_failures_are_errors_not_empty_replacements() {
    let cx = net();
    cx.host()
        .handle::<Query<resources::Resources>>(|query| match query {
            resources::Query::Offers { page, .. } if page.after.is_none() => {
                Ok(resources::Reply::Offers(paged(
                    vec![offered(104, "machine", resources::OfferState::Ready)],
                    true,
                )))
            }
            _ => Err(Error::new("forbidden", "second object page refused")),
        });
    assert_eq!(
        run_objects(cx).unwrap_err().source,
        ReadSource::ComputeOffers
    );
    let cx = net();
    cx.host().handle::<Query<harness::Harness>>(|query| {
        if matches!(&query, harness::Query::Sessions { page, .. } if page.after.is_some()) {
            return Err(Error::new("unavailable", "second session page refused"));
        }
        harness_pages(query)
    });
    assert_eq!(
        run_agents(cx).unwrap_err().source,
        ReadSource::Conversations(21)
    );
}

#[test]
fn canonical_conversation_does_not_imply_a_binding() {
    let mut rows = agent_rows(21);
    rows.bound.retain(|row| row.id == 2);
    let result = Snapshot::from_rows(Rows {
        accounts: vec![account(21, "tech", false)],
        agents: vec![rows],
        ..Rows::default()
    });
    assert_eq!(result.agents[0].conversations.len(), 2);
    assert_eq!(result.agents[0].current, Some(1));
    assert_eq!(bound_ids(&result.agents[0]), [(21, 2)]);
}

// Inspect the exact bound places used by Talk, not an obsolete clone projection.
fn bound_ids(agent: &Agent) -> Vec<(u64, u64)> {
    agent
        .conversations
        .iter()
        .filter(|c| c.bound)
        .map(|c| (agent.account, c.id))
        .collect()
}
