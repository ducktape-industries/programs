//! What files tells the program filling the hierarchy role, in the commit's step order: a moved
//! path is carried to its new one, a removed path is ended, and a put tells nothing.
use super::*;

const WORKSPACE: &str = "workspace-tree";

fn beside_a_workspace() -> Env {
    let env = ada();
    let roles = (env.roles.iter())
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([(hierarchy::ROLE.to_owned(), WORKSPACE.to_owned())])
        .collect();
    Env { roles, ..env }
}

fn told_the_workspace(host: &MockHost) -> Vec<hierarchy::Op> {
    (host.take_emitted().into_iter())
        .filter(|emitted| emitted.message.target == WORKSPACE)
        .map(|emitted| {
            assert!(
                emitted.as_its_emitter(),
                "files tells the workspace as itself"
            );
            abi::decode(&emitted.message.payload).unwrap()
        })
        .collect()
}

fn address(path: &str) -> String {
    let segments: Vec<&str> = path.split('/').collect();
    ducklink::path(PROGRAM, &segments).unwrap()
}

#[test]
fn a_removed_path_is_ended_and_a_moved_one_carried_to_its_new_path_with_the_workspace() {
    let host = host();
    let made = vec![put(&host, "/shared/a", "a"), put(&host, "/shared/b", "b")];
    let base = commit(&host, beside_a_workspace(), None, made).unwrap();
    assert_eq!(told_the_workspace(&host), Vec::<hierarchy::Op>::new());
    let gone = vec![
        Change::Remove {
            path: "/shared/a".into(),
        },
        Change::Move {
            from: "/shared/b".into(),
            to: "/shared/c".into(),
        },
    ];
    commit(&host, beside_a_workspace(), Some(base), gone).unwrap();
    let moves = vec![(address("shared/b"), address("shared/c"))];
    let addresses = vec![address("shared/a")];
    assert_eq!(
        told_the_workspace(&host),
        [
            hierarchy::Op::End { addresses },
            hierarchy::Op::Moved { moves }
        ]
    );
}

#[test]
fn a_commit_tells_the_workspace_its_removals_and_moves_in_step_order() {
    let host = host();
    let made = vec![
        put(&host, "/shared/a/f", "f"),
        put(&host, "/shared/a/g", "g"),
        put(&host, "/shared/b", "b"),
    ];
    let base = commit(&host, beside_a_workspace(), None, made).unwrap();
    assert_eq!(told_the_workspace(&host), Vec::<hierarchy::Op>::new());
    let steps = vec![
        Change::Remove {
            path: "/shared/a/f".into(),
        },
        Change::Remove {
            path: "/shared/b".into(),
        },
        Change::Move {
            from: "/shared/a".into(),
            to: "/shared/c".into(),
        },
        Change::Remove {
            path: "/shared/c/g".into(),
        },
    ];
    commit(&host, beside_a_workspace(), Some(base), steps).unwrap();
    assert_eq!(
        told_the_workspace(&host),
        [
            hierarchy::Op::End {
                addresses: vec![address("shared/a/f"), address("shared/b")]
            },
            hierarchy::Op::Moved {
                moves: vec![(address("shared/a"), address("shared/c"))]
            },
            hierarchy::Op::End {
                addresses: vec![address("shared/c/g")]
            },
        ]
    );
}
