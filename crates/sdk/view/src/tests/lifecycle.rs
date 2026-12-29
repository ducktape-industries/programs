use crate::host::Error;
use crate::testing::TestAppContext;
use crate::{
    Context, InteractiveElement, Loadable, ParentElement, Render, Reread, Task, View, Window,
};
use futures::StreamExt;
use serde::{Deserialize, Serialize};

use crate::methods::{Change, Changes};
use crate::testing::Probe;

#[derive(Default, Serialize, Deserialize)]
struct Streams {
    values: Vec<u64>,
    pending_after_item: bool,
    #[serde(skip)]
    _task: Option<Task<()>>,
}
impl View for Streams {
    const NAME: &'static str = "Streams";
    const CAPABILITIES: &'static [crate::methods::Capability] =
        &[crate::methods::Capability::Program];
    fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut stream = cx.host().subscribe::<Changes<Probe>>(());
        let task = cx.spawn(async move |this, cx| {
            while let Some(value) = stream.next().await {
                let pending = this
                    .update(cx, |view, cx| {
                        view.values.push(value.unwrap().unwrap().height);
                        cx.notify();
                        view.pending_after_item
                    })
                    .unwrap();
                if pending {
                    futures::future::pending::<()>().await;
                }
            }
        });
        Self {
            _task: Some(task),
            ..Self::default()
        }
    }
}
impl Render for Streams {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl crate::IntoElement {
        crate::div()
            .id("values")
            .child(self.values.len().to_string())
    }
}

fn opened() -> (TestAppContext, crate::Entity<Streams>) {
    let mut cx = TestAppContext::new();
    let streams = cx.open::<Streams>();
    (cx, streams)
}

#[test]
fn a_snapshot_is_taken_whatever_work_is_pending() {
    let (mut cx, _) = opened();
    let quiet = cx.snapshot().unwrap();
    let task = cx
        .app_mut()
        .spawn(async |_| futures::future::pending::<()>().await);
    assert_eq!(
        cx.snapshot().unwrap(),
        quiet,
        "unpolled work does not cross"
    );
    cx.tick(vec![]);
    assert_eq!(cx.snapshot().unwrap(), quiet);
    drop(task);
}

#[test]
fn a_stream_task_awaiting_other_work_still_hands_its_state_over() {
    let (mut cx, streams) = opened();
    let feed = cx.host().stream::<Changes<Probe>>();
    cx.update(&streams, |view, _, cx| {
        view.pending_after_item = true;
        cx.notify();
    });
    feed.send(Some(Change {
        height: 1,
        keys: Vec::new(),
    }));
    cx.tick(vec![]);
    streams.read(|view| assert_eq!(view.values, [1]));
    assert!(cx.snapshot().is_ok());
}

#[test]
fn a_hot_stream_delivers_every_queued_item_in_order_in_one_tick() {
    let (mut cx, streams) = opened();
    let id = cx.last_frame().requests[0].id;
    let host = cx.app_mut().host();
    for value in 0..1000u64 {
        let block = Some(Change {
            height: value,
            keys: Vec::new(),
        });
        host.fulfill(id, Ok(crate::wire::encode(&block)), false);
    }
    assert!(!cx.tick(vec![]).busy);
    streams.read(|view| assert_eq!(view.values, (0..1000).collect::<Vec<_>>()));
    assert!(cx.snapshot().is_ok());
    host.close_stream(id);
    cx.tick(vec![]);
    assert!(cx.app_mut().inner.tasks.borrow().is_empty());
}

#[derive(Default, Serialize, Deserialize)]
struct Dressed {
    kept: u64,
    #[serde(skip)]
    look: &'static str,
    #[serde(skip)]
    attached_in: &'static str,
}

impl View for Dressed {
    const NAME: &'static str = "Dressed";
    const CAPABILITIES: &'static [crate::methods::Capability] = &[];
    fn attach(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.attached_in = self.look;
    }
}

impl Render for Dressed {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl crate::IntoElement {
        crate::div().id("look").child(self.attached_in)
    }
}

#[test]
fn an_export_dresses_the_view_it_opens_and_the_one_it_restores_before_either_attaches() {
    let mut cx = TestAppContext::new();
    let plain = cx.open_dressed::<Dressed>(|view| view.look = "plain");
    assert!(cx.has_text("plain"), "{:?}", cx.texts());
    cx.update(&plain, |view, _, cx| {
        view.kept = 7;
        cx.notify();
    });
    let kept = cx.snapshot().unwrap();
    let bold = cx
        .restore_dressed::<Dressed>(&kept, |view| view.look = "bold")
        .unwrap();
    cx.run_until_parked();
    assert!(cx.has_text("bold"), "{:?}", cx.texts());
    cx.update(&bold, |view, _, _| assert_eq!(view.kept, 7));
}

#[derive(Default, Serialize, Deserialize)]
struct Counts {
    landed: usize,
    counted: Vec<usize>,
    counts: bool,
}

impl View for Counts {
    const NAME: &'static str = "Counts";
    const CAPABILITIES: &'static [crate::methods::Capability] =
        &[crate::methods::Capability::Program];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<Changes<Probe>>((), |view: &mut Counts, _, cx| {
            view.landed += 1;
            cx.notify();
            if std::mem::replace(&mut view.counts, true) {
                return;
            }
            cx.once_all_landed(|view, cx| {
                view.counts = false;
                view.counted.push(view.landed);
                cx.notify();
            })
            .detach();
        })
        .detach();
    }
}

impl Render for Counts {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl crate::IntoElement {
        crate::div()
    }
}

#[test]
fn what_follows_from_several_answers_is_worked_out_once_a_tick() {
    let mut cx = TestAppContext::new();
    let feed = cx.host().stream::<Changes<Probe>>();
    let counts = cx.open::<Counts>();
    for _ in 0..3 {
        feed.send(None);
    }
    cx.run_until_parked();
    counts.read(|counts| assert_eq!(counts.counted, [3]));
    feed.send(None);
    cx.run_until_parked();
    counts.read(|counts| assert_eq!(counts.counted, [3, 4]));
}

#[derive(Default, Serialize, Deserialize)]
struct Reads {
    #[serde(skip)]
    standing: Reread<u8>,
    #[serde(skip)]
    once: Loadable<u8>,
    #[serde(skip)]
    landing: Vec<Task<()>>,
}

impl View for Reads {
    const NAME: &'static str = "Reads";
    const CAPABILITIES: &'static [crate::methods::Capability] = &[];
}

impl Render for Reads {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl crate::IntoElement {
        crate::div()
    }
}

const LARGE: usize = 1 << 15;

async fn a_large_read() -> Result<u8, Error> {
    let own = [1; LARGE];
    futures::future::pending::<()>().await;
    Ok(own[0])
}

#[test]
fn a_read_that_asks_much_is_held_apart_from_the_task_it_is_read_in() {
    let mut cx = TestAppContext::new();
    let reads = cx.open::<Reads>();
    let before = cx.app_mut().inner.tasks.borrow().len();
    cx.update(&reads, |view, _, cx| {
        let work = |_: &mut Reads, _: &crate::Reading| a_large_read();
        cx.reread(view, |view| &mut view.standing, work, |_, _| {});
        cx.load(view, a_large_read(), |view| &mut view.once);
        view.landing = vec![
            cx.land(a_large_read(), |_, _, _| {}),
            cx.land_after_events(a_large_read(), |_, _, _| {}),
        ];
    });
    let sizes: Vec<usize> = {
        let tasks = cx.app_mut().inner.tasks.borrow();
        tasks[before..].iter().map(|task| task.size()).collect()
    };
    assert_eq!(sizes.len(), 4);
    assert!(sizes.iter().all(|size| *size < LARGE), "{sizes:?}");
}
