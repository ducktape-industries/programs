//! Coalesced per-domain subscriptions; resource beats never enumerate conversations.
use crate::{Town, village_data as data};
use view::prelude::*;

// Membership, bindings and topics invalidate the roster, not per-turn payloads.
fn harness_affects_directory(key: &[u8]) -> bool {
    match harness::written(key) {
        Some(harness::Written::Agent(_)) => [
            b"current/".as_slice(),
            b"by-agent/",
            b"open-by-agent/",
            b"place/",
            b"bound/",
            b"opener/",
            b"external-agent/",
        ]
        .iter()
        .any(|prefix| key.starts_with(prefix)),
        Some(harness::Written::Topic(_)) => true,
        Some(harness::Written::Route) => [b"provider-route/".as_slice(), b"managed-service/"]
            .iter()
            .any(|prefix| key.starts_with(prefix)),
        _ => false,
    }
}

// These are the namespaces read by the resource snapshot's Offers/offer_view.
fn resource_affects_directory(key: &[u8]) -> bool {
    [b"kind-offer/".as_slice(), b"offer/", b"beat/", b"admitted/"]
        .iter()
        .any(|prefix| key.starts_with(prefix))
}

struct Domain<T> {
    value: Option<T>,
    read: Option<Task<()>>,
    dirty: bool,
    error: Option<String>,
}
impl<T> Default for Domain<T> {
    fn default() -> Self {
        Self {
            value: None,
            read: None,
            dirty: false,
            error: None,
        }
    }
}
#[derive(Default)]
pub(crate) struct Live {
    epoch: u64,
    agents: Domain<data::AgentSnapshot>,
    objects: Domain<data::ObjectSnapshot>,
    watches: Vec<Task<()>>,
    updates_error: Option<String>,
    pub status: String,
    pub scene: Option<data::Snapshot>,
    pub resident_status: String,
    pub resident_updates_error: Option<String>,
}
impl Live {
    fn cancel_reads(&mut self) {
        self.agents.read.take();
        self.objects.read.take();
        self.agents.dirty = false;
        self.objects.dirty = false;
        self.watches.clear();
        self.epoch = self
            .epoch
            .checked_add(1)
            .expect("Village generation exhausted");
    }
    pub(crate) fn describe(&mut self) {
        let mut parts = Vec::new();
        match &self.agents.value {
            Some(rows) => {
                parts.push(format!(
                    "{} agents",
                    rows.agents
                        .iter()
                        .filter(|a| a.standing != data::Standing::Revoked)
                        .count()
                ));
            }
            None => parts.push("Agents not yet loaded".into()),
        }
        match &self.objects.value {
            Some(rows) => parts.push(format!(
                "{} compute offers",
                rows.objects
                    .iter()
                    .filter(|o| o.status != data::ObjectStatus::Gone)
                    .count()
            )),
            None => parts.push("Compute not yet loaded".into()),
        }
        if self
            .agents
            .value
            .as_ref()
            .is_some_and(|s| !s.warnings.is_empty())
            || self
                .objects
                .value
                .as_ref()
                .is_some_and(|s| !s.warnings.is_empty())
        {
            parts.push("directory changed during read".into());
        }
        for (label, error, retained) in [
            ("Agents", &self.agents.error, self.agents.value.is_some()),
            ("Compute", &self.objects.error, self.objects.value.is_some()),
        ] {
            if let Some(error) = error {
                parts.push(format!(
                    "{label} unavailable{}: {error}",
                    if retained {
                        " · showing last read"
                    } else {
                        ""
                    }
                ));
            }
        }
        if let Some(error) = &self.updates_error {
            parts.push(format!("Live updates unavailable: {error}"));
        }
        if !self.resident_status.is_empty() {
            parts.push(self.resident_status.clone());
        }
        if let Some(error) = &self.resident_updates_error {
            parts.push(format!("Resident updates unavailable: {error}"));
        }
        self.status = parts.join(" · ");
    }
}
impl Town {
    pub(crate) fn clear_village(&mut self) {
        self.runtime.village.cancel_reads();
        let epoch = self.runtime.village.epoch;
        self.runtime.village = Live {
            epoch,
            status: "Village directory not yet loaded".into(),
            ..Default::default()
        };
        self.runtime.residents.clear();
        self.runtime.proximity.clear();
    }
    pub(crate) fn watch_village(&mut self, cx: &mut Context<Self>) {
        let wanted = self.runtime.visible
            && self.runtime.session.connected
            && self.runtime.session.account.is_some();
        if !wanted {
            self.runtime.village.cancel_reads();
            self.runtime.village.status = "Village directory paused · last read retained".into();
            return;
        }
        if !self.runtime.village.watches.is_empty() {
            return;
        }
        self.runtime.village.updates_error = None;
        macro_rules! follow {
            ($program:ty, $filter:expr, $read:ident) => {{
                let epoch = self.runtime.village.epoch;
                cx.follow::<Changes<$program>>((), move |this, item, cx| {
                    if this.runtime.village.epoch != epoch {
                        return;
                    }
                    match item {
                        Ok(Some(change)) => {
                            if change.keys.iter().any($filter) {
                                this.$read(cx);
                            }
                        }
                        Ok(None) => this.$read(cx),
                        Err(error) => {
                            this.runtime.village.updates_error = Some(error.to_string());
                            this.runtime.village.describe();
                            cx.notify();
                        }
                    }
                })
            }};
        }
        self.runtime.village.watches = vec![
            follow!(
                harness::Harness,
                |key| harness_affects_directory(key),
                read_village_agents
            ),
            follow!(
                resources::Resources,
                |key| resource_affects_directory(key),
                read_village_objects
            ),
            // No public identity Written classifier: rare writes stay
            // conservative and coalesced, not pinned to private account keys.
            {
                let epoch = self.runtime.village.epoch;
                cx.follow::<Changes<identity::Identity>>((), move |this, item, cx| {
                    if this.runtime.village.epoch != epoch {
                        return;
                    }
                    match item {
                        Ok(_) => {
                            this.runtime.resident_metadata.identity_changed();
                            this.reassemble_residents();
                            this.pump_residents(cx);
                            this.read_village(cx);
                        }
                        Err(error) => {
                            this.runtime.village.updates_error = Some(error.to_string());
                            this.runtime.village.describe();
                            cx.notify();
                        }
                    }
                })
            },
        ];
        // No all-files/all-egress subscription. Config is explicitly at-last-read.
        self.read_village(cx);
    }
    pub(crate) fn read_village(&mut self, cx: &mut Context<Self>) {
        // Explicit retry and identity refresh both use the same per-domain
        // coalescers. No timer or background loop is introduced here.
        self.read_village_agents(cx);
        self.read_village_objects(cx);
    }
    pub(crate) fn read_village_agents(&mut self, cx: &mut Context<Self>) {
        if self.runtime.village.agents.read.is_some() {
            self.runtime.village.agents.dirty = true;
            return;
        }
        let epoch = self.runtime.village.epoch;
        let host = cx.host();
        self.runtime.village.agents.read = Some(cx.spawn(async move |this, cx| {
            let result = data::read_agents(&host).await;
            let _ = this.update(cx, move |this, cx| {
                if this.runtime.village.epoch != epoch {
                    return;
                }
                this.runtime.village.agents.read = None;
                let changed = match result {
                    Ok(value) => {
                        this.runtime.village.agents.value = Some(value);
                        this.runtime.village.agents.error = None;
                        true
                    }
                    Err(error) => {
                        this.runtime.village.agents.error = Some(error.to_string());
                        false
                    }
                };
                this.finish_village_read(changed, cx);
                if std::mem::take(&mut this.runtime.village.agents.dirty) {
                    this.read_village_agents(cx);
                }
            });
        }));
    }
    pub(crate) fn read_village_objects(&mut self, cx: &mut Context<Self>) {
        if self.runtime.village.objects.read.is_some() {
            self.runtime.village.objects.dirty = true;
            return;
        }
        let epoch = self.runtime.village.epoch;
        let host = cx.host();
        self.runtime.village.objects.read = Some(cx.spawn(async move |this, cx| {
            let result = data::read_objects(&host).await;
            let _ = this.update(cx, move |this, cx| {
                if this.runtime.village.epoch != epoch {
                    return;
                }
                this.runtime.village.objects.read = None;
                let changed = match result {
                    Ok(value) => {
                        this.runtime.village.objects.value = Some(value);
                        this.runtime.village.objects.error = None;
                        true
                    }
                    Err(error) => {
                        this.runtime.village.objects.error = Some(error.to_string());
                        false
                    }
                };
                this.finish_village_read(changed, cx);
                if std::mem::take(&mut this.runtime.village.objects.dirty) {
                    this.read_village_objects(cx);
                }
            });
        }));
    }
    fn finish_village_read(&mut self, changed: bool, cx: &mut Context<Self>) {
        if changed {
            let snapshot = data::Snapshot::from_domains(
                self.runtime
                    .village
                    .agents
                    .value
                    .clone()
                    .unwrap_or_default(),
                self.runtime
                    .village
                    .objects
                    .value
                    .clone()
                    .unwrap_or_default(),
            );
            self.assemble_village(&snapshot);
            self.pump_residents(cx);
        }
        self.runtime.village.describe();
        self.refresh_proximity();
        cx.notify();
    }
}

#[cfg(test)]
mod invalidation_tests {
    use super::*;

    #[test]
    fn resource_rows_and_heartbeats_refresh_but_usage_and_queue_do_not() {
        for key in [
            "kind-offer/compute",
            "offer/provider",
            "beat/provider",
            "admitted/provider",
        ] {
            assert!(resource_affects_directory(key.as_bytes()), "{key}");
        }
        for key in [
            "usage/a", "run/a", "queue/a", "policy/a", "beat", "xoffer/a",
        ] {
            assert!(!resource_affects_directory(key.as_bytes()), "{key}");
        }
    }

    #[test]
    fn model_payload_stream_does_not_refresh_the_directory() {
        for write in [
            harness::Written::Partial(7),
            harness::Written::Tally(7),
            harness::Written::Thread(7),
            harness::Written::Held(7),
            harness::Written::Withheld(7),
            harness::Written::Armed(7),
        ] {
            assert!(!harness_affects_directory(&write.key()));
        }
        for prefix in [
            b"last/".as_slice(),
            b"last-turn/",
            b"external/",
            b"provider-window/",
        ] {
            let mut key = prefix.to_vec();
            key.extend_from_slice(&7u64.to_be_bytes());
            assert!(!harness_affects_directory(&key));
        }
        for write in [
            harness::Written::Agent(17),
            harness::Written::Topic(7),
            harness::Written::Route,
        ] {
            assert!(harness_affects_directory(&write.key()));
        }
    }

    #[test]
    fn membership_and_binding_keys_remain_observable() {
        for prefix in [
            b"current/".as_slice(),
            b"by-agent/",
            b"open-by-agent/",
            b"place/",
            b"bound/",
            b"opener/",
            b"external-agent/",
        ] {
            let mut key = prefix.to_vec();
            key.extend_from_slice(&17u64.to_be_bytes());
            assert!(harness_affects_directory(&key));
        }
        assert!(harness_affects_directory(b"managed-service/test"));
    }
}
