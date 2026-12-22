//! Node data follows finalized heads; reconnect is an explicit action after failure.
use crate::Nodes;
use futures::StreamExt;
use view::prelude::*;

impl Nodes {
    pub(crate) fn watch_heads(&mut self, cx: &mut Context<Self>) {
        let mut stream = cx.host().subscribe::<ChainHeads>(());
        let generation = self.generation;
        self.heads = Some(cx.spawn(async move |this, cx| {
            while let Some(answer) = stream.next().await {
                if this
                    .update(cx, |view, cx| {
                        if view.generation != generation {
                            return;
                        }
                        let said = match answer {
                            Ok(_) => {
                                let said = view.heads_error.take().is_some();
                                view.read_status(cx);
                                view.read_network(cx);
                                view.follow(cx);
                                said
                            }
                            Err(refusal) => {
                                let said = view.heads_error.as_ref() != Some(&refusal);
                                view.heads_error = Some(refusal);
                                said
                            }
                        };
                        if said {
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    return;
                }
            }
            let _ = this.update(cx, |view, cx| {
                if view.generation == generation {
                    view.heads_error.get_or_insert_with(|| {
                        Error::new("unavailable", "The live block stream ended")
                    });
                    cx.notify();
                }
            });
        }));
    }

    pub(crate) fn network_changed(&mut self, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        self.health = Default::default();
        self.status = Loadable::Idle;
        self.network = Loadable::Idle;
        self.nodes = Default::default();
        self.asking = Default::default();
        self.traffic = Default::default();
        self.storage = Default::default();
        self.heads_error = None;
        self.watch_heads(cx);
        self.read(cx);
        self.read_status(cx);
        self.read_network(cx);
        self.follow(cx);
        cx.notify();
    }
}
