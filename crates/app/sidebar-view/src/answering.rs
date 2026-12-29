//! The programs that answer one question by its name, each read off the code it runs: whoever answers
//! it is asked, so a program nobody here has heard of is too, and it registers nowhere.
use std::collections::BTreeMap;

use futures::future::join_all;
use view::prelude::*;
use view::schema::{self, Part};

/// The programs that answer, each with how it is asked; short where one that may answer was not read.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Answering {
    pub(crate) programs: BTreeMap<String, Part>,
    pub(crate) is_short: bool,
}

pub(crate) async fn answering(host: Host, query: &'static str) -> Result<Answering, Error> {
    let (_, running, _) = host.query(programs_contract::ask::Roster).await?;
    let read = running.into_iter().map(|entry| {
        let host = host.clone();
        async move {
            let part = schema::part_in(&host, &entry.program, entry.code, query).await;
            (entry.program, part)
        }
    });
    let mut answering = Answering::default();
    for (program, part) in join_all(read).await {
        match part {
            Ok(Some(part)) => {
                answering.programs.insert(program, part);
            }
            Ok(None) => {}
            Err(_) => answering.is_short = true,
        }
    }
    Ok(answering)
}
