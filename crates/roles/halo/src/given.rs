//! What a computer's owner gives one program there (`abi::role::halo::Given`): two of them added up, one less
//! another, what of one another doesn't cover, and the op that gives it as whoever asks an owner writes it.
use std::net::SocketAddr;

use ::program::{Error, invalid};
use abi::open::Open;

use crate::commands::{is_whole, shows};
use crate::{Callers, Capability, Given, MAX_NAME, Opened, Servers, asks_to};

/// All of `held` and of `more`, a part that another covers left out.
pub fn with(mut held: Given, more: &Given) -> Given {
    let added = beyond(&held, more);
    held.powers.extend(added.powers);
    held.targets.extend(added.targets);
    for folder in added.folders {
        held.folders.retain(|within| !folder.holds(within));
        held.folders.push(folder);
    }
    held.servers = match (held.servers.read(), added.servers.read()) {
        (Some(Servers::Every), _) | (_, Some(Servers::Every)) => Open::of(&Servers::Every),
        (held, added) => Open::of(&Servers::These([named(held), named(added)].concat())),
    };
    in_order(held)
}

/// What of `asked` `held` doesn't cover.
pub fn beyond(held: &Given, asked: &Given) -> Given {
    let servers = match asked.servers.read() {
        Some(Servers::Every) if !calls_every(held) => Servers::Every,
        asked => {
            let mut servers = named(asked);
            servers.retain(|server| !calls(held, server));
            Servers::These(servers)
        }
    };
    in_order(Given {
        powers: unheld(&held.powers, &asked.powers),
        targets: unheld(&held.targets, &asked.targets),
        folders: (asked.folders.iter().filter(|folder| !held.opens(folder)))
            .cloned()
            .collect(),
        servers: Open::of(&servers),
    })
}

/// `held` once `taken` is taken back. A folder goes with every folder in it, and what a power opened goes
/// with it, or it would come back with the next yes to that power alone.
pub fn without(held: Given, taken: &Given) -> Given {
    let mut left = held.clone();
    left.powers.retain(|power| !taken.has(*power));
    left.targets
        .retain(|target| !taken.targets.contains(target));
    left.folders.retain(|folder| {
        let read = Opened {
            writable: false,
            ..folder.clone()
        };
        !taken.opens(&read)
    });
    left.servers = match (left.servers.read(), taken.servers.read()) {
        (_, Some(Servers::Every)) => Open::default(),
        (Some(Servers::Every), _) => Open::of(&Servers::Every),
        (named_ones, _) => {
            let mut stay = named(named_ones);
            stay.retain(|server| !calls(taken, server));
            Open::of(&Servers::These(stay))
        }
    };
    let goes = |power: Capability| held.has(power) && !left.has(power);
    let runs_none = !left.has(Capability::Process) && !left.has(Capability::Confined);
    let ran_some = held.has(Capability::Process) || held.has(Capability::Confined);
    let (no_lane, no_submit) = (goes(Capability::Lane), goes(Capability::Submit));
    let no_loopback = goes(Capability::Loopback);
    if no_lane {
        left.powers.retain(|power| *power != Capability::Abroad);
    }
    if no_submit {
        left.targets.clear();
    }
    if no_loopback {
        left.servers = Open::default();
    }
    let runs_no_more = ran_some && runs_none;
    if runs_no_more {
        left.folders.clear();
    }
    in_order(left)
}

/// `given` with all else that it opens on a computer which holds no program to its own row
/// (`Computer::holds_each_to_its_own`), as it did everywhere before there were rows.
pub fn with_all_that_opens(given: Given) -> Given {
    let mut opens = Given::default();
    if given.has(Capability::Lane) {
        opens.powers.push(Capability::Abroad);
    }
    let opens_upload = given.has(Capability::Submit) || given.has(Capability::Process);
    if opens_upload {
        opens.powers.push(Capability::Upload);
    }
    if given.has(Capability::Process) {
        opens.folders.push(Opened {
            path: "/".into(),
            writable: false,
        });
    }
    if given.has(Capability::Loopback) {
        opens.servers = Open::of(&Servers::Every);
    }
    with(given, &opens)
}

/// These powers and nothing beside them.
pub fn powers(powers: &[Capability]) -> Given {
    Given {
        powers: powers.to_vec(),
        ..Given::default()
    }
}

/// Each part of it in words, as what the program would do there.
pub fn would(given: &Given) -> Vec<String> {
    let mut each: Vec<String> = (given.powers.iter())
        .map(|power| asks_to(*power).to_lowercase())
        .collect();
    if !given.targets.is_empty() {
        let targets = given.targets.join(", ");
        each.push(format!("write to {targets}, signed as that computer"));
    }
    each.extend(given.folders.iter().map(|folder| {
        let does = if folder.writable { "write" } else { "read" };
        format!("{does} what is in {}", folder.path)
    }));
    match given.servers.read() {
        Some(Servers::Every) => each.push("call every server inside it".to_owned()),
        Some(Servers::These(named)) if !named.is_empty() => {
            each.push(format!("call {}", named.join(", ")));
        }
        _ => {}
    }
    each
}

pub fn is_nothing(given: &Given) -> bool {
    *given == Given::default()
}

fn in_order(mut given: Given) -> Given {
    given.powers.sort();
    given.powers.dedup();
    given.targets.sort();
    given.targets.dedup();
    given
        .folders
        .sort_by(|one, other| one.path.cmp(&other.path));
    given.folders.dedup();
    if let Some(Servers::These(mut named)) = given.servers.read() {
        named.sort();
        named.dedup();
        given.servers = Open::of(&Servers::These(named));
    }
    given
}

fn unheld<T: PartialEq + Clone>(held: &[T], asked: &[T]) -> Vec<T> {
    let new = asked.iter().filter(|each| !held.contains(each));
    new.cloned().collect()
}

/// Every one a kind that this code has no name for is none.
fn named(servers: Option<Servers>) -> Vec<String> {
    match servers {
        Some(Servers::These(named)) => named,
        Some(Servers::Every) | None => Vec::new(),
    }
}

fn calls_every(given: &Given) -> bool {
    given.servers.read() == Some(Servers::Every)
}

fn calls(given: &Given, server: &str) -> bool {
    server.parse().is_ok_and(|server| given.calls(server))
}

/// Refused where a part of it is something else than the card its owner reads would show it as.
pub fn shows_whole(given: &Given) -> Result<(), Error> {
    let mut paths = given.folders.iter().map(|folder| &folder.path);
    if let Some(path) = paths.find(|path| *path != "/" && !is_whole(path)) {
        return Err(invalid(format!(
            "{path:?} is no whole path: a folder starts with / and goes down folder by folder, with no . or .. and nothing empty on the way"
        )));
    }
    let Some(servers) = given.servers.read() else {
        return Err(invalid(
            "servers names a kind that this network's halo doesn't know: name each by its address, or every",
        ));
    };
    let servers = named(Some(servers));
    if let Some(server) = servers.iter().find(|server| !is_inside(server)) {
        return Err(invalid(format!(
            "{server:?} is no server inside a computer: name it by its loopback address and port, like 127.0.0.1:8080"
        )));
    }
    let folders = given.folders.iter().map(|folder| &folder.path);
    let mut said = folders.chain(&given.targets);
    if let Some(hiding) = said.find(|said| !shows(said)) {
        return Err(invalid(format!(
            "{hiding:?} holds a character that would not show on the card its owner lets it by"
        )));
    }
    let names_a_program = |target: &&String| (1..=MAX_NAME).contains(&target.len());
    match given.targets.iter().find(|target| !names_a_program(target)) {
        Some(target) => Err(invalid(format!("{target:?} is the name of no program"))),
        None => Ok(()),
    }
}

fn is_inside(server: &str) -> bool {
    let place: Option<SocketAddr> = server.parse().ok();
    place.is_some_and(|place| {
        place.ip().is_loopback() && place.port() != 0 && place.to_string() == server
    })
}

/// `Op::PlaceWithin` for the computer whose key is `node`, as whoever asks its owner for it writes it.
pub fn placing_within(node: &str, program: &str, gives: &Given, callers: &Callers) -> String {
    let powers: Vec<&str> = gives.powers.iter().map(|power| power.as_str()).collect();
    let folders = gives
        .folders
        .iter()
        .map(|Opened { path, writable }| format!(r#"{{"path":{path:?},"writable":{writable}}}"#));
    let folders = folders.collect::<Vec<_>>().join(",");
    let servers = match gives.servers.read() {
        Some(Servers::Every) => r#""every""#.to_owned(),
        servers => format!(r#"{{"these":{:?}}}"#, named(servers)),
    };
    let targets = &gives.targets;
    let callers = callers.said();
    format!(
        r#"{{"place_within":{{"node":"{node}","program":"{program}","gives":{{"powers":{powers:?},"targets":{targets:?},"folders":[{folders}],"servers":{servers}}},"callers":{callers}}}}}"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use Capability::*;

    fn opened(path: &str, writable: bool) -> Opened {
        Opened {
            path: path.into(),
            writable,
        }
    }

    fn servers(each: &[&str]) -> Open<Servers> {
        let each = each.iter().map(|each| (*each).to_owned());
        Open::of(&Servers::These(each.collect()))
    }

    fn builds() -> Given {
        Given {
            powers: vec![Process, Submit, Loopback],
            targets: vec!["blobs".into()],
            folders: vec![opened("/srv/out", true), opened("/srv/tools", false)],
            servers: servers(&["127.0.0.1:8080", "127.0.0.1:9000"]),
        }
    }

    #[test]
    fn what_is_added_covers_what_was_there_and_nothing_is_said_twice() {
        let more = Given {
            powers: vec![Process, Upload],
            targets: vec!["blobs".into(), "calendar".into()],
            folders: vec![opened("/srv", false)],
            servers: servers(&["127.0.0.1:8080", "[::1]:9000"]),
        };
        let both = with(builds(), &more);
        assert_eq!(both.powers, [Process, Submit, Loopback, Upload]);
        assert_eq!(both.targets, ["blobs", "calendar"]);
        assert_eq!(
            both.folders,
            [opened("/srv", false), opened("/srv/out", true)]
        );
        assert!(is_nothing(&beyond(&both, &more)) & is_nothing(&beyond(&both, &builds())));
        assert_eq!(with(both.clone(), &more), both);
        let every = Given {
            servers: Open::of(&Servers::Every),
            ..Given::default()
        };
        assert_eq!(beyond(&both, &every), every);
        assert!(is_nothing(&beyond(&with(both, &every), &more)));
    }

    #[test]
    fn what_a_power_opened_goes_with_it() {
        let taken = |powers: &[Capability]| {
            let powers = powers.to_vec();
            without(
                builds(),
                &Given {
                    powers,
                    ..Given::default()
                },
            )
        };
        assert_eq!(taken(&[Process]).folders, []);
        assert_eq!(taken(&[Submit]).targets, Vec::<String>::new());
        assert_eq!(taken(&[Loopback]).servers, Open::default());
        assert_eq!(taken(&[Process, Submit, Loopback]), Given::default());
    }

    #[test]
    fn a_folder_goes_with_all_in_it_and_stays_where_a_wider_one_holds_it() {
        let folder = |path, writable| Given {
            folders: vec![opened(path, writable)],
            ..Given::default()
        };
        assert_eq!(without(builds(), &folder("/srv", false)).folders, []);
        let left = without(builds(), &folder("/srv/out", false));
        assert_eq!(left.folders, [opened("/srv/tools", false)]);
        assert_eq!(without(builds(), &folder("/srv/out/r1", true)), builds());
    }

    #[test]
    fn it_names_whole_paths_servers_inside_and_only_what_shows() {
        shows_whole(&builds()).unwrap();
        shows_whole(&Given {
            folders: vec![opened("/", false)],
            ..Given::default()
        })
        .unwrap();
        for path in ["srv", "", "/srv/", "/srv/../etc", "/srv\u{202e}"] {
            let given = Given {
                folders: vec![opened(path, false)],
                ..Given::default()
            };
            shows_whole(&given).unwrap_err();
        }
        for server in [
            "192.168.1.9:80",
            "127.0.0.1",
            "127.0.0.1:0",
            "localhost:80",
            "127.0.0.1:080",
        ] {
            let given = Given {
                servers: servers(&[server]),
                ..Given::default()
            };
            shows_whole(&given).unwrap_err();
        }
        for target in ["", "blobs\n"] {
            let given = Given {
                targets: vec![target.into()],
                ..Given::default()
            };
            shows_whole(&given).unwrap_err();
        }
        let unknown = Given {
            servers: Open::carried(vec![9]),
            ..Given::default()
        };
        shows_whole(&unknown).unwrap_err();
    }

    #[test]
    fn whoever_asks_an_owner_writes_the_op_whole() {
        let callers = Callers::Named(vec![7]);
        assert_eq!(
            placing_within("0a", "o/till", &builds(), &callers),
            r#"{"place_within":{"node":"0a","program":"o/till","gives":{"powers":["process", "submit", "loopback"],"targets":["blobs"],"folders":[{"path":"/srv/out","writable":true},{"path":"/srv/tools","writable":false}],"servers":{"these":["127.0.0.1:8080", "127.0.0.1:9000"]}},"callers":{"named":[7]}}}"#
        );
    }
}
