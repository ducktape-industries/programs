//! Read-only resident identity, owner guard and bounded manifest inspection.
use files_contract::Node;
use view::Host;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub network: String,
    pub account: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Resident,
}
impl Role {
    pub fn path(self, name: &str) -> Result<String, String> {
        if name.trim().is_empty()
            || name == "."
            || name == ".."
            || name
                .chars()
                .any(|c| c.is_control() || matches!(c, '/' | '\\'))
        {
            return Err("Invalid resident account name".into());
        }
        Ok(format!("/home/{name}/town/resident.json"))
    }
    pub fn max_manifest_bytes(self) -> usize {
        crate::resident::MAX_MANIFEST_BYTES
    }
}

fn error(error: impl std::fmt::Display) -> String {
    error.to_string()
}
pub struct Inspected {
    pub snapshot: files_contract::BlobId,
    pub bytes: Option<Vec<u8>>,
    pub file: Option<files_contract::BlobId>,
}

/// Authoritative identity captured only at scope/identity refresh, never a
/// display name. Fields are private so callers cannot manufacture another home.
#[derive(Clone, Debug)]
pub struct Resolved {
    identity: Identity,
    role: Role,
    name: String,
}
impl Resolved {
    pub fn path(&self) -> String {
        self.role.path(&self.name).expect("validated name")
    }
    pub fn account(&self) -> u64 {
        self.identity.account
    }
    pub fn role(&self) -> Role {
        self.role
    }
}
pub async fn resolve(host: &Host, identity: &Identity, role: Role) -> Result<Resolved, String> {
    let account = host
        .query(identity_contract::ask::Get {
            number: identity.account,
        })
        .await
        .map_err(error)?
        .ok_or("Account no longer exists")?;
    if account.number != identity.account {
        return Err("Identity response does not match account".into());
    }
    if role == Role::Resident
        && !matches!(
            account.control,
            identity_contract::Control::Program {
                category: identity_contract::Category::Agent,
                life: identity_contract::Life::Active { .. }
                    | identity_contract::Life::Suspended { .. },
                ..
            }
        )
    {
        return Err("Resident must remain an active or suspended Agent".into());
    }
    if identity.account == 0 || identity.network.trim().is_empty() {
        return Err("Invalid role identity".into());
    }
    role.path(&account.card.name)
        .map_err(|e| format!("Invalid role path: {e:?}"))?;
    Ok(Resolved {
        identity: identity.clone(),
        role,
        name: account.card.name,
    })
}
#[cfg(test)]
pub async fn inspect_at(
    host: &Host,
    identity: &Identity,
    role: Role,
    at: Option<files::BlobId>,
) -> Result<Inspected, String> {
    let resolved = resolve(host, identity, role).await?;
    inspect_resolved(host, &resolved, at).await
}
/// Network-created
/// /home/<name> folders have no owner row; authoritative identity already bound
/// this home path. Town/leaf ownership must still be checked independently.
pub(crate) fn verify_home_owner(
    owner: Option<files_contract::Party>,
    account: u64,
) -> Result<(), String> {
    if account == 0 || owner.is_some_and(|owner| owner != files_contract::Party::Account(account)) {
        Err("Home owner mismatch".into())
    } else {
        Ok(())
    }
}

pub async fn inspect_resolved(
    host: &Host,
    resolved: &Resolved,
    at: Option<files_contract::BlobId>,
) -> Result<Inspected, String> {
    let identity = &resolved.identity;
    let role = resolved.role;
    let path = role
        .path(&resolved.name)
        .map_err(|e| format!("Invalid account path: {e:?}"))?;
    let home = format!("/home/{}", resolved.name);
    let town = format!("{home}/town");
    let (snapshot, entry) = host
        .query(files_contract::ask::Stat {
            path: path.clone(),
            at,
        })
        .await
        .map_err(error)?;
    if at.is_some() && snapshot != at {
        return Err("Role manifest snapshot mismatch".into());
    }
    if snapshot.is_none() {
        return Err("Resident snapshot unavailable".into());
    }
    // Check actual resolved path, not an alias. Check ancestors too, including
    // a missing leaf under a symlinked parent. Same snapshot for all file reads.
    for parent in [&home, &town] {
        let (read_at, info) = host
            .query(files_contract::ask::Stat {
                path: parent.clone(),
                at: snapshot,
            })
            .await
            .map_err(error)?;
        if read_at != snapshot {
            return Err("Resident ancestor snapshot mismatch".into());
        }
        let info = info
            .ok_or("Town resident folder is not ready; create and owner-guard it before saving")?;
        if info.path != *parent || !matches!(info.node, Node::Dir { .. }) {
            return Err("Resident ancestors must be real directories, not links".into());
        }
    }
    let home_owner = host
        .query(files_contract::ask::Owner { path: home.clone() })
        .await
        .map_err(error)?;
    verify_home_owner(home_owner, identity.account)?;
    let town_owner = host
        .query(files_contract::ask::Owner { path: town.clone() })
        .await
        .map_err(error)?;
    if town_owner != Some(files_contract::Party::Account(identity.account)) {
        return Err("Town folder owner mismatch".into());
    }
    let owner_path = if entry.is_some() {
        path.clone()
    } else {
        town.clone()
    };
    let owner = host
        .query(files_contract::ask::Owner { path: owner_path })
        .await
        .map_err(error)?;
    if owner != Some(files_contract::Party::Account(identity.account)) {
        return Err("Resident owner mismatch".into());
    }
    let guard = host
        .query(files_contract::ask::Guarded { path: path.clone() })
        .await
        .map_err(error)?
        .ok_or("Resident is unguarded; owner-guard the Town folder before saving")?;
    if !(guard == home || guard == town || guard == path) {
        return Err("Resident guard is outside this account's home".into());
    }
    let policy = host
        .query(ownership_contract::ask::Effective {
            program: files_contract::PROGRAM.into(),
            key: files_contract::guard_key(&guard),
        })
        .await
        .map_err(error)?
        .ok_or("No effective resident policy")?;
    if policy.owner != ownership_contract::Party::Account(identity.account)
        || policy.write != ownership_contract::Writers::Owner
        || policy.retired
        || policy.switched_to.is_some()
    {
        return Err("Resident requires an active owner-only guard".into());
    }
    let file = entry.as_ref().and_then(|e| {
        if let Node::File { file, .. } = e.node {
            Some(file)
        } else {
            None
        }
    });
    let manifest = match entry {
        Some(info) => {
            if info.path != path {
                return Err("Resident path is a symlink".into());
            }
            let Node::File {
                file: object,
                size,
                exec,
            } = info.node
            else {
                return Err("Resident is not a file".into());
            };
            if exec || size > role.max_manifest_bytes() as u64 {
                return Err("Resident file is executable or too large".into());
            }
            Some(manifest_bytes(host, &object, size).await?)
        }
        None => None,
    };
    Ok(Inspected {
        snapshot: snapshot.ok_or("Missing snapshot")?,
        bytes: manifest,
        file,
    })
}

async fn manifest_bytes(
    host: &Host,
    object: &files_contract::BlobId,
    size: u64,
) -> Result<Vec<u8>, String> {
    let read = view::pictures::read_blob(host, object)
        .await
        .map_err(error)?;
    let file: files_contract::FileObj = abi::decode(&read).map_err(|refusal| refusal.sentence)?;
    let pieces = match file.size == size {
        true => file.pieces(0, size).ok(),
        false => None,
    };
    let pieces = pieces.ok_or("Incomplete or inconsistent resident read")?;
    let pieces = (pieces.into_iter()).map(|piece| (piece.chunk, piece.within, piece.take));
    view::pictures::read_pieces(host, pieces)
        .await
        .map_err(error)
}

#[cfg(test)]
pub async fn inspect(host: &Host, identity: &Identity, role: Role) -> Result<Inspected, String> {
    inspect_at(host, identity, role, None).await
}

/// One immutable body, bounded by custody before fetching. Hash/decode follow.
#[cfg(test)]
#[path = "town_assets_tests.rs"]
mod tests;
