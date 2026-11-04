//! Event-driven resident cache. Parent owns the ONE coarse files/identity feed
//! and calls files_changed/identity_changed; no subscriptions, timers, render reads, or Walker IDs.
//! Parent keeps returned tasks via attach and notifies/reassembles on finish.
use crate::{
    resident::Manifest,
    resident_seats::{self as seats, Geometry, Plan, Status},
    resident_storage::{self as storage, Stamp},
    town_assets::Identity,
    town_read_budget::Budget,
    village_data::{Agent, Standing},
};
use std::collections::{BTreeMap, BTreeSet};
use view::{Host, Task};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scope {
    pub network: String,
    pub viewer: u64,
    pub signer: String,
}
#[derive(Default)]
struct Row {
    identity: Option<crate::town_assets::Resolved>,
    resolve: bool,
    manifest: Option<Manifest>,
    stamp: Option<Stamp>,
    error: Option<String>,
    resolved: bool,
    dirty: bool,
    force: bool,
    active: bool,
    ticket: u64,
    task: Option<Task<()>>,
}
#[derive(Default)]
pub struct Live {
    scope: Option<Scope>,
    epoch: u64,
    serial: u64,
    rows: BTreeMap<u64, Row>,
    budget: Budget,
    geometry: Geometry,
}
impl Live {
    pub fn set_scope(&mut self, scope: Option<Scope>) {
        let scope = scope.filter(|s| s.viewer != 0 && !s.network.trim().is_empty());
        if self.scope == scope {
            return;
        }
        self.epoch = self.epoch.checked_add(1).expect("Resident epoch exhausted");
        self.rows.clear();
        self.scope = scope;
    }
    /// Real directory membership only, never verified Walker membership. A
    /// Walker suppresses rendering/proximity in parent but keeps its cached seat.
    pub fn members(&mut self, agents: &[Agent]) {
        if self.scope.is_none() {
            return;
        }
        let accounts: BTreeSet<_> = agents
            .iter()
            .filter(|a| a.account != 0 && a.standing != Standing::Revoked)
            .map(|a| a.account)
            .collect();
        self.rows.retain(|a, _| accounts.contains(a));
        for account in accounts {
            self.rows.entry(account).or_insert_with(|| Row {
                resolve: true,
                dirty: true,
                force: true,
                ..Default::default()
            });
        }
    }
    #[cfg(test)]
    pub fn invalidate(&mut self, force: bool) {
        for row in self.rows.values_mut() {
            row.dirty = true;
            row.force |= force;
            row.resolve |= force;
        }
    }
    pub fn identity_changed(&mut self) {
        for row in self.rows.values_mut() {
            row.dirty = true;
            row.resolve = true;
        }
    }
    pub fn files_changed(&mut self, change: Option<&view::methods::Change>) {
        for row in self.rows.values_mut() {
            if row.active && row.identity.is_none()
                || row.identity.as_ref().is_some_and(|identity| {
                    crate::town_asset_changes::files_affects(change, &identity.path())
                })
            {
                row.dirty = true;
                row.force |= row.identity.as_ref().is_none_or(|identity| {
                    crate::town_asset_changes::files_revalidate(change, &identity.path())
                });
            }
        }
    }
    pub fn metadata(&self, account: u64) -> Option<&Manifest> {
        self.rows.get(&account)?.manifest.as_ref()
    }
    pub fn errors(&self) -> impl Iterator<Item = (u64, &str)> {
        self.rows
            .iter()
            .filter_map(|(&account, row)| row.error.as_deref().map(|error| (account, error)))
    }
    #[cfg(test)]
    pub fn error(&self, account: u64) -> Option<&str> {
        self.rows.get(&account)?.error.as_deref()
    }
    pub fn plan(&self) -> Plan {
        let rows = self
            .rows
            .iter()
            .map(|(&a, r)| {
                (
                    a,
                    if let Some(manifest) = &r.manifest {
                        Status::Valid(manifest)
                    } else if !r.resolved || r.dirty {
                        Status::Unresolved
                    } else {
                        Status::Generic
                    },
                )
            })
            .collect();
        let mut plan = seats::plan(&rows, &self.geometry);
        // Keep last validated seats during a coarse Stat check; mark the plan
        // provisional without making unchanged file events shuffle the scene.
        plan.unresolved.extend(
            self.rows
                .iter()
                .filter(|(_, r)| !r.resolved || r.dirty)
                .map(|(&a, _)| a),
        );
        plan
    }
    pub fn begin(&mut self) -> Option<Request> {
        if self.rows.values().filter(|r| r.active).count() >= 4 {
            return None;
        }
        let scope = self.scope.as_ref()?;
        let (&account, row) = self
            .rows
            .iter()
            .filter(|(_, r)| !r.active && r.dirty)
            .min_by_key(|(a, r)| (r.ticket, **a))?;
        let work = Work::Check {
            previous: row.stamp.clone(),
            force: row.force,
        };
        self.serial = self
            .serial
            .checked_add(1)
            .expect("Resident request exhausted");
        let request = Request {
            epoch: self.epoch,
            ticket: self.serial,
            identity: Identity {
                network: scope.network.clone(),
                account,
            },
            budget: self.budget.clone(),
            resolve: row.resolve,
            resolved: if row.resolve {
                None
            } else {
                row.identity.clone()
            },
            work,
        };
        let row = self.rows.get_mut(&account).unwrap();
        row.resolved = false;
        row.active = true;
        row.ticket = self.serial;
        row.dirty = false;
        row.force = false;
        row.resolve = false;
        Some(request)
    }
    /// Install immediately after spawning. Dropping a row/scope cancels queued
    /// budget waits and host reads. Old request tickets can never adopt a task.
    pub fn attach(&mut self, request: &Request, task: Task<()>) {
        if self.matches(request) {
            self.rows.get_mut(&request.identity.account).unwrap().task = Some(task);
        }
    }
    fn matches(&self, request: &Request) -> bool {
        self.epoch == request.epoch
            && self
                .scope
                .as_ref()
                .is_some_and(|s| s.network == request.identity.network)
            && self
                .rows
                .get(&request.identity.account)
                .is_some_and(|r| r.ticket == request.ticket && r.active)
    }
    pub fn finish(&mut self, request: &Request, result: Result<Checked, String>) -> bool {
        if !self.matches(request) {
            return false;
        }
        let row = self.rows.get_mut(&request.identity.account).unwrap();
        row.task.take();
        row.active = false;
        match result {
            Ok(Checked::Resolved(identity, checked)) => {
                if !row.resolve {
                    row.identity = Some(identity);
                }
                // Unwrap the identity envelope with the same epoch/ticket gate.
                row.active = true;
                return self.finish(request, *checked);
            }
            Ok(Checked::IdentityFailed(error)) => {
                row.identity = None;
                row.manifest = None;
                row.stamp = None;
                row.error = Some(error);
                row.resolved = true;
            }
            Ok(Checked::Unchanged) => {
                row.resolved = true;
            }
            Ok(Checked::Missing) => {
                row.stamp = None;
                row.manifest = None;
                row.error = None;
                row.resolved = true;
            }
            Ok(Checked::Metadata { stamp, manifest }) => {
                row.stamp = Some(stamp);
                row.manifest = Some(manifest);
                row.error = None;
                row.resolved = true;
            }
            Ok(Checked::Failed(stamp, error)) => {
                row.stamp = Some(stamp);
                row.manifest = None;
                row.error = Some(error);
                row.resolved = true;
            }
            Err(error) => {
                row.error = Some(error);
                row.resolved = true;
                row.stamp = None;
                row.manifest = None;
            }
        }
        true
    }
}
#[derive(Clone)]
enum Work {
    Check {
        previous: Option<Stamp>,
        force: bool,
    },
}
#[derive(Clone)]
pub struct Request {
    epoch: u64,
    ticket: u64,
    pub identity: Identity,
    budget: Budget,
    resolve: bool,
    resolved: Option<crate::town_assets::Resolved>,
    work: Work,
}
pub enum Checked {
    Resolved(crate::town_assets::Resolved, Box<Result<Checked, String>>),
    IdentityFailed(String),
    Unchanged,
    Missing,
    Failed(Stamp, String),
    Metadata { stamp: Stamp, manifest: Manifest },
}
impl Request {
    pub async fn execute(&self, host: &Host) -> Result<Checked, String> {
        let _permit = self.budget.acquire().await;
        match &self.work {
            Work::Check { previous, force } => {
                let resolved = match &self.resolved {
                    Some(r) => r.clone(),
                    None if self.resolve => match crate::town_assets::resolve(
                        host,
                        &self.identity,
                        crate::town_assets::Role::Resident,
                    )
                    .await
                    {
                        Ok(r) => r,
                        Err(e) => return Ok(Checked::IdentityFailed(e)),
                    },
                    None => return Err("Identity unavailable; refresh identity to retry".into()),
                };
                let wrap = |checked| Checked::Resolved(resolved.clone(), Box::new(checked));
                let head = match storage::head(host, &resolved).await {
                    Ok(Some(head)) => head,
                    Ok(None) => return Ok(wrap(Ok(Checked::Missing))),
                    Err(e) => return Ok(wrap(Err(e))),
                };
                if !force && previous.as_ref() == Some(&head.stamp) {
                    return Ok(wrap(Ok(Checked::Unchanged)));
                }
                let result = storage::metadata(host, &resolved, &head).await;
                Ok(wrap(Ok(match result {
                    Ok(manifest) => Checked::Metadata {
                        stamp: head.stamp,
                        manifest,
                    },
                    Err(e) => Checked::Failed(head.stamp, e),
                })))
            }
        }
    }
}

#[cfg(test)]
#[path = "resident_live_tests.rs"]
mod tests;
