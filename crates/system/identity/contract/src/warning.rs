//! What an identity op takes away, in the words the person is asked with before their key signs it:
//! the source of the `ducktape.warning` module this program ships (`make wasm-programs`).
use crate::{AccountNumber, Op};
use describe::{Description, Value, say};

pub fn warning(op: &Op) -> Description {
    let named = |account: &AccountNumber| Value::Account(*account);
    match op {
        Op::RemoveKey { account, key } => said(
            [
                say!["A key of ", named(account), " stops signing for it"],
                say![
                    Value::Key(key.clone()),
                    " can no longer sign as this account."
                ],
            ],
            [
                say![named(account), " 계정에서 키 하나가 빠집니다"],
                say![
                    Value::Key(key.clone()),
                    " 키로는 더 이상 이 계정으로 서명할 수 없습니다."
                ],
            ],
        ),
        Op::Revoke { account } => revoked(std::slice::from_ref(account)),
        Op::RevokeMany { accounts } => revoked(accounts),
        Op::Suspend { account } => said(
            [
                say![named(account), " stops until it is resumed"],
                say![
                    "It does nothing until then. Its keys stay. Suspended by whoever runs the network, it stops the accounts it manages too."
                ],
            ],
            [
                say![named(account), " 계정이 다시 켤 때까지 멈춥니다"],
                say![
                    "그동안 아무 일도 하지 못합니다. 키는 그대로 남습니다. 네트워크 운영자가 멈추면 이 계정이 관리하는 계정도 함께 멈춥니다."
                ],
            ],
        ),
        Op::SetScript {
            account,
            script: None,
        } => said(
            [
                say![named(account), " stops running"],
                say!["No program acts for it until it is given one again."],
            ],
            [
                say![named(account), " 계정이 멈춥니다"],
                say!["움직일 프로그램을 다시 정해 줄 때까지 스스로 아무 일도 하지 않습니다."],
            ],
        ),
        Op::SetScript {
            script: Some(_), ..
        }
        | Op::Create { .. }
        | Op::CreateAgent { .. }
        | Op::AddKey { .. }
        | Op::SetName { .. }
        | Op::SetProfile { .. }
        | Op::SetAvatar { .. }
        | Op::Resume { .. }
        | Op::SetOwnership { .. }
        | Op::AnswerParty { .. }
        | Op::SetBio { .. }
        | Op::NarrowTo { .. }
        | Op::SetManager { .. }
        | Op::SetStatus { .. }
        | Op::SetLook { .. }
        | Op::SetStandIns { .. }
        | Op::AddReaderKey { .. }
        | Op::Foreign { .. }
        | Op::PublishDeviceEntry { .. }
        | Op::RetireDeviceEntry { .. }
        | Op::ForeignCard { .. }
        | Op::Crossed { .. }
        | Op::Recrossed { .. }
        | Op::FoundDeviceGroup { .. }
        | Op::CommitDeviceGroup { .. }
        | Op::PublishDeviceKeyPackages { .. }
        | Op::SetAccountMlsKey { .. }
        | Op::ShareSecret { .. }
        | Op::PublishRecoveryKey { .. }
        | Op::SealToRecoveryKey { .. }
        | Op::NodeAccount { .. }
        | Op::ResourceAccount { .. }
        | Op::NodeInvited { .. }
        | Op::Invite { .. }
        | Op::InviteNode { .. }
        | Op::WithdrawInvite { .. }
        | Op::CreateInvited { .. }
        | Op::AddKeyInvited { .. }
        | Op::AskToJoin { .. }
        | Op::StopAsking { .. }
        | Op::AnswerAsking { .. }
        | Op::CarryOn
        | Op::Block { .. } => Description::default(),
    }
}

fn revoked(accounts: &[AccountNumber]) -> Description {
    let count = accounts.len();
    let named = || {
        (accounts.iter())
            .flat_map(|account| [Value::text(", "), Value::Account(*account)])
            .skip(1)
    };
    let stop = |one: &str, many: String| match count {
        1 => named().chain([one.into()]).collect(),
        _ => std::iter::once(many.into()).chain(named()).collect(),
    };
    said(
        [
            stop(
                " stops for good",
                format!("{count} accounts stop for good: "),
            ),
            say!["Every key is dropped, and nothing brings it back."],
        ],
        [
            stop(
                " 계정이 영구히 멈춥니다",
                format!("계정 {count}개가 영구히 멈춥니다: "),
            ),
            say!["키가 모두 지워지고, 되돌릴 수 없습니다."],
        ],
    )
}

fn said(english: [Vec<Value>; 2], korean: [Vec<Value>; 2]) -> Description {
    Description::warning(&[("en", &english), ("ko", &korean)])
}

#[test]
fn what_takes_a_key_or_an_agent_away_warns_and_the_rest_does_not() {
    let script = |script| Op::SetScript { account: 7, script };
    let running = crate::Script {
        calls: "harness".into(),
        config: "/home/ada/agent.toml".into(),
    };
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
    for op in warned {
        let warning = warning(&op);
        let said: Vec<(&str, String, String)> = warning.fields.iter().map(lines).collect();
        let [("en", english, _), ("ko", korean, after)] = said.as_slice() else {
            panic!("{op:?}: {warning:?}");
        };
        assert!(english.contains("#7"), "{english}");
        assert!(korean.contains("#7"), "{korean}");
        assert!(after.ends_with("다."), "{after}");
    }
    let many = warning(&Op::RevokeMany {
        accounts: vec![7, 8, 9],
    });
    let (_, stops, _) = lines(&many.fields[0]);
    assert_eq!(stops, "3 accounts stop for good: #7, #8, #9");
    let one = Op::RevokeMany { accounts: vec![7] };
    assert_eq!(warning(&one), warning(&Op::Revoke { account: 7 }));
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

#[cfg(test)]
fn lines(told: &describe::Field) -> (&str, String, String) {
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
    (&told.label, shown(head), shown(after))
}
