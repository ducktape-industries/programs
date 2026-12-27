//! The recipes every network has: services anyone may read without signing in, and the plain forms
//! an address is recognised by where no recipe names it.
use crate::recipe::{Form, Next, Over, Parts, Recipe};

fn owned(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|text| (*text).to_owned()).collect()
}

fn over(at: &str, says: &[&str]) -> Option<Over> {
    Some(Over {
        at: at.to_owned(),
        says: owned(says),
    })
}

struct Known<'a> {
    name: &'a str,
    addresses: &'a [&'a str],
    read: &'a str,
    form: Form,
}

impl Known<'_> {
    fn with(self, parts: Parts) -> Recipe {
        Recipe {
            name: self.name.to_owned(),
            addresses: owned(self.addresses),
            read: self.read.to_owned(),
            headers: Vec::new(),
            form: self.form,
            parts,
            over: None,
            skip: None,
            since: None,
            next: None,
        }
    }
}

fn json(items: &str) -> Form {
    Form::Json {
        items: items.to_owned(),
    }
}

fn github(name: &str, page: &str, addresses: &[&str]) -> Recipe {
    let read = format!(
        "https://api.github.com/repos/{{owner}}/{{repo}}/{page}?state=all&sort=updated&direction=desc&per_page=50"
    );
    let known = Known {
        name,
        addresses,
        read: &read,
        form: json(""),
    };
    let parts = Parts {
        id: "number".into(),
        title: "title".into(),
        words: "body".into(),
        who: "user.login".into(),
        at: String::new(),
        created: "created_at".into(),
        changed: "updated_at".into(),
        state: "state".into(),
        link: "html_url".into(),
    };
    Recipe {
        headers: vec![("accept".into(), "application/vnd.github+json".into())],
        over: over("state", &["closed"]),
        next: Some(Next::LinkHeader),
        ..known.with(parts)
    }
}

fn github_issues() -> Recipe {
    let addresses = [
        "https://github.com/{owner}/{repo}/issues",
        "https://github.com/{owner}/{repo}",
    ];
    Recipe {
        skip: Some("pull_request".into()),
        since: Some("since={changed}".into()),
        ..github("GitHub issues", "issues", &addresses)
    }
}

fn github_pull_requests() -> Recipe {
    let addresses = ["https://github.com/{owner}/{repo}/pulls"];
    github("GitHub pull requests", "pulls", &addresses)
}

fn gitlab_issues() -> Recipe {
    let known = Known {
        name: "GitLab issues",
        addresses: &[
            "https://gitlab.com/{owner}/{project}/-/issues",
            "https://gitlab.com/{owner}/{project}",
        ],
        read: "https://gitlab.com/api/v4/projects/{owner}%2F{project}/issues?order_by=updated_at&sort=desc&per_page=50",
        form: json(""),
    };
    let parts = Parts {
        id: "iid".into(),
        title: "title".into(),
        words: "description".into(),
        who: "author.username".into(),
        at: "due_date".into(),
        created: "created_at".into(),
        changed: "updated_at".into(),
        state: "state".into(),
        link: "web_url".into(),
    };
    Recipe {
        over: over("state", &["closed"]),
        since: Some("updated_after={changed}".into()),
        next: Some(Next::LinkHeader),
        ..known.with(parts)
    }
}

fn codeberg_issues() -> Recipe {
    let known = Known {
        name: "Codeberg issues",
        addresses: &[
            "https://codeberg.org/{owner}/{repo}/issues",
            "https://codeberg.org/{owner}/{repo}",
        ],
        read: "https://codeberg.org/api/v1/repos/{owner}/{repo}/issues?state=all&type=issues&limit=30",
        form: json(""),
    };
    let parts = Parts {
        id: "number".into(),
        title: "title".into(),
        words: "body".into(),
        who: "user.login".into(),
        at: "due_date".into(),
        created: "created_at".into(),
        changed: "updated_at".into(),
        state: "state".into(),
        link: "html_url".into(),
    };
    Recipe {
        over: over("state", &["closed"]),
        since: Some("since={changed}".into()),
        next: Some(Next::LinkHeader),
        ..known.with(parts)
    }
}

fn meetup_group() -> Recipe {
    let known = Known {
        name: "Meetup group",
        addresses: &[
            "https://meetup.com/{group}",
            "https://meetup.com/{group}/events",
            "https://meetup.com/{group}/events/ical",
        ],
        read: "https://www.meetup.com/{group}/events/ical/",
        form: Form::Calendar,
    };
    Recipe {
        over: cancelled(),
        ..known.with(calendar_parts())
    }
}

fn bluesky_account() -> Recipe {
    let known = Known {
        name: "Bluesky account",
        addresses: &["https://bsky.app/profile/{account}"],
        read: "https://public.api.bsky.app/xrpc/app.bsky.feed.getAuthorFeed?actor={account}&limit=30&filter=posts_no_replies",
        form: json("feed"),
    };
    let next = Next::Word {
        named: "cursor".into(),
        at: "cursor".into(),
    };
    let parts = Parts {
        id: "post.uri".into(),
        title: "post.record.text".into(),
        who: "post.author.handle".into(),
        created: "post.record.createdAt".into(),
        ..Parts::default()
    };
    Recipe {
        next: Some(next),
        ..known.with(parts)
    }
}

fn stack_overflow_questions() -> Recipe {
    let known = Known {
        name: "Stack Overflow questions",
        addresses: &["https://stackoverflow.com/questions/tagged/{tag}"],
        read: "https://api.stackexchange.com/2.3/questions?site=stackoverflow&tagged={tag}&sort=activity&order=desc&pagesize=50",
        form: json("items"),
    };
    let parts = Parts {
        id: "question_id".into(),
        title: "title".into(),
        who: "owner.display_name".into(),
        created: "creation_date".into(),
        changed: "last_activity_date".into(),
        link: "link".into(),
        ..Parts::default()
    };
    Recipe {
        over: over("is_answered", &["true"]),
        since: Some("min={changed}".into()),
        next: Some(Next::Page {
            named: "page".into(),
            first: 1,
        }),
        ..known.with(parts)
    }
}

fn zotero_group() -> Recipe {
    let known = Known {
        name: "Zotero group",
        addresses: &[
            "https://zotero.org/groups/{group}",
            "https://zotero.org/groups/{group}/{name}",
            "https://zotero.org/groups/{group}/{name}/library",
        ],
        read: "https://api.zotero.org/groups/{group}/items/top?format=json&limit=30&sort=dateModified&direction=desc",
        form: json(""),
    };
    let parts = Parts {
        id: "key".into(),
        title: "data.title|data.note|data.itemType".into(),
        words: "data.abstractNote".into(),
        who: "meta.createdByUser.username".into(),
        created: "data.dateAdded".into(),
        changed: "data.dateModified".into(),
        link: "links.alternate.href".into(),
        ..Parts::default()
    };
    Recipe {
        next: Some(Next::LinkHeader),
        ..known.with(parts)
    }
}

/// The recipes that name a service, the first that takes an address being the one it is read by.
pub fn services() -> Vec<Recipe> {
    vec![
        github_issues(),
        github_pull_requests(),
        gitlab_issues(),
        codeberg_issues(),
        meetup_group(),
        bluesky_account(),
        stack_overflow_questions(),
        zotero_group(),
    ]
}

const WHOLE: &str = "{address}";

fn plain(name: &str, form: Form) -> Known<'_> {
    Known {
        name,
        addresses: &[],
        read: WHOLE,
        form,
    }
}

fn cancelled() -> Option<Over> {
    over("STATUS", &["CANCELLED"])
}

fn calendar_parts() -> Parts {
    Parts {
        id: "ID".into(),
        title: "SUMMARY".into(),
        words: "DESCRIPTION".into(),
        who: "ORGANIZER.CN".into(),
        at: "DTSTART".into(),
        created: String::new(),
        changed: "LAST-MODIFIED".into(),
        state: "STATUS".into(),
        link: "URL".into(),
    }
}

pub fn calendar() -> Recipe {
    Recipe {
        over: cancelled(),
        ..plain("Calendar", Form::Calendar).with(calendar_parts())
    }
}

pub fn rss() -> Recipe {
    let items = "channel.item|item".to_owned();
    let parts = Parts {
        id: "guid|link".into(),
        title: "title|description".into(),
        words: "description".into(),
        who: "creator|author".into(),
        changed: "pubDate|date".into(),
        link: "link".into(),
        ..Parts::default()
    };
    plain("RSS", Form::Xml { items }).with(parts)
}

pub fn atom() -> Recipe {
    let items = "entry".to_owned();
    let parts = Parts {
        id: "id".into(),
        title: "title".into(),
        words: "summary|content".into(),
        who: "author.name".into(),
        changed: "updated|published".into(),
        link: "link.href".into(),
        ..Parts::default()
    };
    plain("Atom", Form::Xml { items }).with(parts)
}

/// A sheet with a row of names on top: the first column calls each row until a person says otherwise.
pub fn sheet(columns: &[String]) -> Option<Recipe> {
    let first = columns.first()?;
    let parts = Parts {
        id: first.clone(),
        title: first.clone(),
        words: columns.get(1).cloned().unwrap_or_default(),
        ..Parts::default()
    };
    Some(plain("Sheet", Form::Csv).with(parts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_recipe_can_read_and_no_two_are_called_alike() {
        let all = services();
        for recipe in &all {
            assert_eq!(recipe.lacks(), None, "{}", recipe.name);
        }
        let mut names: Vec<&str> = all.iter().map(|recipe| recipe.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all.len());
    }

    #[test]
    fn an_address_people_paste_is_read_by_its_service() {
        for (pasted, name) in [
            ("github.com/outline/outline", "GitHub issues"),
            ("github.com/outline/outline/pulls", "GitHub pull requests"),
            (
                "https://gitlab.com/gitlab-org/cli/-/issues",
                "GitLab issues",
            ),
            (
                "https://www.meetup.com/hackland-makerspace/",
                "Meetup group",
            ),
            ("https://bsky.app/profile/bsky.app", "Bluesky account"),
            (
                "https://www.zotero.org/groups/2205533/mine/library",
                "Zotero group",
            ),
        ] {
            let read_by = services()
                .into_iter()
                .find(|recipe| recipe.takes(pasted).is_some());
            assert_eq!(read_by.map(|recipe| recipe.name).as_deref(), Some(name));
        }
    }
}
