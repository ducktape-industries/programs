//! What a view says to its reader: the language it speaks, by theirs and those its crates bring, and the lines its
//! network puts for its sentences (README, "The language a view speaks"). The network is asked once the view has said
//! something, so it is asked for no crate that says nothing, and what it answers is kept on this device for the next time.
use ::store::PageRequest;
use borsh::{BorshDeserialize, BorshSerialize};
use design::sentence::{Pack, Put, Rules, Speech, Written};
use profile_trait::{Has, Numbers, Said, Screen, Spoken, Wording, ask};

use crate::host::{Error, Host};
use crate::{App, Context, Task, locale, store};

const ENGLISH: &str = "en";
const NONE: &str = "";

/// A crate's lines as the network has them, and the revision they were read at.
pub type Lines = (String, u64, Vec<Wording>);

/// What the network was asked and last answered: the words a view says.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Answer {
    languages: Vec<String>,
    own: Vec<String>,
    of: Vec<String>,
    spoken: Option<Spoken>,
    lines: Vec<Lines>,
}

/// One reader of a view: the languages they read, and what their network puts for the view in them.
pub(crate) struct Reader {
    kept_as: String,
    /// The view that says the words. It hears of others as of its own notify.
    view: u64,
    answer: Answer,
    /// Whether the reader's first language is none the view brings, and the network has not answered.
    waits: bool,
    _opens: Task<()>,
    /// The question that stands with the network, once this device said what it answered last time.
    hears: Option<Task<()>>,
}

/// The languages `pack` brings beside English.
fn brings(pack: &Pack) -> impl Iterator<Item = &'static str> {
    let tags = pack.languages.iter().map(|(tag, _)| *tag);
    tags.filter(|tag| *tag != ENGLISH)
}

impl App {
    /// The reader of `view` reads `languages`, the most wanted first.
    pub(crate) fn is_read_in(&mut self, view: u64, languages: Vec<String>) {
        let own: Vec<&str> = self.inner.pack.get().into_iter().flat_map(brings).collect();
        let speech = Speech::brought(locale::pick(&languages, ENGLISH, &own));
        self.speaks(view, speech);
        let pack = self
            .inner
            .pack
            .get()
            .filter(|_| self.inner.asks_its_network.get());
        let said_in = self.inner.said_in.take();
        let read = languages.clone();
        let opens = |pack| self.new(|cx| Reader::opens(view, pack, &own, read, said_in, cx));
        let reader = pack.map(opens);
        self.inner.reader.replace(reader);
        self.inner.locale.replace(languages);
    }

    /// The words this instance says, for one that goes on from its state.
    pub(crate) fn words_it_says(&self) -> Option<Answer> {
        let reader = self.inner.reader.borrow();
        let answer = reader.as_ref()?.get().answer.clone();
        answer.spoken.is_some().then_some(answer)
    }

    fn speaks(&self, view: u64, speech: Speech) {
        speech.speak();
        self.inner.speech.replace(speech);
        self.inner.forget_kept();
        self.notified(view);
    }

    /// Whether the network has yet to say if it has the reader's first language, which is none the view brings. Any answer
    /// ends it, a refusal and an unreachable node too. Until then a view that has drawn nothing publishes an empty tree.
    pub(crate) fn waits_for_its_words(&self) -> bool {
        let reader = self.inner.reader.borrow();
        reader.as_ref().is_some_and(|reader| reader.get().waits)
    }

    /// Has the network asked for each crate the view said a sentence of so far.
    pub(crate) fn asks_for_what_it_said(&mut self) {
        let Some(reader) = self.inner.reader.borrow().clone() else {
            return;
        };
        let said = self.inner.speech.borrow().heard();
        let is_asked = {
            let reader = reader.get();
            said.iter()
                .all(|of| reader.answer.of.iter().any(|asked| asked == of))
        };
        if !is_asked {
            reader.update(self, |reader, cx| {
                reader.also_says(said.into_iter().map(str::to_owned));
                if reader.hears.is_some() {
                    reader.asks_the_network(cx);
                }
            });
        }
    }
}

impl Reader {
    fn opens(
        view: u64,
        pack: &'static Pack,
        own: &[&str],
        languages: Vec<String>,
        said_in: Option<Answer>,
        cx: &mut Context<Self>,
    ) -> Self {
        let spoken: Vec<&str> = own.iter().copied().chain([ENGLISH]).collect();
        let first = &languages[..languages.len().min(1)];
        let waits = !first.is_empty() && locale::pick(first, NONE, &spoken) == NONE;
        let kept_as = format!("view-sdk/words/{}", pack.of);
        let kept = store::get::<Answer>(&cx.host(), &kept_as);
        let opens = cx.spawn(async move |this, cx| {
            let kept = kept.await.ok().flatten();
            let _ = this.update(cx, |reader, cx| {
                reader.goes_on_from(kept, cx);
                reader.asks_the_network(cx);
            });
        });
        let answer = Answer {
            languages,
            own: own.iter().map(|tag| (*tag).to_owned()).collect(),
            of: vec![pack.of.to_owned()],
            ..Answer::default()
        };
        let mut reader = Self {
            kept_as,
            view,
            answer,
            waits,
            _opens: opens,
            hears: None,
        };
        reader.goes_on_from(said_in, cx);
        reader
    }

    fn also_says(&mut self, of: impl IntoIterator<Item = String>) {
        for of in of {
            if !self.answer.of.contains(&of) {
                self.answer.of.push(of);
            }
        }
    }

    fn goes_on_from(&mut self, kept: Option<Answer>, cx: &mut Context<Self>) {
        let is_the_same = |kept: &Answer| {
            let Answer {
                languages,
                own,
                spoken,
                ..
            } = &self.answer;
            spoken.is_none() && (&kept.languages, &kept.own) == (languages, own)
        };
        let Some(kept) = kept.filter(is_the_same) else {
            return;
        };
        self.also_says(kept.of);
        self.answer.spoken = kept.spoken;
        self.answer.lines = kept.lines;
        self.speaks(cx);
    }

    fn asks_the_network(&mut self, cx: &mut Context<Self>) {
        let Answer {
            languages, own, of, ..
        } = self.answer.clone();
        let host = cx.host();
        let hears = cx.keep(
            move |reader, reading| {
                let screen = Screen {
                    languages: languages.clone(),
                    own: own.clone(),
                    of: of.clone(),
                };
                let before = (reader.answer.spoken.clone(), reader.answer.lines.clone());
                network_says(reading.host(), host.clone(), screen, before)
            },
            |reader, answer, cx| reader.hears(answer, cx),
        );
        self.hears = Some(hears);
    }

    fn hears(&mut self, answer: Result<(Spoken, Vec<Lines>), Error>, cx: &mut Context<Self>) {
        let Ok((spoken, lines)) = answer else {
            self.waits = false;
            return;
        };
        let before = self.answer.clone();
        self.answer.spoken = Some(spoken);
        self.answer.lines = lines;
        if self.answer != before {
            store::set(&cx.host(), &self.kept_as, Some(&self.answer));
        }
        let says_as_before =
            (&before.spoken, &before.lines) == (&self.answer.spoken, &self.answer.lines);
        if self.waits || !says_as_before {
            self.speaks(cx);
        }
    }

    /// Speaks what the network last answered.
    fn speaks(&mut self, cx: &mut Context<Self>) {
        self.waits = false;
        let Some(spoken) = &self.answer.spoken else {
            return;
        };
        let rules = spoken.numbers.as_ref().and_then(rules);
        let speech = match rules.filter(|_| !self.answer.lines.is_empty()) {
            Some(rules) => {
                let lines = self.answer.lines.iter().flat_map(|(_, _, lines)| lines);
                Speech::put(&spoken.language, rules, lines.map(put))
            }
            None => Speech::brought(&spoken.language),
        };
        cx.app.speaks(self.view, speech);
    }
}

fn put(wording: &Wording) -> Put {
    let Wording {
        of,
        name,
        english,
        line,
    } = wording.clone();
    Put {
        of,
        name,
        english,
        line,
    }
}

fn rules(numbers: &Numbers) -> Option<Rules> {
    let written = Written {
        plurals: &numbers.plurals,
        between: &numbers.between,
        zero: numbers.zero.chars().next()?,
        last: numbers.last,
        others: numbers.others,
        least: numbers.least,
    };
    Rules::read(written).ok()
}

/// What the network says now: the lines of each crate that moved since `before`, and the others as they were. What
/// `standing` is asked is asked again on each change.
pub async fn network_says(
    standing: Host,
    host: Host,
    screen: Screen,
    before: (Option<Spoken>, Vec<Lines>),
) -> Result<(Spoken, Vec<Lines>), Error> {
    let (was, had) = before;
    let has = was.map(|was| Has {
        language: was.language,
        worded: had.iter().map(|(of, at, _)| (of.clone(), *at)).collect(),
    });
    let asked = |after| ask::Said {
        screen: screen.clone(),
        has: has.clone(),
        page: PageRequest::resume(after, u64::MAX),
    };
    let Said { spoken, mut lines } = standing.query(asked(None)).await?;
    while let Some(after) = lines.next.take() {
        let further = host.query(asked(Some(after))).await?.lines;
        lines.items.extend(further.items);
        lines.next = further.next;
    }
    let is_the_same_language = has.is_some_and(|has| has.language == spoken.language);
    let of_crate = |(of, revision): &(String, u64)| {
        let stands =
            |(kept, at, _): &&Lines| is_the_same_language & (kept == of) & (at == revision);
        let stood = had.iter().find(stands).cloned();
        stood.unwrap_or_else(|| {
            let said = lines.items.iter().filter(|line| line.of == *of);
            (of.clone(), *revision, said.cloned().collect())
        })
    };
    let said = spoken.worded.iter().map(of_crate).collect();
    Ok((spoken, said))
}
