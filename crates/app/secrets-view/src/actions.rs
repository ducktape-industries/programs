//! What each press does: the secrets program's ops for refs and access, ownership's for who a
//! policy lists, and `vault.call` for every value, version and usage line.
use serde::Deserialize;
use serde_json::{Value, json};
use view::prelude::*;

use crate::{Opened, Permission, Secret, Secrets, Sheet, Used, Version};

const GENERATED: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789-_.!@#%^*";
pub(crate) const GENERATED_LENGTH: u32 = 24;

async fn vault(host: Host, request: Value) -> Result<Value, Error> {
    let said = host.ask::<VaultCall>(request.to_string()).await?;
    serde_json::from_str(&said)
        .map_err(|why| malformed(format!("the vault gateway's answer did not read: {why}")))
}

fn malformed(what: String) -> Error {
    Error::new("malformed_reply", what)
}

async fn value_of(host: Host, owner: u64, name: String) -> Result<String, Error> {
    let said = vault(
        host,
        json!({ "route": "read", "owner": owner, "name": name }),
    )
    .await?;
    let encoded = said["value"]
        .as_str()
        .ok_or_else(|| malformed("the vault gateway answered a read with no value".into()))?;
    let bytes = base64_decoded(encoded)
        .ok_or_else(|| malformed("the vault gateway's value is not base64".into()))?;
    String::from_utf8(bytes).map_err(|_| malformed("the secret's value is not text".into()))
}

pub(crate) fn generated(random: &[u8]) -> String {
    random
        .iter()
        .map(|byte| GENERATED[*byte as usize % GENERATED.len()] as char)
        .collect()
}

pub(crate) fn base64_decoded(text: &str) -> Option<Vec<u8>> {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bits: u32 = 0;
    let mut held = 0;
    let mut out = Vec::new();
    for byte in text.bytes().filter(|byte| *byte != b'=') {
        let value = ALPHABET.iter().position(|known| *known == byte)? as u32;
        bits = (bits << 6) | value;
        held += 6;
        if held >= 8 {
            held -= 8;
            out.push((bits >> held) as u8);
        }
    }
    Some(out)
}

pub(crate) fn base64_encoded(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let word = chunk
            .iter()
            .fold(0u32, |word, byte| (word << 8) | *byte as u32)
            << (8 * (3 - chunk.len()));
        for at in 0..4 {
            let shown = at <= chunk.len();
            match shown {
                true => out.push(ALPHABET[((word >> (18 - 6 * at)) & 63) as usize] as char),
                false => out.push('='),
            }
        }
    }
    out
}

fn secret_of(row: secrets::RefRow) -> Secret {
    Secret {
        owner: row.owner,
        name: row.name,
        label: row.secret.label,
        key: matches!(row.secret.kind, secrets::SecretKind::Key(_)),
        read: row.secret.access.read,
        sign: row.secret.access.sign,
        inject: row.secret.access.inject,
        may: Permission::ALL
            .iter()
            .map(|permission| permission.said().to_owned())
            .collect(),
    }
}

async fn mine_all_pages(host: Host, me: Option<u64>) -> Result<Vec<Secret>, Error> {
    let Some(owner) = me else {
        return Ok(Vec::new());
    };
    let rows = host
        .query_all(|after| secrets::ask::Refs {
            owner,
            page: secrets::PageRequest { after, limit: None },
        })
        .await?;
    Ok(rows.into_iter().map(secret_of).collect())
}

#[derive(Deserialize)]
struct SharedItem {
    owner: u64,
    name: String,
    label: String,
    key: bool,
    may: Vec<String>,
}

#[derive(Deserialize)]
struct SharedPage {
    items: Vec<SharedItem>,
    next: Option<String>,
}

async fn shared_all_pages(host: Host, me: Option<u64>) -> Result<Vec<Secret>, Error> {
    if me.is_none() {
        return Ok(Vec::new());
    }
    let mut shared = Vec::new();
    let mut after = None;
    loop {
        let said = vault(host.clone(), json!({ "route": "shared", "after": after })).await?;
        let page: SharedPage = serde_json::from_value(said).map_err(|why| {
            malformed(format!(
                "the vault gateway's shared page did not read: {why}"
            ))
        })?;
        shared.extend(page.items.into_iter().map(|item| Secret {
            owner: item.owner,
            name: item.name,
            label: item.label,
            key: item.key,
            read: None,
            sign: None,
            inject: None,
            may: item.may,
        }));
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(shared),
        }
    }
}

async fn opened_facts(host: Host, owner: u64, name: String, owned: bool) -> Opened {
    let named = json!({ "owner": owner, "name": name });
    let mut opened = Opened {
        owner,
        name: name.clone(),
        ..Opened::default()
    };
    let mut versions = named.clone();
    versions["route"] = json!("versions");
    match vault(host.clone(), versions).await {
        Ok(said) => {
            let listed = said["versions"]
                .as_array()
                .or(said["keys"].as_array())
                .cloned()
                .unwrap_or_default();
            opened.versions = listed
                .iter()
                .map(|version| Version {
                    version: version["version"].as_u64().unwrap_or_default(),
                    created: version["created"].as_str().unwrap_or_default().to_owned(),
                })
                .collect();
        }
        Err(refusal) => opened.failed = Some(design::sentence(&refusal)),
    }
    if owned {
        let mut log = named;
        log["route"] = json!("log");
        if let Ok(said) = vault(host, log).await {
            opened.used = said["used"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|used| Used {
                    time: used["time"].as_u64().unwrap_or_default(),
                    account: used["account"].as_u64().unwrap_or_default(),
                    route: used["route"].as_str().unwrap_or_default().to_owned(),
                    outcome: used["outcome"].as_str().unwrap_or_default().to_owned(),
                })
                .collect();
        }
    }
    opened
}

pub(crate) fn listed_with(policy: Option<ownership::Policy>, account: u64) -> ownership::Writers {
    let party = ownership::Party::Account(account);
    match policy.map(|policy| policy.write) {
        Some(ownership::Writers::Anyone) => ownership::Writers::Anyone,
        Some(ownership::Writers::Listed(mut listed)) => {
            if !listed.contains(&party) {
                listed.push(party);
            }
            ownership::Writers::Listed(listed)
        }
        Some(ownership::Writers::Owner) | None => ownership::Writers::Listed(vec![party]),
    }
}

async fn shared_with(
    host: Host,
    secret: Secret,
    account: u64,
    permissions: Vec<Permission>,
) -> Result<(), Error> {
    let mut access = secret.access();
    for permission in permissions {
        match permission.of(&access) {
            Some(policy) => {
                let held = host.query(ownership::ask::Policy { id: policy }).await?;
                let name = held
                    .as_ref()
                    .map(|policy| policy.name.clone())
                    .unwrap_or_default();
                let edit = ownership::Op::Edit {
                    policy,
                    name,
                    write: listed_with(held, account),
                };
                submitted(&host.ask::<Submit<ownership::Ownership>>(edit).await)?;
            }
            None => {
                let create = ownership::Op::Create {
                    name: format!("secret {} {}", secret.name, permission.said()),
                    write: listed_with(None, account),
                };
                let made = submitted(&host.ask::<Submit<ownership::Ownership>>(create).await)?;
                let policy = abi::decode::<u64>(&made).map_err(|_| {
                    Error::new(
                        "malformed_reply",
                        "ownership made a policy but its id did not read",
                    )
                })?;
                permission.set(&mut access, Some(policy));
            }
        }
    }
    let set = secrets::Op::SetAccess {
        name: secret.name.clone(),
        access,
    };
    submitted(&host.ask::<Submit<secrets::Secrets>>(set).await)?;
    let offer = secrets::Op::Offer {
        name: secret.name,
        accounts: vec![account],
    };
    submitted(&host.ask::<Submit<secrets::Secrets>>(offer).await)?;
    Ok(())
}

fn submitted(answer: &Result<Submitted, Error>) -> Result<Vec<u8>, Error> {
    match answer {
        Ok(Submitted::Applied { output, .. }) => Ok(output.clone()),
        Ok(Submitted::Refused { refusal, .. }) => Err(refusal.clone()),
        Ok(Submitted::InDoubt { .. }) => Ok(Vec::new()),
        Err(refusal) => Err(refusal.clone()),
    }
}

impl Secrets {
    pub(crate) fn reread(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.mine,
            |view, cx| mine_all_pages(cx.host(), view.me),
            Self::reread,
        );
        cx.reread(
            self,
            |view| &mut view.shared,
            |view, cx| shared_all_pages(cx.host(), view.me),
            Self::reread,
        );
    }

    pub(crate) fn owned(&self, owner: u64) -> bool {
        self.me == Some(owner)
    }

    pub(crate) fn opened_secret(&self) -> Option<Secret> {
        let opened = self.opened.as_ref()?;
        let mine = self.mine.ready().into_iter().flatten();
        let shared = self.shared.ready().into_iter().flatten();
        mine.chain(shared)
            .find(|secret| {
                (secret.owner, secret.name.as_str()) == (opened.owner, opened.name.as_str())
            })
            .cloned()
    }

    pub(crate) fn open(&mut self, owner: u64, name: String, cx: &mut Context<Self>) {
        self.opened = Some(Opened {
            owner,
            name: name.clone(),
            ..Opened::default()
        });
        let owned = self.owned(owner);
        let facts = opened_facts(cx.host(), owner, name, owned);
        self.busy = Some(cx.land(
            async move { Ok(facts.await) },
            |view, opened: Result<Opened, Error>, cx| {
                view.busy = None;
                let Ok(opened) = opened else {
                    return;
                };
                let still_open = view
                    .opened
                    .as_ref()
                    .map(|open| (open.owner, open.name.clone()))
                    == Some((opened.owner, opened.name.clone()));
                if still_open {
                    view.opened = Some(opened);
                }
                cx.notify();
            },
        ));
        cx.notify();
    }

    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
        self.opened = None;
        cx.notify();
    }

    pub(crate) fn reveal(&mut self, cx: &mut Context<Self>) {
        let Some(opened) = &self.opened else {
            return;
        };
        if opened.revealed.is_some() {
            if let Some(opened) = &mut self.opened {
                opened.revealed = None;
            }
            cx.notify();
            return;
        }
        let read = value_of(cx.host(), opened.owner, opened.name.clone());
        self.busy = Some(cx.land(read, |view, value, cx| {
            view.busy = None;
            if let Some(opened) = &mut view.opened {
                match value {
                    Ok(value) => opened.revealed = Some(value),
                    Err(refusal) => opened.failed = Some(design::sentence(&refusal)),
                }
            }
            cx.notify();
        }));
        cx.notify();
    }

    pub(crate) fn copy(&mut self, cx: &mut Context<Self>) {
        let Some(opened) = &self.opened else {
            return;
        };
        let host = cx.host();
        let read = value_of(host.clone(), opened.owner, opened.name.clone());
        let copied = async move {
            let value = read.await?;
            host.ask::<ClipboardWrite>(value).await
        };
        self.busy = Some(cx.land(copied, |view, copied, cx| {
            view.busy = None;
            if let (Err(refusal), Some(opened)) = (copied, &mut view.opened) {
                opened.failed = Some(design::sentence(&refusal));
            }
            cx.notify();
        }));
    }

    pub(crate) fn show(&mut self, sheet: Sheet, cx: &mut Context<Self>) {
        self.failed = None;
        self.sheet = Some(sheet);
        self.value.reset("");
        if sheet == Sheet::Add {
            self.name.reset("");
            self.label.reset("");
        }
        if sheet == Sheet::Share {
            self.account.reset("");
            self.sharing = vec![Permission::Read];
        }
        cx.notify();
    }

    pub(crate) fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.sheet = None;
        cx.notify();
    }

    pub(crate) fn toggle(&mut self, permission: Permission, cx: &mut Context<Self>) {
        match self.sharing.iter().position(|chosen| *chosen == permission) {
            Some(at) => {
                self.sharing.remove(at);
            }
            None => self.sharing.push(permission),
        }
        cx.notify();
    }

    pub(crate) fn generate(&mut self, cx: &mut Context<Self>) {
        let random = cx.host().ask::<HostRandom>(GENERATED_LENGTH);
        self.busy = Some(cx.land(random, |view, random, cx| {
            view.busy = None;
            match random {
                Ok(random) => view.value.reset(generated(&random)),
                Err(refusal) => view.failed = Some(design::sentence(&refusal)),
            }
            cx.notify();
        }));
    }

    pub(crate) fn add(&mut self, cx: &mut Context<Self>) {
        let name = self.name.text().trim().to_owned();
        let value = self.value.text().to_owned();
        let label = match self.label.text().trim() {
            "" => name.clone(),
            label => label.to_owned(),
        };
        if name.is_empty() {
            self.failed = Some("Name the secret.".into());
            cx.notify();
            return;
        }
        let (host, me) = (cx.host(), self.me);
        let added = async move {
            let owner = me
                .ok_or_else(|| Error::new("session_locked", "Unlock your key to keep a secret."))?;
            let create = secrets::Op::Create {
                name: name.clone(),
                kind: secrets::SecretKind::Value,
                label,
                access: secrets::Access::default(),
            };
            submitted(&host.ask::<Submit<secrets::Secrets>>(create).await)?;
            let put = json!({ "route": "put", "owner": owner, "name": name, "value": base64_encoded(value.as_bytes()) });
            vault(host, put).await.map(|_| ())
        };
        self.landed_sheet(added, cx);
    }

    pub(crate) fn rotate(&mut self, cx: &mut Context<Self>) {
        let Some(opened) = self.opened.clone() else {
            return;
        };
        let value = self.value.text().to_owned();
        let put = json!({ "route": "put", "owner": opened.owner, "name": opened.name, "value": base64_encoded(value.as_bytes()) });
        let rotated = vault(cx.host(), put);
        self.landed_sheet(async move { rotated.await.map(|_| ()) }, cx);
    }

    pub(crate) fn share(&mut self, cx: &mut Context<Self>) {
        let Some(secret) = self.opened_secret() else {
            return;
        };
        let Ok(account) = self.account.text().trim().parse::<u64>() else {
            self.failed = Some("Give the account's number.".into());
            cx.notify();
            return;
        };
        if self.sharing.is_empty() {
            self.failed = Some("Choose what they may do.".into());
            cx.notify();
            return;
        }
        let shared = shared_with(cx.host(), secret, account, self.sharing.clone());
        self.landed_sheet(shared, cx);
    }

    pub(crate) fn remove(&mut self, cx: &mut Context<Self>) {
        let Some(opened) = self.opened.clone() else {
            return;
        };
        let host = cx.host();
        let removed = async move {
            let remove = secrets::Op::Remove {
                name: opened.name.clone(),
            };
            submitted(&host.ask::<Submit<secrets::Secrets>>(remove).await)?;
            vault(
                host,
                json!({ "route": "destroy", "owner": opened.owner, "name": opened.name }),
            )
            .await
            .map(|_| ())
        };
        self.busy = Some(cx.land(removed, |view, removed, cx| {
            view.busy = None;
            match removed {
                Ok(()) => {
                    view.opened = None;
                    view.reread(cx);
                }
                Err(refusal) => {
                    if let Some(opened) = &mut view.opened {
                        opened.failed = Some(design::sentence(&refusal));
                    }
                }
            }
            cx.notify();
        }));
    }

    fn landed_sheet(
        &mut self,
        work: impl std::future::Future<Output = Result<(), Error>> + 'static,
        cx: &mut Context<Self>,
    ) {
        self.failed = None;
        self.busy = Some(cx.land(work, |view, done, cx| {
            view.busy = None;
            match done {
                Ok(()) => {
                    view.sheet = None;
                    view.value.reset("");
                    view.reread(cx);
                    if let Some(opened) = view.opened.clone() {
                        view.open(opened.owner, opened.name, cx);
                    }
                }
                Err(refusal) => view.failed = Some(design::sentence(&refusal)),
            }
            cx.notify();
        }));
        cx.notify();
    }
}
