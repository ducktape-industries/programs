//! What the ownership role is asked: whose something is and who else may change it, whichever way it is
//! named, and the policy that an item is linked to when it is said whole who may.
use super::*;
use crate::rules::note_what_they_say;
use crate::tables::SAYS;

fn rule(chain: &MockChain, of: Of) -> Option<Owned> {
    rule_and(chain, of, &[])
}

fn rule_and(chain: &MockChain, of: Of, accounts: &[AccountNumber]) -> Option<Owned> {
    let lets = accounts.to_vec();
    let Reply::Rule(owned) = ask(chain, Query::Rule { of, lets }) else {
        panic!("Rule answers whose something is")
    };
    owned.map(|owned| owned.read().unwrap())
}

fn let_write(key: &str, to: Letting) -> Op {
    Op::LetWrite {
        program: "notes".into(),
        key: key.as_bytes().to_vec(),
        name: key.into(),
        to,
        like: None,
    }
}

fn of_item(key: &str) -> Of {
    Of::Item {
        program: "notes".into(),
        key: key.as_bytes().to_vec(),
    }
}

fn set(chain: &MockChain, key: &str, write: Writers) -> PolicyId {
    note(chain, "ada", key, Some("hers")).unwrap();
    act(chain, "ada", &let_write(key, Letting::Whole(write))).unwrap();
    effective(chain, key).unwrap().id
}

#[test]
fn the_program_answers_what_the_role_is_asked() {
    conformance::answers::<ownership_role::Contract, Ownership>();
}

#[test]
fn a_rule_says_whose_an_item_is_and_who_else_may_change_it_now() {
    let chain = chain();
    note(&chain, "ada", "n/a", Some("hers")).unwrap();
    let alone = rule(&chain, of_item("n/a")).unwrap();
    assert_eq!((alone.owner, alone.write), (ADA, Writers::Owner));
    let team = made(&chain, "ada", "Team", Writers::Listed(vec![BOB]));
    let relink = Op::Relink {
        program: "notes".into(),
        key: b"n/a".to_vec(),
        policy: team,
    };
    act(&chain, "ada", &relink).unwrap();
    let said = rule(&chain, of_item("n/a")).unwrap();
    let the_teams = Owned {
        owner: ADA,
        policy: team,
        policy_owner: ADA,
        name: "Team".into(),
        write: Writers::Listed(vec![BOB]),
        retired: false,
        revision: said.revision,
        lets: Vec::new(),
    };
    assert_eq!(said, the_teams);
    assert_eq!(rule(&chain, Of::Policy(team)), Some(the_teams));

    let wider = made(&chain, "ada", "Wider", Writers::Anyone);
    let switch = Op::Switch {
        from: team,
        to: wider,
    };
    act(&chain, "ada", &switch).unwrap();
    for of in [of_item("n/a"), Of::Policy(team)] {
        let now = rule(&chain, of).unwrap();
        assert_eq!((now.policy, now.retired), (wider, false));
        assert_eq!(now.write, Writers::Anyone);
        assert!(now.revision > said.revision);
    }
}

#[test]
fn what_is_recorded_nowhere_has_no_rule_and_a_name_alone_is_refused_with_its_whole_key() {
    let chain = chain();
    note(&chain, "ada", "n/launch\0\0", Some("hers")).unwrap();
    assert_eq!(rule(&chain, of_item("n/none")), None);
    assert_eq!(rule(&chain, Of::Policy(9999)), None);
    let by_name = Query::Rule {
        of: of_item("launch"),
        lets: Vec::new(),
    };
    let refused = chain
        .query(PROGRAM, &by_name)
        .map(|_: Reply| ())
        .unwrap_err();
    assert!(
        refused.message.contains(r"n/launch\u0000\u0000"),
        "{refused}"
    );
}

#[test]
fn an_item_links_to_whichever_policy_of_its_owners_says_the_same() {
    let mut chain = chain();
    let bot = |id: &str| Party::Program(id.into());
    let listed = |parties: &[Party]| Writers::Listed(parties.to_vec());
    made(&chain, "bob", "His", listed(&[BOB, bot("bot")]));
    let hers = made(&chain, "ada", "Hers", listed(&[BOB, bot("bot")]));
    assert_eq!(set(&chain, "n/a", listed(&[bot("bot"), BOB])), hers);
    renamed(&mut chain, &[("bot", "o/bot")]);
    assert_eq!(set(&chain, "n/b", listed(&[bot("o/bot"), BOB])), hers);
    let without_bot = Op::Amend {
        policy: hers,
        name: None,
        add: Vec::new(),
        remove: vec![bot("o/bot")],
    };
    act(&chain, "ada", &without_bot).unwrap();
    let another = set(&chain, "n/c", listed(&[BOB, bot("o/bot")]));
    assert_ne!(another, hers, "it says something else now");
    assert_eq!(set(&chain, "n/d", listed(&[BOB])), hers);
    act(&chain, "ada", &Op::Retire { policy: hers }).unwrap();
    assert_ne!(
        set(&chain, "n/e", listed(&[BOB])),
        hers,
        "it is retired and takes no more items"
    );
}

#[test]
fn a_policy_made_before_it_was_noted_is_found_once_it_is() {
    let chain = chain();
    let old = made(&chain, "ada", "Old", Writers::Listed(vec![BOB]));
    act(&chain, "ada", &Op::Retire { policy: old }).unwrap();
    let hers = made(&chain, "ada", "Hers", Writers::Listed(vec![BOB]));
    let ctx = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    for row in SAYS.all(&ctx).unwrap() {
        SAYS.remove(&ctx, &row);
    }
    ctx.delete(b"says-noted");
    while !note_what_they_say(&ctx, 1).unwrap() {}
    assert_eq!(set(&chain, "n/a", Writers::Listed(vec![BOB])), hers);
}

#[test]
fn what_older_callers_send_and_ask_goes_by_the_same_rules() {
    let bob = 2;
    type Sends = fn(&str) -> Op;
    let ways: [(Sends, Sends); 2] = [
        (
            |key| {
                let (add, remove) = (vec![BOB], Vec::new());
                let_write(key, Letting::Amended { add, remove })
            },
            |key| Op::AmendItem {
                program: "notes".into(),
                key: key.as_bytes().to_vec(),
                name: key.into(),
                add: vec![BOB],
                remove: Vec::new(),
                like: None,
            },
        ),
        (
            |key| let_write(key, Letting::Whole(Writers::Listed(vec![BOB]))),
            |key| Op::SetItem {
                program: "notes".into(),
                key: key.as_bytes().to_vec(),
                name: key.into(),
                write: Writers::Listed(vec![BOB]),
                like: None,
            },
        ),
    ];
    for (now, before) in ways {
        let chain = chain();
        for key in ["n/now", "n/before"] {
            note(&chain, "ada", key, Some("hers")).unwrap();
        }
        assert!(act(&chain, "bob", &now("n/now")).is_err());
        act(&chain, "ada", &now("n/now")).unwrap();
        act(&chain, "ada", &before("n/before")).unwrap();
        let [now, before] = ["n/now", "n/before"].map(|key| rule_and(&chain, of_item(key), &[bob]));
        let now = now.unwrap();
        assert_eq!(now.lets, [bob]);
        let policy = now.policy;
        assert_eq!(Some(now), before);
        let admits = Query::Admits {
            policy,
            account: bob,
        };
        assert_eq!(ask(&chain, admits), Reply::Admits(true));
    }
}
