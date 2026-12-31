//! The way some conversations came, in the moments a person follows them by: the lines said of the
//! work, what people asked, what was posted for a person, and what agents said among themselves folded
//! into one. Each says when the steps that led to it began.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use harness_contract::{Place, Spot};
use resource_trait::Resource;
use store::said::Line;

use crate::spoken::{Ask, Post, Spoken, Words};
use crate::steps::{Leg, Steps};

/// One conversation the way is told of: whose it is and what was said in it.
pub(crate) struct Walker<'a> {
    pub conversation: u64,
    pub agent: u64,
    pub spoken: &'a [Spoken],
}

/// Who agents said something to or among, for what no person is told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum With {
    Agent(u64),
    /// Nobody by name, here.
    At(Option<Resource>),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum What {
    /// A line said of the work as it stood then.
    Line(Words),
    Asked {
        name: Option<String>,
        at: Option<Spot>,
        words: Words,
    },
    Posted {
        to: Option<u64>,
        at: Option<Place>,
        words: Words,
    },
    /// What agents said, the oldest first.
    Among { with: With, said: Vec<Moment> },
}

/// One moment of the way.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Moment {
    pub key: String,
    pub time: u64,
    pub by: Option<u64>,
    pub conversation: Option<u64>,
    from: Vec<u64>,
    is_news: bool,
    pub what: What,
}

impl Moment {
    pub(crate) fn words(&self) -> impl Iterator<Item = &Words> {
        let (own, folded) = match &self.what {
            What::Line(words) | What::Asked { words, .. } | What::Posted { words, .. } => {
                (Some(words), &[][..])
            }
            What::Among { said, .. } => (None, &said[..]),
        };
        let folded = folded.iter().filter_map(|moment| match &moment.what {
            What::Asked { words, .. } | What::Posted { words, .. } => Some(words),
            What::Line(_) | What::Among { .. } => None,
        });
        own.into_iter().chain(folded)
    }

    pub(crate) fn times(&self) -> impl Iterator<Item = u64> {
        let to = (!self.from.is_empty()).then_some(self.time);
        self.from.iter().copied().chain(to)
    }

    pub(crate) fn led_by(&self, steps: &Steps) -> Option<(u64, Leg)> {
        let first = steps.at(*self.from.first()?)?.steps;
        let mut from = self.from.iter().rev().copied();
        let from = from.find(|from| steps.at(*from).is_some_and(|by| by.steps == first))?;
        let leg = steps.leg(self.conversation?, from, self.time)?;
        (leg.steps > 0).then_some((from, leg))
    }
}

/// The words of the lines read by now.
pub(crate) type Read = BTreeMap<u64, Words>;

fn whom(post: &Post, before: &[Spoken], people: &BTreeSet<u64>) -> Option<u64> {
    let asks = before.iter().rev().filter_map(|said| match said {
        Spoken::Asked(ask) => Some(ask),
        Spoken::Posted(_) => None,
    });
    let answers = |ask: &&Ask| post.at.is_none() || ask.is_answered_by(post);
    let asked = asks.filter(answers).filter_map(|ask| ask.by).take(1);
    let heard: Vec<u64> = post.words.mentioned().chain(asked).collect();
    let person = heard.iter().find(|account| people.contains(account));
    person.or(heard.first()).copied()
}

fn told(walker: &Walker<'_>, people: &BTreeSet<u64>) -> Vec<Moment> {
    let conversation = Some(walker.conversation);
    let is_a_person = |by: Option<u64>| by.is_some_and(|by| people.contains(&by));
    let mut follows_news = false;
    let each = walker.spoken.iter().enumerate();
    let each = each.map(|(at, said)| match said {
        Spoken::Asked(ask) => {
            follows_news = ask.is_a_notice() && !is_a_person(ask.by);
            Moment {
                key: format!("{}-{}", walker.conversation, ask.key),
                time: ask.time,
                by: ask.by,
                conversation,
                from: Vec::new(),
                is_news: follows_news,
                what: What::Asked {
                    name: ask.name.clone(),
                    at: ask.at.clone(),
                    words: ask.words.clone(),
                },
            }
        }
        Spoken::Posted(post) => Moment {
            key: format!("{}-{}", walker.conversation, post.key),
            time: post.time,
            by: Some(walker.agent),
            conversation,
            from: Vec::new(),
            is_news: follows_news && post.is_the_end,
            what: What::Posted {
                to: whom(post, &walker.spoken[..at], people),
                at: post.at.clone(),
                words: post.words.clone(),
            },
        },
    });
    each.collect()
}

fn said(line: &Line, walkers: &[Walker<'_>], read: &mut Read) -> Moment {
    let words = read.entry(line.seq);
    let words = words.or_insert_with(|| Words::of(&line.text)).clone();
    let mut own = walkers.iter().filter(|walker| walker.agent == line.by);
    Moment {
        key: format!("line-{}", line.seq),
        time: line.time,
        by: Some(line.by),
        conversation: own.next().map(|walker| walker.conversation),
        from: Vec::new(),
        is_news: false,
        what: What::Line(words),
    }
}

fn among(moment: &Moment, people: &BTreeSet<u64>) -> Option<With> {
    let is_a_person = |account: &Option<u64>| account.is_some_and(|of| people.contains(&of));
    match &moment.what {
        What::Line(_) | What::Among { .. } => None,
        What::Asked { .. } if is_a_person(&moment.by) => None,
        What::Asked { at, .. } => Some(match moment.by {
            Some(agent) => With::Agent(agent),
            None => With::At(at.as_ref().map(|spot| spot.resource.clone())),
        }),
        What::Posted { to, .. } if is_a_person(to) => None,
        What::Posted { to, at, .. } => Some(match to {
            Some(agent) => With::Agent(*agent),
            None => With::At(at.as_ref().map(Place::resource)),
        }),
    }
}

fn folded(moments: Vec<Moment>, people: &BTreeSet<u64>) -> Vec<Moment> {
    let mut told: Vec<Moment> = Vec::new();
    let mut open: Vec<Moment> = Vec::new();
    for moment in moments {
        let Some(with) = among(&moment, people) else {
            told.append(&mut open);
            told.push(moment);
            continue;
        };
        let known = open.iter_mut().find(|fold| {
            let is_its = fold.conversation == moment.conversation;
            is_its && matches!(&fold.what, What::Among { with: held, .. } if *held == with)
        });
        match known {
            Some(fold) => {
                fold.time = moment.time;
                if let What::Among { said, .. } = &mut fold.what {
                    said.push(moment);
                }
            }
            None => open.push(Moment {
                key: format!("among-{}", moment.key),
                time: moment.time,
                by: moment.by,
                conversation: moment.conversation,
                from: Vec::new(),
                is_news: false,
                what: What::Among {
                    with,
                    said: vec![moment],
                },
            }),
        }
    }
    told.append(&mut open);
    told.sort_by_key(|moment| moment.time);
    told
}

fn led(moments: &mut [Moment], conversation: u64, people: &BTreeSet<u64>) {
    let mut from: Vec<u64> = Vec::new();
    let its = moments.iter_mut();
    for moment in its.filter(|moment| moment.conversation == Some(conversation)) {
        let is_an_ask = matches!(moment.what, What::Asked { .. });
        if is_an_ask {
            from.push(moment.time);
            continue;
        }
        if among(moment, people).is_none() {
            moment.from = std::mem::replace(&mut from, vec![moment.time]);
        }
    }
}

pub(crate) fn way(
    walkers: &[Walker<'_>],
    lines: &[Line],
    people: &BTreeSet<u64>,
    read: &mut Read,
) -> Rc<Vec<Moment>> {
    let told = walkers.iter().flat_map(|walker| told(walker, people));
    let mut moments: Vec<Moment> = told.collect();
    moments.extend(lines.iter().map(|line| said(line, walkers, read)));
    moments.sort_by_key(|moment| moment.time);
    for walker in walkers {
        led(&mut moments, walker.conversation, people);
    }
    moments.retain(|moment| !moment.is_news);
    Rc::new(folded(moments, people))
}

#[cfg(test)]
mod tests {
    use abi::open::Open;
    use harness_contract::{Asked, GistPart, GistTold, Moment as Kept, Principal, StepsBy};

    use super::*;
    use crate::spoken::spoken;

    const EDDY: u64 = 18;
    const TECH: u64 = 21;
    const CHIIKAWA: u64 = 39;

    fn thread(root: u64) -> Place {
        Place::Thread {
            channel: "general".into(),
            root,
        }
    }

    fn asks(by: u64, root: u64) -> GistTold {
        GistTold::Asked(Asked {
            by: Principal::Account(by),
            name: None,
            at: None,
            text: format!("<@{TECH}> is it out?"),
            heard: abi::open::Later(None),
            answered_at: vec![thread(root)],
        })
    }

    fn notices(by: u64) -> GistTold {
        GistTold::Asked(Asked {
            by: Principal::Account(by),
            name: None,
            at: Some(Spot {
                resource: thread(9).resource(),
                post: None,
                label: None,
            }),
            text: "programs #12 passed its checks".into(),
            heard: abi::open::Later(None),
            answered_at: Vec::new(),
        })
    }

    fn ends(text: &str) -> GistTold {
        GistTold::Ended {
            text: Some(text.into()),
            sources: Default::default(),
        }
    }

    fn posts(call: &str, root: u64, text: &str) -> GistTold {
        GistTold::Posted {
            part: GistPart {
                call: call.into(),
                nth: 0,
            },
            message: call.into(),
            at: Some(thread(root)),
            linked: Vec::new(),
            text: text.into(),
            with: Default::default(),
        }
    }

    fn told(kept: &[(u64, GistTold)], lines: &[(u64, u64)]) -> Vec<Moment> {
        let kept = kept.iter().zip(1..).map(|((time, told), seq)| Kept {
            seq,
            time: *time,
            told: vec![Open::of(told)],
            refused: Vec::new(),
            work: abi::open::Later(None),
            came_at_work: abi::open::Later(false),
        });
        let kept: Vec<Kept> = kept.collect();
        let spoken = spoken(kept.iter().rev(), Vec::new());
        let walkers = [Walker {
            conversation: 7,
            agent: TECH,
            spoken: &spoken,
        }];
        let lines: Vec<Line> = (lines.iter().zip(0..))
            .map(|((time, by), seq)| Line {
                seq,
                by: *by,
                time: *time,
                text: "It builds.".into(),
            })
            .collect();
        way(&walkers, &lines, &[EDDY].into(), &mut Read::default()).to_vec()
    }

    fn drawn(moments: &[Moment]) -> Vec<(u64, String)> {
        let each = moments.iter().map(|moment| {
            let what = match &moment.what {
                What::Line(_) => "line".to_owned(),
                What::Asked { .. } => "asked".to_owned(),
                What::Posted { to, .. } => format!("to {}", to.unwrap_or_default()),
                What::Among { with, said } => format!("{} {with:?}", said.len()),
            };
            (moment.time, what)
        });
        each.collect()
    }

    #[test]
    fn what_a_person_reads_stands_alone_and_what_agents_say_between_is_one_line_each() {
        let to_chiikawa = format!("<@{CHIIKAWA}> is the Mac free?");
        let way = told(
            &[
                (10, asks(EDDY, 1)),
                (20, posts("a", 2, &to_chiikawa)),
                (30, posts("b", 3, "Ran it.")),
                (40, asks(CHIIKAWA, 2)),
                (50, posts("c", 1, "It is out.")),
                (60, posts("d", 2, "Thanks.")),
            ],
            &[(45, TECH)],
        );
        let room = Some(thread(3).resource());
        assert_eq!(
            drawn(&way),
            [
                (10, "asked".to_owned()),
                (30, format!("1 {:?}", With::At(room))),
                (40, format!("2 {:?}", With::Agent(CHIIKAWA))),
                (45, "line".to_owned()),
                (50, format!("to {EDDY}")),
                (60, format!("1 {:?}", With::Agent(CHIIKAWA))),
            ]
        );
    }

    #[test]
    fn a_notice_nobody_wrote_is_no_line_and_the_steps_it_set_off_still_begin_at_it() {
        let way = told(
            &[
                (10, asks(EDDY, 1)),
                (20, posts("a", 1, "On it.")),
                (30, notices(CHIIKAWA)),
                (32, ends("It passed, so I go on.")),
                (35, notices(EDDY)),
            ],
            &[(40, TECH)],
        );
        assert_eq!(
            drawn(&way),
            [
                (10, "asked".to_owned()),
                (20, format!("to {EDDY}")),
                (35, "asked".to_owned()),
                (40, "line".to_owned()),
            ]
        );
        let times: Vec<u64> = way.last().unwrap().times().collect();
        assert_eq!(times, [20, 30, 35, 40]);
    }

    fn stepped(at: &[u64], asked: &[u64]) -> Steps {
        let mut steps = Steps::default();
        let by = asked.iter().map(|time| {
            let taken = at.iter().filter(|step| *step <= time);
            StepsBy {
                steps: taken.clone().count() as u64,
                frame: taken.max().copied().unwrap_or_default(),
            }
        });
        let by = by.collect();
        steps.land(asked, Ok(Some(by)));
        steps
    }

    #[test]
    fn the_steps_to_a_moment_begin_where_the_one_before_it_left_off_and_not_while_it_rested() {
        let kept = [
            (10, asks(EDDY, 1)),
            (20, posts("a", 1, "On it.")),
            (60, asks(EDDY, 2)),
            (90, asks(CHIIKAWA, 2)),
        ];
        let way = told(&kept, &[(40, TECH), (120, TECH), (130, CHIIKAWA)]);
        let times: BTreeSet<u64> = way.iter().flat_map(Moment::times).collect();
        let times: Vec<u64> = times.into_iter().collect();
        assert_eq!(times, [10, 20, 40, 60, 90, 120]);
        let steps = stepped(&[12, 20, 30, 40, 70, 95, 120], &times);
        let led = way.iter().filter_map(|moment| {
            let (from, leg) = moment.led_by(&steps)?;
            Some((moment.time, from, leg.steps, leg.after..leg.to))
        });
        let led: Vec<_> = led.collect();
        assert_eq!(
            led,
            [
                (20, 10, 2, 0..20),
                (40, 20, 2, 20..40),
                (120, 60, 3, 40..120),
            ]
        );
    }
}
