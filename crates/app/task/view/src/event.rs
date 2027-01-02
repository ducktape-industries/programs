//! What an announced step says happened, read from its announcer's own event: a linked change's as
//! the program that keeps the code tells it and a post as the program of conversations does, in the
//! words older steps already keep, so one row draws both. A step of any other program, or at another
//! address, keeps its announced line.
use ::task_contract::{Happened, Step, What};
use forge_trait::{Verdict, Watched, change_link};
use view::prelude::*;
use view::renamed::Names;

fn word(verdict: &Verdict) -> &'static str {
    match verdict {
        Verdict::Approve => "approve",
        Verdict::Comment => "comment",
        Verdict::RequestChanges => "request_changes",
    }
}

fn names(link: Option<&str>, repo: &str, n: u64) -> bool {
    let link = link.and_then(|link| ducklink::Link::parse(link).ok());
    let change = link.and_then(|link| change_link(&link.tail));
    change == Some((repo.to_owned(), n))
}

fn coded(link: Option<&str>, event: &[u8]) -> Option<Happened> {
    let (repo, n, happened) = match conversation::frame::decode::<Watched>(event)? {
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
    let posted = conversation::frame::decode::<messaging_trait::Posted>(event)?;
    Some(Happened::Said {
        seq: posted.seq,
        thread: posted.thread,
    })
}

async fn by(names: &mut Names, host: &Host, program: &str, other: &str) -> bool {
    names.same(host, program, other).await.unwrap_or(false)
}

pub(crate) async fn known(host: &Host, names: &mut Names, mut steps: Vec<Step>) -> Vec<Step> {
    let talks = host.seat(messaging_trait::NAME).await.unwrap_or_default();
    let code = host.seat(forge_trait::NAME).await.unwrap_or_default();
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
        let by_code = by(names, host, &program, &code).await;
        let by_talks = by(names, host, &program, &talks).await;
        let posted = kind == messaging_trait::POSTED_KIND;
        let known = match (by_code, by_talks, posted) {
            (true, _, _) => coded(link.as_deref(), event),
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
        let merged = conversation::frame::encode(&Watched::Merged {
            repo: "programs".into(),
            n: 1490,
            oid: "dd75c25e1f04".into(),
            by: messaging_trait::Principal::Account(21),
        });
        let on = |link: &str| coded(Some(link), &merged);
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
