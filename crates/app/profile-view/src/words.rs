//! The headless half hands the app the words this network puts for the app's own sentences and for its programs' names:
//! the app says for which it wants them, in which languages, and knows nothing of this program.
use profile_contract::ask;
use profile_trait::{Numbers, Spoken, Wording};
use view::prelude::*;
use view::sentence::{Lines, network_says};

type Said = (Option<Spoken>, Vec<Lines>);

#[derive(Default)]
pub struct AppWords {
    said: Said,
    hears: Option<Task<()>>,
}

impl AppWords {
    pub fn follow(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostWordsWanted>((), |words, wanted, cx| match wanted {
            Ok(wanted) => words.read(wanted, cx),
            Err(refusal) => refused(cx, as_is!("the words the app wants"), &refusal),
        })
        .detach();
        Self::default()
    }

    fn read(&mut self, wanted: WordsWanted, cx: &mut Context<Self>) {
        self.said = Said::default();
        let host = cx.host();
        let hears = cx.keep(
            move |words, reading| {
                let before = words.said.clone();
                has_now(reading.host(), host.clone(), wanted.clone(), before)
            },
            |words, answer, cx| match answer {
                Ok((languages, said)) => {
                    let spoken = said.0.as_ref();
                    let handed = NetworkWords {
                        languages,
                        said: spoken.and_then(|spoken| handed(spoken, &said.1)),
                    };
                    cx.host().notify::<HostNetworkWords>(handed);
                    words.said = said;
                }
                Err(refusal) => refused(cx, as_is!("what the network says for the app"), &refusal),
            },
        );
        self.hears = Some(hears);
    }
}

type Offered = Vec<(String, Option<String>)>;

async fn has_now(
    standing: Host,
    host: Host,
    wanted: WordsWanted,
    before: Said,
) -> Result<(Offered, Said), Error> {
    let WordsWanted {
        languages,
        of,
        language: name,
        own,
    } = wanted;
    let own_crate = of.first().cloned().unwrap_or_default();
    let offered = standing
        .query(ask::Languages {
            of: own_crate,
            name,
        })
        .await?;
    if languages.is_empty() {
        return Ok((offered, Said::default()));
    }
    let asked = profile_trait::ask::Spoken { languages, own, of };
    let (spoken, lines) = network_says(standing, host, asked, before).await?;
    Ok((offered, (Some(spoken), lines)))
}

fn handed(spoken: &Spoken, lines: &[Lines]) -> Option<NetworkSaid> {
    let numbers = spoken.numbers.clone()?;
    let lines: Vec<NetworkLine> = lines
        .iter()
        .flat_map(|(_, _, lines)| lines.iter().cloned().map(line))
        .collect();
    (!lines.is_empty()).then(|| NetworkSaid {
        language: spoken.language.clone(),
        numbers: written(numbers),
        lines,
    })
}

fn line(put: Wording) -> NetworkLine {
    let Wording {
        of,
        name,
        english,
        line,
    } = put;
    NetworkLine {
        of,
        name,
        english,
        line,
    }
}

fn written(numbers: Numbers) -> NumbersWritten {
    let Numbers {
        plurals,
        between,
        zero,
        last,
        others,
        least,
    } = numbers;
    NumbersWritten {
        plurals,
        between,
        zero,
        last,
        others,
        least,
    }
}

fn refused(cx: &Context<AppWords>, what: &str, refusal: &Error) {
    cx.host().log(format!("{what} refused: {refusal}"));
}
