//! Resident metadata lifecycle. One files feed, scoped to the current viewer.
use crate::{Town, resident_live::Scope};
use view::prelude::*;

impl Town {
    pub(crate) fn clear_residents(&mut self) {
        self.runtime.resident_watch = None;
        self.runtime.resident_scope = None;
        Self::bump(&mut self.runtime.resident_epoch);
        self.runtime.resident_metadata.set_scope(None);
        self.reassemble_residents();
    }

    pub(crate) fn watch_residents(&mut self, cx: &mut Context<Self>) {
        let session = &self.runtime.session;
        let wanted = self.runtime.visible
            && !self.runtime.failed
            && session.connected
            && session.account.is_some_and(|a| a != 0)
            && !session.chain_id.trim().is_empty()
            && self.runtime.controller.as_ref().is_some_and(|c| c.ready());
        if !wanted {
            if self.runtime.resident_scope.is_some() {
                self.clear_residents();
            }
            return;
        }
        let scope = Scope {
            network: session.chain_id.clone(),
            viewer: session.account.unwrap(),
            signer: session.signer.clone(),
        };
        if self.runtime.resident_scope.as_ref() != Some(&scope) {
            self.clear_residents();
            self.runtime.resident_scope = Some(scope.clone());
            self.runtime.resident_metadata.set_scope(Some(scope));
        }
        if self.runtime.resident_watch.is_none() {
            self.runtime.village.resident_updates_error = None;
            let epoch = self.runtime.resident_epoch;
            self.runtime.resident_watch = Some(cx.follow::<Changes<files::Files>>(
                (),
                move |this, item, cx| {
                    if this.runtime.resident_epoch != epoch {
                        return;
                    }
                    match item {
                        Ok(change) => {
                            this.runtime
                                .resident_metadata
                                .files_changed(change.as_ref());
                            this.reassemble_residents();
                            this.pump_residents(cx);
                        }
                        Err(error) => this.resident_updates_failed(error.to_string()),
                    }
                    cx.notify();
                },
            ));
        }
        self.reassemble_residents();
        self.pump_residents(cx);
    }

    pub(crate) fn reassemble_residents(&mut self) {
        if let Some(snapshot) = self.runtime.village.scene.clone() {
            self.assemble_village(&snapshot);
            self.runtime.village.describe();
            self.refresh_proximity();
        }
    }
    pub(crate) fn resident_updates_failed(&mut self, error: String) {
        self.runtime.village.resident_updates_error = Some(error);
        self.runtime.village.describe();
    }
    pub(crate) fn pump_residents(&mut self, cx: &mut Context<Self>) {
        while let Some(request) = self.runtime.resident_metadata.begin() {
            let host = cx.host();
            let task_request = request.clone();
            let task = cx.spawn(async move |this, cx| {
                let result = task_request.execute(&host).await;
                let _ = this.update(cx, move |this, cx| {
                    if this.runtime.resident_metadata.finish(&task_request, result) {
                        this.reassemble_residents();
                        this.pump_residents(cx);
                        cx.notify();
                    }
                });
            });
            self.runtime.resident_metadata.attach(&request, task);
        }
    }
}
