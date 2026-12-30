//! `cargo run -p explorer-view --features examples --example explorer-live`: Explorer in the real app
//! over a fake node whose blocks carry a few people and chat posts; the dev
//! account, which claimed the one validator, votes; ada has a change of chat waiting,
//! beside the vote's adding trade. `READER=none` shows the same network to
//! a reader whose key votes for no one.
use chat::{Op, PostPolicy};
use conversations::{Address, Op as Said};
use programs::{Change, Scheduled};
use valset::{Motion, Valset};
use view::methods::Query;

fn main() {
    let unprivileged = std::env::var_os("READER").is_some_and(|reader| reader == "none");
    rig::run("explorer", |net| {
        net.hook::<activity::Activity>(activity::PROGRAM);
        net.seat::<chat::Chat>(chat::PROGRAM);
        net.seat::<conversations::Conversations>(conversations::PROGRAM);
        let ada = net.person("ada");
        let bob = net.person("bob");
        net.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
        net.init(chat::PROGRAM, &())?;
        net.submit(
            ada,
            chat::PROGRAM,
            &Op::CreateChannel {
                channel_id: "general".into(),
                name: "General".into(),
                post_policy: PostPolicy::Open,
            },
        )?;
        for (seq, (who, text)) in [(ada, "first"), (bob, "second"), (ada, "third")]
            .into_iter()
            .enumerate()
        {
            net.submit(
                who,
                conversations::PROGRAM,
                &Said::PostText {
                    at: Address::of(chat::room("general")),
                    message_id: format!("m{seq}"),
                    text: text.into(),
                },
            )?;
        }
        let me = net.me();
        net.claims_the_validator(me)?;
        let vote = |op: &programs::Op| {
            let motion = Motion::Role {
                role: abi::role::PROGRAMS.into(),
                op: abi::encode(op),
            };
            net.submit(me, valset::PROGRAM, &valset::Op::Vote(motion))
        };
        let kind = programs::CODE_KIND;
        let body = b"chat, the next release".to_vec();
        let code = net.hold(kind, &body)?;
        let running: programs::Reply = net.query(
            programs::PROGRAM,
            &programs::Query::Program(chat::PROGRAM.into()),
        )?;
        let chat_code = match running {
            programs::Reply::Program { entry, .. } => entry.map(|entry| entry.code),
            _ => None,
        };
        let at = |height: u64, change: Change, expected| programs::Op::ScheduleOver {
            scheduled: Scheduled { height, change },
            expected,
        };
        let set = |program: &str| {
            Change::Set(programs::Entry {
                program: program.into(),
                code,
                params: Vec::new(),
            })
        };
        net.submit(
            ada,
            programs::PROGRAM,
            &at(700, set(chat::PROGRAM), chat_code),
        )?;
        vote(&at(900, set("trade"), None))?;
        if unprivileged {
            let validators = valset::Query::Computers {
                of: valset::WhichComputers::Validators,
                page: valset::PageRequest::every(),
            };
            let validators: valset::Reply = net.query(valset::PROGRAM, &validators)?;
            net.handle::<Query<Valset>>(move |query| {
                Ok(match query {
                    valset::Query::Voters => valset::Reply::Voters(Vec::new()),
                    _ => validators.clone(),
                })
            });
        }
        Ok(())
    })
}
