//! A placed program's log, kept on the computer where it runs. Every line an agent reads becomes public.
//! Never log people's words, headers or secrets. Text marks the values a reviewer must check.
use std::fmt::{self, Display, Formatter};

use abi::role::halo::{LOG, LogLine};

use crate::Ctx;

/// What a line may name as it is.
pub trait Plain: Display {}

macro_rules! plain {
    ($($kind:ty),*) => {
        $(impl Plain for $kind {})*
    };
}

plain!(u8, u16, u32, u64, usize, i64, bool, &'static str);

/// Text whose author checked that anyone on the network may read it.
#[derive(Clone, Copy, Debug)]
pub struct Text<'a>(pub &'a str);

impl Display for Text<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.0)
    }
}

impl Plain for Text<'_> {}

impl Ctx {
    pub fn log(&self, said: &'static str, named: &[(&'static str, &dyn Plain)]) {
        let mut text = said.to_owned();
        for (name, value) in named {
            text.push_str(&format!(" {name}={value}"));
        }
        let _ = self.call_raw(LOG, abi::encode(&LogLine { text })).ticket();
    }
}

#[macro_export]
macro_rules! log {
    ($ctx:expr, $said:literal $(, $name:ident = $value:expr)* $(,)?) => {
        $ctx.log($said, &[$((stringify!($name), &$value as &dyn $crate::log::Plain)),*])
    };
}

#[cfg(test)]
mod tests {
    use abi::role::halo::{Event, Heads};

    use super::Text;
    use crate::{Awaiting, Ctx, Error, MockHost, Placed, Program, QueryCtx};

    struct Says;

    impl Program for Says {
        const NAME: &'static str = "says";
        type Op = Event;
        type Query = ();
        type Reply = ();

        fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }
    }

    impl Placed for Says {
        const HEADS: Heads = Heads::None;
    }

    impl Awaiting for Says {
        async fn execute(ctx: Ctx, _: Event) -> Result<(), Error> {
            log!(ctx, "began");
            ctx.call_raw("placement", Vec::new()).await?;
            log!(
                ctx,
                "it came",
                call = 7u64,
                whole = true,
                why = Text("two\nlines")
            );
            Ok(())
        }
    }

    #[test]
    fn a_line_is_said_beside_what_the_run_waits_for() {
        let host = MockHost::default();
        let event = Event::Unfinished {
            since: 1,
            height: 2,
            why: String::new(),
        };
        let (done, calls) = host.run_placed::<Says>(&event, |_| Ok(Vec::new()));
        done.unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(
            host.take_logged(),
            ["began", r#"it came call=7 whole=true why="two\nlines""#]
        );
    }
}
