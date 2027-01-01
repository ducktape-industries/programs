//! The `crosspond` program, bound to the crosspond role (`crosspond_contract`): links to other
//! networks, the packets this network's accounts send over them and the relay that carries them,
//! and the light client that checks each packet another network delivers before it runs.
#[macro_use(say)]
extern crate sentence as _;

mod admit;
mod announced;
mod by_trait;
mod called;
mod confirming;
mod hosts;
mod kept;
mod light;
pub mod placed;
mod program;
mod queries;
mod rules;
mod state;
mod switch;
#[cfg(test)]
mod tests;
mod upgrade;
pub mod walk;

pub use crosspond_contract::*;
pub use program::Crosspond;
pub use queries::{Links, Relays};

sentence::sentences!();

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let network = |id: &NetworkId| field("network", Value::Hash(id.to_vec()));
    let link = |id: &LinkId| field("link", Value::count(*id));
    let deadline =
        |deadline: &Option<u64>| deadline.map(|time| field("deadline", Value::Time(time)));
    let kind = |kind: &CertificateKind| field("certificate kind", Value::Text(format!("{kind:?}")));
    let used = |roles: &[String]| Value::List(roles.iter().cloned().map(Value::Text).collect());
    let (title, fields) = match op {
        Op::Open {
            network: id,
            name,
            epoch_length,
            epoch,
            kind: signing,
            validators,
            peer,
        } => (
            format!("Open a link to {name}"),
            [
                Some(network(id)),
                peer.as_ref()
                    .map(|peer| field("its link", Value::count(*peer))),
                Some(field("epoch length", Value::count(*epoch_length))),
                Some(field("epoch", Value::count(*epoch))),
                Some(kind(signing)),
                Some(field("validators", Value::count(validators.len() as u64))),
            ]
            .into_iter()
            .flatten()
            .collect(),
        ),
        Op::Repin {
            link: id,
            epoch,
            kind: signing,
            validators,
        } => (
            "Repin the validators a link trusts".to_owned(),
            vec![
                link(id),
                field("epoch", Value::count(*epoch)),
                kind(signing),
                field("validators", Value::count(validators.len() as u64)),
            ],
        ),
        Op::Close { link: id } => ("Close a link".to_owned(), vec![link(id)]),
        Op::CloseAll => ("Close every link and shut the door".to_owned(), Vec::new()),
        Op::Decide {
            network: id,
            decision,
        } => {
            let title = match decision {
                Decision::Take { role, .. } => format!("Let a linked workspace use {role} here"),
                Decision::StopTaking { role } => {
                    format!("Let a workspace use {role} here no longer")
                }
                Decision::Part => "Close every link to a workspace".to_owned(),
            };
            (title, vec![network(id)])
        }
        Op::Hold { holder } => (
            "Hand links and ports to a holder".to_owned(),
            vec![field("holder", Value::Text(format!("{holder:?}")))],
        ),
        Op::Port { role, from } => {
            let links = from.iter().map(|id| Value::count(*id)).collect();
            let title = match from.is_empty() {
                true => format!("Close the {role} port"),
                false => format!("Open the {role} port"),
            };
            (title, vec![field("from", Value::List(links))])
        }
        Op::OpenLike { role, like } => {
            let like = like.iter().cloned().map(Value::Text).collect();
            (
                format!("Let every workspace that uses a role here use {role} too"),
                vec![field("each that uses", Value::List(like))],
            )
        }
        Op::Send {
            to,
            port,
            op,
            deadline: until,
        } => (
            format!("Send to {port} on another workspace"),
            [
                Some(link(to)),
                Some(field("op", Value::bytes(op))),
                deadline(until),
            ]
            .into_iter()
            .flatten()
            .collect(),
        ),
        Op::SendFor {
            to,
            port,
            op,
            deadline: until,
            account,
            told: _,
        } => (
            format!("Send to {port} on another workspace for account {account}"),
            [
                Some(link(to)),
                Some(field("account", Value::Account(*account))),
                Some(field("op", Value::bytes(op))),
                deadline(until),
            ]
            .into_iter()
            .flatten()
            .collect(),
        ),
        Op::Header { link: id, header } => (
            "Take another workspace's header".to_owned(),
            vec![
                link(id),
                kind(&header.kind),
                field("block", Value::bytes(&header.block)),
                field("validators", Value::count(header.validators.len() as u64)),
            ],
        ),
        Op::DeliverProven {
            link: id,
            height,
            header,
            low,
            packets,
        } => (
            format!("Deliver {} packets", packets.len()),
            [
                Some(link(id)),
                Some(field("height", Value::count(*height))),
                header
                    .as_ref()
                    .map(|header| field("header block", Value::bytes(&header.block))),
                low.as_ref()
                    .map(|low| field("acked below", Value::count(low.n))),
            ]
            .into_iter()
            .flatten()
            .collect(),
        ),
        Op::Acked { link: id, acked } => (
            format!("Take {} acks", acked.acks.len()),
            vec![link(id), field("height", Value::count(acked.height))],
        ),
        Op::Relays { link: id, relays } => (
            "Name a link's relays".to_owned(),
            vec![link(id), field("relays", Value::count(relays.len() as u64))],
        ),
        Op::Halos { halos } => (
            "Name this workspace's own halos".to_owned(),
            vec![field("halos", Value::count(halos.len() as u64))],
        ),
        Op::Join {
            network: id,
            name,
            epoch_length,
            header,
            peer,
            ..
        }
        | Op::JoinFounded {
            network: id,
            name,
            beginning: Beginning { epoch_length, .. },
            header,
            peer,
            ..
        } => (
            format!("Link {name} here on its own proof"),
            vec![
                network(id),
                field("its link", Value::count(*peer)),
                field("epoch length", Value::count(*epoch_length)),
                kind(&header.kind),
                field("validators", Value::count(header.validators.len() as u64)),
            ],
        ),
        Op::Door { door: None } => ("Shut the door to joins".to_owned(), Vec::new()),
        Op::Door {
            door: Some(Door { roles, .. }),
        }
        | Op::OpenDoor { roles, .. } => {
            let roles = roles.iter().cloned().map(Value::Text).collect();
            (
                "Open the door to workspaces that join on proof".to_owned(),
                vec![field("roles", Value::List(roles))],
            )
        }
        Op::SetDoor { door } => {
            let title = match door {
                Position::Shut => "Let no workspace connect that nobody here named",
                Position::Ask => "Ask somebody here before another workspace connects",
                Position::Open { .. } => "Let every workspace that asks connect",
            };
            let roles = match door {
                Position::Open { roles, .. } => roles.clone(),
                Position::Shut | Position::Ask => Vec::new(),
            };
            let roles: Vec<Value> = roles.into_iter().map(Value::Text).collect();
            let roles = (!roles.is_empty()).then(|| field("may use", Value::List(roles)));
            (title.to_owned(), roles.into_iter().collect())
        }
        Op::ConnectWith {
            address,
            roles,
            why,
        } => (
            "Connect with another workspace by its address".to_owned(),
            vec![
                field("address", Value::Text(address.clone())),
                field("may use here", used(roles)),
                field("why", Value::Text(why.clone())),
            ],
        ),
        Op::Accept {
            network: id, roles, ..
        } => (
            "Let another workspace connect and use apps here".to_owned(),
            vec![network(id), field("may use here", used(roles))],
        ),
        Op::Decline { network: id, .. } => (
            "Turn down what another workspace asks for".to_owned(),
            vec![network(id)],
        ),
        Op::Refuse { network: id } => ("Keep a workspace out".to_owned(), vec![network(id)]),
        Op::AskToJoin {
            network: id,
            name,
            asks,
            ..
        } => (
            format!("{name} asks to connect, by its own proof"),
            vec![network(id), field("asks to use", used(&asks.roles))],
        ),
        Op::Founded {
            network: id, name, ..
        } => (
            format!("Link to {name}, found by its address"),
            vec![network(id)],
        ),
        Op::Declined { link: id, .. } => (
            "Keep that another workspace said no".to_owned(),
            vec![link(id)],
        ),
        Op::Unreached {
            network: id, why, ..
        } => (
            "Keep why another workspace was not reached".to_owned(),
            vec![network(id), field("why", Value::Text(why.clone()))],
        ),
        Op::AskOwners { network: id, .. } => (
            "Ask whoever holds this workspace's links about another workspace".to_owned(),
            vec![network(id)],
        ),
        Op::Voted { network: id, .. } => (
            "Take how the vote about another workspace ended".to_owned(),
            vec![network(id)],
        ),
        Op::LookAgain { network: id } => (
            "Look for another workspace once more".to_owned(),
            vec![network(id)],
        ),
        Op::Confirm { link: id, peer, .. } => (
            "Confirm a link on its other end's proof".to_owned(),
            vec![link(id), field("its link", Value::count(*peer))],
        ),
        Op::Genesis { time, epoch_length } => (
            "Keep this workspace's genesis for its relay's Join".to_owned(),
            vec![
                field("genesis time", Value::Time(*time)),
                field("epoch length", Value::count(*epoch_length)),
            ],
        ),
        Op::Reach {
            network: id,
            origin,
        } => (
            "Connect to a workspace offered at setup and ask its public computer who speaks for it"
                .to_owned(),
            vec![network(id), field("origin", Value::Text(origin.clone()))],
        ),
        Op::Seek { network: id } => (
            "Try again to open the link the vote asked for".to_owned(),
            vec![network(id)],
        ),
        Op::Introduce { .. }
        | Op::Connect { .. }
        | Op::Discovered { .. }
        | Op::DiscoveryFailed { .. } => (
            "An earlier build's introduction, which this one refuses".to_owned(),
            Vec::new(),
        ),
        Op::Link { network: id } => (
            "Connect to a workspace offered at setup".to_owned(),
            vec![network(id)],
        ),
        Op::SendAbout {
            to,
            port,
            op,
            deadline: until,
            account,
            told: _,
            about,
        } => (
            format!("Send to {port} on another workspace for account {account}, with cards"),
            [
                Some(link(to)),
                Some(field("account", Value::Account(*account))),
                Some(field("about", Value::count(about.len() as u64))),
                Some(field("op", Value::bytes(op))),
                deadline(until),
            ]
            .into_iter()
            .flatten()
            .collect(),
        ),
        Op::DeliverCarded {
            link: id,
            height,
            packets,
            ..
        } => (
            format!("Deliver {} packets with their cards", packets.len()),
            vec![link(id), field("height", Value::count(*height))],
        ),
        Op::Rows { link: id, rows } => (
            "Take what another workspace's crosspond proves".to_owned(),
            [link(id), field("height", Value::count(rows.height))]
                .into_iter()
                .chain(rows.rows.iter().map(|row| {
                    let row = Place::of(&row.key).map_or_else(
                        || "a row of a later kind".to_owned(),
                        |place| place.to_string(),
                    );
                    field("proven", Value::Text(row))
                }))
                .collect(),
        ),
        Op::ServeRows { link: id, rows, .. } => (
            "Keep that another workspace's blob requests were served, as an earlier build did"
                .to_owned(),
            vec![
                link(id),
                field("requests", Value::count(rows.rows.len() as u64)),
            ],
        ),
        Op::CarryOn => (
            "Look again at the links that wait, and move crosspond's older rows on by a page"
                .to_owned(),
            Vec::new(),
        ),
        Op::DeliverPictures { link: id, pictures } => (
            format!("Bring {} pictures waiting cards name", pictures.len()),
            vec![link(id)],
        ),
        Op::PeerReads {
            link: id,
            height,
            level,
            ..
        } => (
            "Take what another workspace's crosspond reads".to_owned(),
            vec![
                link(id),
                field("height", Value::count(*height)),
                field("level", Value::count(u64::from(*level))),
            ],
        ),
        Op::Spoken { role } => (
            format!("Keep the versions of {role} this workspace speaks"),
            Vec::new(),
        ),
        Op::Heard {
            link: id,
            role,
            versions,
            height,
            ..
        } => (
            format!("Take the versions of {role} another workspace speaks"),
            vec![
                link(id),
                field("versions", Value::count(versions.len() as u64)),
                field("height", Value::count(*height)),
            ],
        ),
        Op::Offer {
            link: id,
            port,
            blobs,
        } => (
            format!(
                "Offer {} blobs to another workspace for {port}",
                blobs.len()
            ),
            vec![link(id)],
        ),
        Op::Withdraw {
            link: id,
            port,
            blobs,
        } => (
            format!("Withdraw {} blobs offered for {port}", blobs.len()),
            vec![link(id)],
        ),
        Op::Request {
            link: id,
            port,
            len,
            ..
        } => (
            format!("Ask another workspace for a blob offered for {port}"),
            vec![link(id), field("length", Value::count(*len))],
        ),
        Op::Claim { request } => (
            "Claim a blob request to fetch".to_owned(),
            vec![field("request", Value::count(*request))],
        ),
        Op::Serve {
            link: id, asking, ..
        } => (
            "Keep that another workspace's blob request was served, as an earlier build did"
                .to_owned(),
            vec![link(id), field("request", Value::count(asking.request))],
        ),
        Op::Received { request } => (
            "End a blob request as received".to_owned(),
            vec![field("request", Value::count(*request))],
        ),
        Op::Failed { request, why } => (
            "End a blob request as failed".to_owned(),
            vec![
                field("request", Value::count(*request)),
                field("why", Value::Text(why.clone())),
            ],
        ),
        Op::Cancel { request } => (
            "Cancel a blob request".to_owned(),
            vec![field("request", Value::count(*request))],
        ),
        Op::Said {
            link: id,
            role,
            versions,
        } => (
            format!(
                "Keep the versions of {role} told to another workspace, as an earlier build did"
            ),
            vec![
                link(id),
                field("versions", Value::count(versions.len() as u64)),
            ],
        ),
        Op::Unspoken { link: id, role } => (
            format!("Stop waiting to hear {role} from another workspace"),
            vec![link(id)],
        ),
        Op::Period {
            link: id,
            period: Some(period),
        } => (
            "Bound how long a link trusts a validator set".to_owned(),
            vec![link(id), field("period (ms)", Value::count(*period))],
        ),
        Op::Period {
            link: id,
            period: None,
        } => (
            "Let a link trust its validator set with no time bound".to_owned(),
            vec![link(id)],
        ),
        Op::Meet => (
            "Keep the coordinators this workspace's computers meet at, as halo names them"
                .to_owned(),
            Vec::new(),
        ),
        Op::Meets {
            link: id,
            height,
            meeting,
            ..
        } => (
            "Take the coordinators another workspace's computers meet at".to_owned(),
            vec![
                link(id),
                field("height", Value::count(*height)),
                field("coordinators", Value::count(meeting.list.len() as u64)),
            ],
        ),
        Op::Written { link: id, reported } => (
            "Keep that a letter was written, as an earlier build did".to_owned(),
            vec![
                link(id),
                field(
                    "its standing as of",
                    reported.map_or(Value::Text("none yet".into()), Value::count),
                ),
            ],
        ),
        Op::Wrote {
            link: id, letter, ..
        } => (
            "Keep the letter this halo last wrote the other end of a link".to_owned(),
            vec![link(id), field("letter", Value::Hash(letter.to_vec()))],
        ),
        Op::Letters {
            link: id,
            known,
            met,
        } => (
            match met {
                Some(_) => "Keep the letter formats another workspace's relay knows".to_owned(),
                None => "Keep that a link's ends know no letter format in common".to_owned(),
            },
            vec![
                link(id),
                field("formats known", Value::count(known.len() as u64)),
            ],
        ),
        Op::Reported {
            link: id,
            height,
            taken,
            ..
        } => (
            "Take where the other end of a link stands".to_owned(),
            vec![
                link(id),
                field("height", Value::count(*height)),
                field("next in", Value::count(taken.next_in)),
                field("lowest owed", Value::count(taken.low_out)),
            ],
        ),
        Op::Learn { link: id, role } => (
            format!("Ask another workspace what it speaks in {role}"),
            vec![link(id)],
        ),
        Op::Recorded {
            link: id,
            version,
            record,
        } => (
            "Keep the record of a protocol version another workspace speaks".to_owned(),
            vec![
                link(id),
                field("version", Value::Text(abi::hex(version.as_slice()))),
                field("bytes", Value::count(record.len() as u64)),
            ],
        ),
        Op::Stands {
            link: id,
            height,
            rows,
            ..
        } => (
            "Take how another workspace reads, meets and relays".to_owned(),
            vec![
                link(id),
                field("height", Value::count(*height)),
                field("rows", Value::count(rows.len() as u64)),
            ],
        ),
        Op::Stand { link: id } => (
            "Tell a link's other end how this workspace reads, meets and relays".to_owned(),
            vec![link(id)],
        ),
        Op::Stuck { link: id, way, why } => (
            match why {
                Some(_) => "Keep why a link's letters are stuck".to_owned(),
                None => "Keep that a link's letters go through again".to_owned(),
            },
            [
                Some(link(id)),
                Some(field("way", Value::Text(format!("{way:?}")))),
                why.as_ref()
                    .map(|why| field("why", Value::Text(why.clone()))),
            ]
            .into_iter()
            .flatten()
            .collect(),
        ),
        Op::Closed {
            link: id, height, ..
        } => (
            "Close a link its other end closed".to_owned(),
            vec![link(id), field("height", Value::count(*height))],
        ),
        Op::End { link: id } => (
            "End what a closed link still holds".to_owned(),
            vec![link(id)],
        ),
        Op::Unpaired { link: id } => (
            "Keep that no link of another workspace is paired with a closed one".to_owned(),
            vec![link(id)],
        ),
        Op::BringCard { account, .. } => (
            "Bring linked workspaces an account's new card".to_owned(),
            vec![field("account", Value::Account(*account))],
        ),
        Op::Run {
            link: id, account, ..
        } => (
            "Run a linked workspace's packet".to_owned(),
            vec![link(id), field("account", Value::Account(*account))],
        ),
        Op::Ended { link: id, .. } => {
            ("Bring a linked workspace an end".to_owned(), vec![link(id)])
        }
        Op::BringCards { link: id, .. } => (
            "Bring a linked workspace the cards that changed".to_owned(),
            vec![link(id)],
        ),
        Op::Later { message } => (
            "Answer a packet after its run ends".to_owned(),
            vec![field("message", Value::Text(message.to_string()))],
        ),
        Op::Settle { message, result } => (
            match result {
                Ok(_) => "Settle a packet as taken".to_owned(),
                Err(_) => "Settle a packet as refused".to_owned(),
            },
            vec![field("message", Value::Text(message.to_string()))],
        ),
        Op::Watch { link: id, port, .. } => (
            "Be told when a link closes".to_owned(),
            vec![link(id), field("port", Value::Text(port.clone()))],
        ),
        Op::Told { link: id, .. } => (
            "Tell another workspace the letter formats this one reads".to_owned(),
            vec![link(id)],
        ),
        Op::Unrecorded { link: id, version } => (
            "Keep that another workspace holds no record of a protocol version".to_owned(),
            vec![
                link(id),
                field("version", Value::Text(abi::hex(version.as_slice()))),
            ],
        ),
    };
    describe::Description { title, fields }
}
