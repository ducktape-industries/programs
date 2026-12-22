//! What an announced step says happened, read from its announcer's own event: a linked change's as
//! forge tells it and a post as conversations does, in the words older steps already keep, so one
//! row draws both. A step of any other program, or at another address, keeps its announced line.
use ::task_contract::{Happened, Step, What};
use forge_contract::{Verdict, Watched};
use view::prelude::*;
use view::renamed::Names;

fn word(verdict: &Verdict) -> &'static str {
    match verdict {
        Verdict::Approve => "approve",
        Verdict::Comment => "comment",
        Verdict::RequestChanges => "request changes",
    }
}

fn names(link: Option<&str>, repo: &str, n: u64) -> bool {
    let link = link.and_then(|link| ducklink::Link::parse(link).ok());
    let change = link.and_then(|link| forge_contract::change_link(&link.tail));
    change == Some((repo.to_owned(), n))
}

fn forged(link: Option<&str>, event: &[u8]) -> Option<Happened> {
    let (repo, n, happened) = match conversations_contract::frame::decode::<Watched>(event)? {
        Watched::Status { commit, status, .. } => {
            return Some(Happened::Checked {
                commit,
                context: status.context,
                state: status.state.word().to_owned(),
            });
        }
        Watched::Opened { repo, n, head, .. } => (repo, n, Happened::Opened { head }),
        Watched::Head { repo, n, head, .. } => (repo, n, Happened::Pushed { head }),
        Watched::Merged { repo, n, oid, .. } => (repo, n, Happened::Merged { commit: oid }),
        Watched::Closed { repo, n, .. } => (repo, n, Happened::Closed),
        Watched::Reviewed {
            repo,
            n,
            id,
            verdict,
            ..
        } => {
            let verdict = word(&verdict).to_owned();
            (repo, n, Happened::Review { id, verdict })
        }
        _ => return None,
    };
    names(link, &repo, n).then_some(happened)
}

fn said(event: &[u8]) -> Option<Happened> {
    let posted = conversations_contract::frame::decode::<conversations_contract::Posted>(event)?;
    Some(Happened::Said {
        seq: posted.seq,
        thread: posted.thread,
    })
}

async fn by(names: &mut Names, host: &Host, program: &str, other: &str) -> bool {
    names.same(host, program, other).await.unwrap_or(false)
}

pub(crate) async fn known(host: &Host, mut steps: Vec<Step>) -> Vec<Step> {
    let mut names = Names::default();
    for step in &mut steps {
        let What::Happened { link, happened } = &mut step.what else {
            continue;
        };
        let Happened::Announced {
            address,
            kind,
            event,
            ..
        } = &*happened
        else {
            continue;
        };
        let Some((program, _)) = ducklink::parts(address) else {
            continue;
        };
        let by_forge = by(&mut names, host, &program, forge_contract::PROGRAM).await;
        let by_conversations =
            by(&mut names, host, &program, conversations_contract::PROGRAM).await;
        let posted = kind == conversations_contract::POSTED_KIND;
        let known = match (by_forge, by_conversations, posted) {
            (true, _, _) => forged(link.as_deref(), event),
            (_, true, true) => said(event),
            _ => None,
        };
        if let Some(known) = known {
            *happened = known;
        }
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changes_event_is_read_through_the_link_that_names_the_change_alone() {
        let merged = conversations::frame::encode(&Watched::Merged {
            repo: "programs".into(),
            n: 1490,
            oid: "dd75c25e1f04".into(),
            by: conversations::Principal::Account(21),
        });
        let on = |link: &str| forged(Some(link), &merged);
        let commit = "dd75c25e1f04".to_owned();
        assert_eq!(
            on("duck://duckpond-725bcad1/forge/programs/change/1490"),
            Some(Happened::Merged { commit })
        );
        assert_eq!(
            on("duck://duckpond-725bcad1/forge/programs"),
            None,
            "a repository's row says which of its changes merged"
        );
    }
}
