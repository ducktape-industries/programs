//! The runs a sound is written down by: whether this computer is of the kind one of the params'
//! engines is for, that engine and the model fetched once into a line of their own, and the pieces
//! heard with them. Each run opens the folders its engine names and no other.
use abi::BlobId;
use abi::role::halo::{Content, Keep, KeptAs, KeptFiles, Line, LineUse, Place, Step, Steps};
use transcripts::{Config, Engine, Fetched, Said};

pub(crate) const UNFETCHED: i32 = 3;
const MODEL: &str = "model";
const VOICES: &str = "voices";
const WORDS: &str = "words";
const LOG: &str = "log";
const HTTPS_AND_NAMES: [u16; 2] = [443, 53];
const THREADS_THAT_WAIT_ASLEEP: [&str; 2] = ["OMP_WAIT_POLICY", "passive"];
const HEARD_AFTER: &str = "<asr_text>";

const WHICH: &str = "uname -sm";

const FETCH: &str = r#"set -eu
held=$TREE/model
fetched() {
  echo "fetching $2"
  curl -fsSL -o "$1" "$2"
  if command -v sha256sum >/dev/null; then
    sum=$(sha256sum <"$1")
  else
    sum=$(shasum -a 256 <"$1")
  fi
  if [ "${sum%% *}" != "$3" ]; then
    echo "$2 is not the file its sha256 names"
    exit 1
  fi
}
mkdir -p "$held/engine"
fetched "$TREE/engine.tar.gz" "$1" "$2"
tar -xzf "$TREE/engine.tar.gz" -C "$held/engine"
fetched "$held/hearing.gguf" "$3" "$4"
fetched "$held/model.gguf" "$5" "$6"
"#;

const HEAR: &str = r#"set -eu
held=$TREE/model
if [ ! -e "$held/model.gguf" ]; then
  exit 3
fi
mkdir -p "$TREE/words"
threads=$(nproc 2>/dev/null || getconf _NPROCESSORS_ONLN)
if [ "$threads" -gt 4 ]; then
  threads=4
fi
for voice in "$TREE/voices/"*; do
  "$held/engine/$1" -m "$held/model.gguf" --mmproj "$held/hearing.gguf" --audio "$voice" \
    -p Transcribe. --temp 0 --no-warmup -c "$2" -t "$threads" --poll 0 \
    --device none --no-mmproj-offload >"$TREE/words/${voice##*/}" </dev/null
done
"#;

pub(crate) struct Asked<'a> {
    pub name: String,
    pub with: &'a Config,
    pub engine: &'a Engine,
    pub line: String,
}

pub(crate) fn which(name: &str, place: usize, engine: &Engine) -> Steps {
    let step = step(WHICH, Vec::new(), Vec::new());
    steps(format!("{name}-which-{place}"), &engine.folders, step)
}

pub(crate) fn is_for(engine: &Engine, kept: &KeptFiles) -> bool {
    let mut lines = kept.tail.lines().map(str::trim_end);
    lines.any(|line| line.ends_with(engine.system.as_str()))
}

impl Asked<'_> {
    pub(crate) fn fetch(&self) -> Steps {
        let files = [&self.engine.archive, &self.with.hearing, &self.with.model];
        let named = |file: &Fetched| [file.url.clone(), file.sha256.clone()];
        let args = files.into_iter().flat_map(named).collect();
        let step = step(
            FETCH,
            args,
            vec![LineUse {
                line: 0,
                writes: true,
            }],
        );
        Steps {
            connect: Some(HTTPS_AND_NAMES.to_vec()),
            lines: self.lines(),
            ..steps(format!("{}-fetch", self.name), &self.engine.folders, step)
        }
    }

    pub(crate) fn hear(&self, pieces: Vec<Vec<u8>>, time: &str) -> Steps {
        let args = vec![self.engine.program.clone(), self.with.context.to_string()];
        let step = step(
            HEAR,
            args,
            vec![LineUse {
                line: 0,
                writes: false,
            }],
        );
        let voice = |(place, wav): (usize, Vec<u8>)| Place {
            path: format!("{VOICES}/{place:06}"),
            content: Content::Bytes(wav),
            exec: false,
        };
        Steps {
            lines: self.lines(),
            places: pieces.into_iter().enumerate().map(voice).collect(),
            keep: vec![Keep {
                folder: WORDS.to_owned(),
                kept: KeptAs::Files,
            }],
            ..steps(format!("{}-{time}", self.name), &self.engine.folders, step)
        }
    }

    fn lines(&self) -> Vec<Line> {
        vec![Line {
            name: self.line.clone(),
            at: MODEL.to_owned(),
        }]
    }
}

fn step(script: &str, args: Vec<String>, lines: Vec<LineUse>) -> Step {
    let head = ["sh", "-c", script, "transcripts"].map(str::to_owned);
    let env = THREADS_THAT_WAIT_ASLEEP.map(str::to_owned);
    Step {
        argv: head.into_iter().chain(args).collect(),
        env: vec![env.into()],
        workdir: None,
        toolchain: None,
        lines,
        lend: Vec::new(),
    }
}

fn steps(name: String, folders: &[String], step: Step) -> Steps {
    Steps {
        name,
        read: folders.to_vec(),
        toolchains: Vec::new(),
        connect: None,
        lines: Vec::new(),
        places: Vec::new(),
        steps: vec![step],
        keep: Vec::new(),
    }
}

/// The blobs what each piece says is in, piece by piece.
pub(crate) fn words(kept: &KeptFiles) -> Vec<Vec<BlobId>> {
    let mut pieces: Vec<_> = (kept.files.iter())
        .filter(|file| file.path.starts_with(WORDS))
        .collect();
    pieces.sort_by(|one, other| one.path.cmp(&other.path));
    pieces.into_iter().map(|file| file.chunks.clone()).collect()
}

/// The blob a run's log is in, by which all it left is found.
pub(crate) fn log(kept: &KeptFiles) -> Option<BlobId> {
    let log = kept.files.iter().find(|file| file.path == LOG)?;
    log.chunks.first().copied()
}

pub(crate) fn why(kept: &KeptFiles) -> String {
    format!("{}: {}", kept.line, kept.tail.trim())
}

pub(crate) fn said(heard: &[String]) -> Said {
    let words = |piece: &String| {
        let said = piece.split_once(HEARD_AFTER);
        said.map_or(piece.as_str(), |(_, said)| said)
            .trim()
            .to_owned()
    };
    let words: Vec<String> = heard
        .iter()
        .map(words)
        .filter(|said| !said.is_empty())
        .collect();
    match words.is_empty() {
        true => Said::Nothing,
        false => Said::Words(words.join(" ")),
    }
}
