use describe::{Description, Field, Value};
use identity_contract::{Op, Script};

use super::{PACK, warning};

fn script(script: Option<Script>) -> Op {
    Op::SetScript { account: 7, script }
}

fn lines(told: &Field) -> (&str, [String; 2]) {
    let Value::List(lines) = &told.value else {
        panic!("{told:?}");
    };
    let shown = |line: &Value| match line {
        Value::List(parts) => (parts.iter())
            .map(|part| match part {
                Value::Text(text) => text.clone(),
                Value::Account(account) => format!("#{account}"),
                Value::Key(key) => format!("key {}", key.len()),
                other => panic!("{other:?}"),
            })
            .collect(),
        other => panic!("{other:?}"),
    };
    let [head, after] = lines.as_slice() else {
        panic!("{told:?}");
    };
    (&told.label, [shown(head), shown(after)])
}

#[test]
fn what_takes_a_key_or_an_agent_away_warns_in_each_language_and_the_rest_does_not() {
    let warned = [
        Op::RemoveKey {
            account: 7,
            key: vec![1; 32],
        },
        Op::Revoke { account: 7 },
        Op::RevokeMany {
            accounts: vec![7, 8, 9],
        },
        Op::Suspend { account: 7 },
        script(None),
    ];
    let brought = PACK
        .in_each(|| ())
        .into_iter()
        .map(|(language, ())| language);
    let brought: Vec<&str> = brought.collect();
    for op in warned {
        let warning = warning(&op);
        let said: Vec<_> = warning.fields.iter().map(lines).collect();
        let languages: Vec<&str> = said.iter().map(|(language, _)| *language).collect();
        assert_eq!(languages, brought, "{op:?}");
        for (language, [stops, after]) in said {
            assert!(stops.contains("#7"), "{language}: {stops}");
            assert!(
                !after.is_empty() && !after.contains(super::DRAWN),
                "{language}: {after}"
            );
        }
    }
    let running = Script {
        calls: "harness".into(),
        config: "/home/ada/agent.toml".into(),
    };
    for op in [
        script(Some(running)),
        Op::Resume { account: 7 },
        Op::SetName {
            account: 7,
            name: "ada".into(),
        },
    ] {
        assert_eq!(warning(&op), Description::default(), "{op:?}");
    }
}

#[test]
fn an_account_and_a_key_stand_where_the_sentence_has_them() {
    let first = |op: &Op| lines(&warning(op).fields[0]).1;
    let [stops, signs] = first(&Op::RemoveKey {
        account: 7,
        key: vec![1; 32],
    });
    assert_eq!(stops, "A key of #7 stops signing for it");
    assert_eq!(signs, "key 32 can no longer sign as this account.");
    let [stops, _] = first(&Op::RevokeMany {
        accounts: vec![7, 8, 9],
    });
    assert_eq!(stops, "3 accounts stop for good: #7, #8, #9");
    let one = Op::RevokeMany { accounts: vec![7] };
    assert_eq!(warning(&one), warning(&Op::Revoke { account: 7 }));
}
