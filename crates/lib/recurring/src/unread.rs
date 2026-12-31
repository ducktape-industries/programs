//! Why what was written is no time of anything, in words for whoever wrote it.
use std::fmt::{self, Display, Formatter};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unread {
    Clock(String),
    Zone(String),
    /// It ends before it starts, or one of the two names a day and the other a clock.
    Ends {
        starts: String,
        ends: String,
    },
    /// A part of the rule, and what may stand there.
    Rule {
        part: String,
        takes: &'static str,
    },
    /// The rule names no day.
    Never(String),
}

impl Display for Unread {
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Unread::Clock(said) => write!(
                out,
                "\"{said}\" is no date: write 2027-02-04 15:00, or 2027-02-04 for the whole day, \
                 with the zone beside it"
            ),
            Unread::Zone(said) => write!(
                out,
                "\"{said}\" is no zone known here: write the name of a place that keeps its clock, such as \
                 Pacific/Auckland, or UTC"
            ),
            Unread::Ends { starts, ends } => write!(
                out,
                "it can't end at \"{ends}\" when it starts at \"{starts}\": the end is later, and a clock \
                 where the start is one, a day where it is a day"
            ),
            Unread::Rule { part, takes } => {
                write!(out, "\"{part}\" can't stand in a rule here: {takes}")
            }
            Unread::Never(rule) => {
                write!(
                    out,
                    "\"{rule}\" names no day at all: take out what rules them out"
                )
            }
        }
    }
}

impl std::error::Error for Unread {}
