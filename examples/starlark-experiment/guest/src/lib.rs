use program::{Awaiting, Ctx, Error as Refusal, Program, QueryCtx, code as reason};
#[cfg(not(feature = "direct"))]
mod bridge;
#[cfg(not(feature = "direct"))]
use starlark::{
    environment::{GlobalsBuilder, Module},
    eval::Evaluator,
    syntax::{AstModule, Dialect},
};
thread_local! { static FINISHED: std::cell::RefCell<Option<Result<String,Refusal>>> = const { std::cell::RefCell::new(None) }; }
struct Script;
impl Program for Script {
    const NAME: &'static str = "script";
    type Op = String;
    type Query = ();
    type Reply = ();
    fn query(_: &QueryCtx, _: ()) -> Result<(), Refusal> {
        Ok(())
    }
}
impl Awaiting for Script {
    async fn execute(ctx: Ctx, source: String) -> Result<(), Refusal> {
        if source == "DIRECT:EMPTY" {
            ctx.set_return_data(b"None".to_vec());
            return Ok(());
        }
        if source == "DIRECT:COMPUTE" {
            let mut n = 0u64;
            for i in 0..100000 {
                n += std::hint::black_box(i);
            }
            ctx.set_return_data(n.to_string().into_bytes());
            return Ok(());
        }
        if source == "DIRECT:100" {
            for pass in 0..2 {
                for i in 0..100 {
                    let path = format!("/shared/bench/{i}");
                    let content = if pass == 0 {
                        format!("item {i}")
                    } else {
                        format!("updated {i}")
                    };
                    let op = prepare_write(&ctx, path, content)
                        .map_err(|e| Refusal::new(reason::INVALID_INPUT, e.to_string()))?;
                    let account = match ctx.env().sender {
                        Some(program::Principal::Account(n)) => n,
                        _ => return Err(Refusal::new(reason::INVALID_INPUT, "account required")),
                    };
                    ctx.call_raw_as(account, "files", program::abi::encode(&op))
                        .await?;
                }
            }
            ctx.set_return_data(b"\"done\"".to_vec());
            return Ok(());
        }
        #[cfg(not(feature = "direct"))]
        {
            let ctx = std::rc::Rc::new(ctx);
            CONTEXT.with(|slot| *slot.borrow_mut() = Some(ctx.clone()));
            bridge::run(&ctx, || evaluate_entry(source.as_bytes())).await;
            let result = FINISHED.with(|slot| slot.borrow_mut().take()).unwrap();
            CONTEXT.with(|slot| slot.borrow_mut().take());
            ctx.set_return_data(result?.into_bytes());
            Ok(())
        }
        #[cfg(feature = "direct")]
        Err(Refusal::new(
            reason::INVALID_INPUT,
            "direct test input expected",
        ))
    }
}
thread_local! { static CONTEXT: std::cell::RefCell<Option<std::rc::Rc<Ctx>>> = const { std::cell::RefCell::new(None) }; }
program::export_awaiting!(Script);
#[cfg(not(feature = "direct"))]
#[inline(never)]
fn evaluate(source: &[u8]) -> Result<String, Refusal> {
    let source = std::str::from_utf8(source)
        .map_err(|e| Refusal::new(reason::INVALID_INPUT, e.to_string()))?;
    let result = Module::with_temp_heap(|module| {
        let ast = AstModule::parse("script.star", source.to_owned(), &Dialect::Standard)?;
        let value = Evaluator::new(&module).eval_module(
            ast,
            &GlobalsBuilder::standard()
                .with(network)
                .with(file_operations)
                .build(),
        )?;
        Ok::<_, starlark::Error>(value.to_repr())
    })
    .map_err(|e| Refusal::new(reason::INVALID_INPUT, e.to_string()))?;
    Ok(result)
}

#[starlark::starlark_module]
#[cfg(not(feature = "direct"))]
fn network(builder: &mut GlobalsBuilder) {
    fn call(target: String, payload: String) -> anyhow::Result<String> {
        let bytes = bridge::call(target, payload.into_bytes())?;
        Ok(String::from_utf8(bytes)?)
    }
}

#[cfg(not(feature = "direct"))]
#[inline(never)]
fn evaluate_entry(source: &[u8]) {
    let result = evaluate(source);
    FINISHED.with(|slot| *slot.borrow_mut() = Some(result));
}

#[starlark::starlark_module]
#[cfg(not(feature = "direct"))]
fn file_operations(builder: &mut GlobalsBuilder) {
    fn read(path: String, offset: u64, len: u64) -> anyhow::Result<String> {
        let ctx = CONTEXT.with(|slot| slot.borrow().clone()).unwrap();
        let reply: files::Reply = ctx.query(
            "files",
            &files::Query::Read {
                path,
                at: None,
                offset,
                len,
            },
        )?;
        let files::Reply::Contents(contents) = reply else {
            anyhow::bail!("wrong Read reply")
        };
        Ok(String::from_utf8(contents.bytes)?)
    }
    fn sha256(content: String) -> anyhow::Result<String> {
        let ctx = CONTEXT.with(|slot| slot.borrow().clone()).unwrap();
        Ok(ctx
            .sha256(content.into_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect())
    }
    fn write(path: String, content: String) -> anyhow::Result<String> {
        let ctx = CONTEXT.with(|slot| slot.borrow().clone()).unwrap();
        let op = prepare_write(&ctx, path, content)?;
        let result = bridge::call("files".into(), program::abi::encode(&op))?;
        let id: program::BlobId = program::abi::decode(&result)?;
        Ok(format!("{id:?}"))
    }
}

fn prepare_write(ctx: &Ctx, path: String, content: String) -> anyhow::Result<files::Op> {
    let bytes = content.into_bytes();
    let chunk = ctx.blob_put(program::HashKind::Sha256, "chunk", bytes.clone())?;
    let head: files::Reply = ctx.query("files", &files::Query::Head)?;
    let files::Reply::Head(head) = head else {
        anyhow::bail!("wrong Head reply")
    };
    let op = files::Op::Commit {
        base: head.map(|row| row.id),
        message: "script".into(),
        changes: vec![files::Change::Put {
            path,
            exec: false,
            meta: Default::default(),
            content: files::Content::Chunks {
                size: bytes.len() as u64,
                chunks: vec![chunk],
            },
        }],
    };

    Ok(op)
}
