//! Why no AI account answers what is asked here, in one sentence, and the one step that ends it: the
//! reader's own account to put back in use first, for nobody else can, then the limit that ends by
//! itself, then whose account it is, then that there is none.
use model_contract::{Kind, OutOfUse, PROGRAM, Standstill, State};
use view::prelude::*;

use crate::{Conversation, Pane};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Told {
    pub(crate) provider: String,
    pub(crate) said: String,
    pub(crate) step: String,
    pub(crate) link: Option<String>,
}

/// What the pane says of it, once a provider however many questions wait.
pub(crate) fn told(chat: &Conversation, pane: Pane, cx: &App) -> Vec<Told> {
    let standstills = crate::working::standstills(chat, pane).into_iter();
    standstills.map(|still| Told::of(chat, still, cx)).collect()
}

/// An account whose owner alone puts it back in use, by the login or key it takes.
fn is_put_back(out: &&OutOfUse) -> bool {
    matches!(out.account.kind, Kind::Grant | Kind::Key)
}

impl Told {
    fn of(chat: &Conversation, still: Standstill, cx: &App) -> Told {
        let me = chat.my_account();
        let mut out = still.out.iter().filter(is_put_back);
        let mine = out.clone().find(|out| Some(out.account.owner) == me);
        let named = &still.provider_name;
        let (said, mends) = match (mine, still.limited, out.next()) {
            (Some(mine), ..) => (yours(named, mine), Some(mine)),
            (None, Some(limit), _) => (limited(named, limit.until, cx), None),
            (None, None, Some(theirs)) => {
                let owner = chat_contract::Principal::Account(theirs.account.owner);
                let owner = chat.names().member(&owner);
                (somebodys(named, theirs, &owner), None)
            }
            (None, None, None) => (none(named, still.out.is_empty()), None),
        };
        let step = match mends.map(|mine| mine.account.kind) {
            None | Some(Kind::None) => says!("Add an account", "계정 추가"),
            Some(Kind::Grant) => says!("Sign in again", "다시 로그인"),
            Some(Kind::Key) => says!("Enter a new key", "새 키 입력"),
        };
        let account = mends.map(|mine| mine.account.name.as_str());
        let path: Vec<&str> = [still.provider.as_str()]
            .into_iter()
            .chain(account)
            .collect();
        Told {
            link: ducklink::mint(&chat.session.chain_id, PROGRAM, &path),
            provider: still.provider.clone(),
            step: step.to_owned(),
            said,
        }
    }
}

fn is_running_nowhere(out: &OutOfUse) -> bool {
    matches!(out.account.state, State::Failed(_))
}

fn yours(provider: &str, mine: &OutOfUse) -> String {
    match (mine.account.kind, is_running_nowhere(mine)) {
        (Kind::Grant, false) => says!(
            format!("Your {provider} account is signed out. Agents answer once you sign in again."),
            format!("내 {provider} 계정이 로그아웃됐습니다. 다시 로그인하면 에이전트가 답합니다.")
        ),
        (Kind::Grant, true) => says!(
            format!("Your {provider} account isn’t running. Agents answer once you sign in again."),
            format!("내 {provider} 계정이 작동하지 않습니다. 다시 로그인하면 에이전트가 답합니다.")
        ),
        (_, false) => says!(
            format!("{provider} refused your key. Agents answer once you enter a new one."),
            format!("{provider}에서 내 키를 거절했습니다. 새 키를 입력하면 에이전트가 답합니다.")
        ),
        (_, true) => says!(
            format!("Your {provider} key isn’t running. Agents answer once you enter it again."),
            format!("내 {provider} 키가 작동하지 않습니다. 다시 입력하면 에이전트가 답합니다.")
        ),
    }
}

fn somebodys(provider: &str, theirs: &OutOfUse, owner: &str) -> String {
    match (theirs.account.kind, is_running_nowhere(theirs)) {
        (Kind::Grant, false) => says!(
            format!(
                "{owner}’s {provider} account is signed out. Agents answer once it’s signed in again."
            ),
            format!(
                "{owner}의 {provider} 계정이 로그아웃됐습니다. 다시 로그인되면 에이전트가 답합니다."
            )
        ),
        (_, true) => says!(
            format!(
                "{owner}’s {provider} account isn’t running. Agents answer once it runs again."
            ),
            format!(
                "{owner}의 {provider} 계정이 작동하지 않습니다. 다시 작동하면 에이전트가 답합니다."
            )
        ),
        (_, false) => says!(
            format!("{provider} refused {owner}’s key. Agents answer once it’s replaced."),
            format!(
                "{provider}에서 {owner}의 키를 거절했습니다. 새 키로 바뀌면 에이전트가 답합니다."
            )
        ),
    }
}

fn limited(provider: &str, until: Option<u64>, cx: &App) -> String {
    let until = until.map(|until| {
        let said = cx.timed(move |now| design::moment(until, now));
        said.unwrap_or_else(|| design::moment(until, 0))
    });
    match until {
        Some(until) => says!(
            format!("{provider}’s usage limit is reached. Agents answer after {until}."),
            format!("{provider} 사용 한도에 도달했습니다. {until} 이후에 에이전트가 답합니다.")
        ),
        None => says!(
            format!("{provider}’s usage limit is reached. Agents answer once it resets."),
            format!("{provider} 사용 한도에 도달했습니다. 한도가 풀리면 에이전트가 답합니다.")
        ),
    }
}

fn none(provider: &str, has_none: bool) -> String {
    match has_none {
        true => says!(
            format!("This network has no {provider} account. Agents answer once one is added."),
            format!(
                "이 네트워크에 {provider} 계정이 없습니다. 계정을 추가하면 에이전트가 답합니다."
            )
        ),
        false => says!(
            format!("No {provider} account here works now. Agents answer once one is added."),
            format!(
                "지금 작동하는 {provider} 계정이 없습니다. 계정을 추가하면 에이전트가 답합니다."
            )
        ),
    }
}
