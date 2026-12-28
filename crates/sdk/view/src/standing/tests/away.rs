//! What a read asked of the host itself and got to no node for: the read is made again by itself as a
//! node may answer, until it got through, and a slot at rest or refused by a node follows nothing. One
//! content is read three ways: into a slot that fails, one whose value says what is missing, and a list.
use super::*;
use crate::Entity;
use crate::methods::{BlobGet, ChainHeads, Head};

const SLOTS: usize = 3;

#[derive(Default, Serialize, Deserialize)]
struct Weighed {
    #[serde(skip)]
    fails: Reread<u64>,
    #[serde(skip)]
    says: Reread<Result<u64, String>>,
    #[serde(skip)]
    lists: Option<Paged<u64, Weighed>>,
}

impl View for Weighed {
    const NAME: &'static str = "Weighed";
    const CAPABILITIES: &'static [Capability] = &[Capability::Blob, Capability::Chain];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.read_fails(cx);
        self.read_says(cx);
        let page = |reading: &Reading, _| {
            let weight = weight(reading);
            async move { Ok((vec![weight.await?], None)) }
        };
        self.lists = Some(Paged::new(page, |view: &mut Self| view.lists.as_mut(), cx));
    }
}

fn weight(reading: &Reading) -> impl Future<Output = Result<u64, Error>> + 'static + use<> {
    let content = reading.host().ask::<BlobGet>("sha256:00".to_owned());
    async move { Ok(content.await?.map_or(0, |bytes| bytes.len() as u64)) }
}

impl Weighed {
    fn read_fails(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.fails,
            |_, reading| weight(reading),
            Self::read_fails,
        );
    }

    fn read_says(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.says,
            |_, reading| {
                let weight = weight(reading);
                async move { Ok(weight.await.map_err(|refusal| refusal.message)) }
            },
            Self::read_says,
        );
    }

    fn rests(&mut self) {
        self.fails.rest();
        self.says.rest();
        self.lists.as_mut().expect("attach built it").rest();
    }
}

impl Render for Weighed {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let lists = self.lists.as_ref().expect("attach built it");
        let failed = [self.fails.failed(), lists.failed()].into_iter().flatten();
        let failed = failed.map(|refusal| refusal.message.clone());
        let said = self.says.ready().and_then(|says| says.clone().err());
        let weights = [self.fails.ready(), lists.rows().first()];
        let weights = weights.into_iter().flatten().copied();
        let weights = weights.chain(self.says.ready().and_then(|says| says.clone().ok()));
        let weights = weights.map(|weight| weight.to_string());
        let shown = failed.chain(said).chain(weights);
        crate::div().children(shown.map(|shown| crate::div().child(shown)))
    }
}

fn head(height: u64) -> Head {
    Head {
        height,
        ..Head::default()
    }
}

fn opened_refused(code: &str) -> (TestAppContext, Entity<Weighed>) {
    let mut cx = TestAppContext::new();
    cx.host().refuse::<BlobGet>(code, "away");
    cx.host().stream::<ChainHeads>().hold(head(7));
    let view = cx.open::<Weighed>();
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["away"; SLOTS]);
    assert_eq!(asked(&cx), SLOTS, "the block that stood brings nothing new");
    (cx, view)
}

fn asked(cx: &TestAppContext) -> usize {
    cx.host().requests::<BlobGet>().len()
}

#[test]
fn a_read_that_got_to_no_node_is_made_again_by_itself_until_it_got_through() {
    for code in [refusal::RPC_CLIENT, refusal::NOT_CONNECTED] {
        let (mut cx, _) = opened_refused(code);
        let heads = cx.host().stream::<ChainHeads>();
        heads.send(head(8));
        cx.run_until_parked();
        assert_eq!(asked(&cx), 2 * SLOTS, "each once more, and refused again");
        assert_eq!(cx.texts(), ["away"; SLOTS]);
        cx.host().handle::<BlobGet>(|_| Ok(Some(vec![0; 5])));
        heads.send(head(9));
        cx.run_until_parked();
        assert_eq!(asked(&cx), 3 * SLOTS);
        assert_eq!(cx.texts(), ["5"; SLOTS]);
        assert!(!heads.subscribed(), "nothing is waited for any more");
    }
}

#[test]
fn a_read_a_node_refused_waits_for_no_block() {
    let (cx, _) = opened_refused(::error::code::NOT_FOUND);
    assert!(!cx.host().stream::<ChainHeads>().subscribed());
}

#[test]
fn what_rests_is_not_read_again_once_a_node_may_answer() {
    let (mut cx, view) = opened_refused(refusal::RPC_CLIENT);
    let heads = cx.host().stream::<ChainHeads>();
    assert!(heads.subscribed());
    cx.update(&view, |view, _, _| view.rests());
    cx.run_until_parked();
    assert!(!heads.subscribed());
}
