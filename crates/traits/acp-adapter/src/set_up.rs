//! How a person gets an agent onto their computer: one line for its terminal, and the command they
//! approve afterwards. What the agent is made of lies in the folder's `bin`, which it can't write, and
//! its settings, its sign-in and what it keeps lie in `home`, the only place it writes.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, invalid};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SetUp {
    /// The line that fetches the agent in one version, writes the settings it needs, and signs the person
    /// in where it answers nobody before that. A newer version is a newer adapter's.
    pub install: String,
    /// The line that signs the person in, alone.
    pub sign_in: String,
    /// The file to start.
    pub file: String,
    pub words: Vec<String>,
    /// The folder the file needs beside itself, whose every file the approval covers.
    pub parts: Option<String>,
    /// The folder it runs in and writes.
    pub folder: String,
    /// The ports it calls. The network's tools need none.
    pub connect: Vec<u16>,
}

/// A system a product is built for, by what `uname -sm` says there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    LinuxX64,
    LinuxArm64,
    MacX64,
    MacArm64,
}

impl System {
    fn said(self) -> &'static str {
        match self {
            Self::LinuxX64 => "Linux x86_64",
            Self::LinuxArm64 => "Linux aarch64",
            Self::MacX64 => "Darwin x86_64",
            Self::MacArm64 => "Darwin arm64",
        }
    }
}

/// An archive a maker serves, of one version and known by its checksum: any other is not unpacked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fetch {
    pub address: &'static str,
    pub sha256: &'static str,
    /// Where in `bin` it is unpacked, `.` for `bin` itself.
    pub into: &'static str,
    /// How many folders its files lie under in it.
    pub under: u8,
    /// The one file wanted of it, as the archive names it. None: all of it.
    pub only: Option<&'static str>,
}

impl Fetch {
    /// An archive whose files go into `bin` as they lie in it.
    #[must_use]
    pub const fn whole(address: &'static str, sha256: &'static str) -> Self {
        Self {
            address,
            sha256,
            into: ".",
            under: 0,
            only: None,
        }
    }

    /// A package of npm's, unpacked to a folder of `bin`.
    #[must_use]
    pub const fn package(address: &'static str, sha256: &'static str, into: &'static str) -> Self {
        Self {
            address,
            sha256,
            into,
            under: 1,
            only: None,
        }
    }
}

/// In the line, `get <address> <sha256> <into> <under> [<only>]` fetches one archive.
const GET: &str = "get() { a=$1 h=$2 i=$3 n=$4; shift 4; curl -fL \"$a\" -o \"$d/got\"; \
    { sha256sum \"$d/got\" || shasum -a 256 \"$d/got\"; } 2>/dev/null | grep -q \"^$h \" || \
    { echo \"Stopped: $a is not the file it was.\" >&2; exit 1; }; \
    mkdir -p \"$i\"; tar -xf \"$d/got\" -C \"$i\" --strip-components \"$n\" \"$@\"; rm \"$d/got\"; }";

/// What the line leaves in the folder it sets an agent up in: which agent. It touches no folder that holds
/// anything else.
const MARK: &str = ".set-up-for";

/// The line that installs an agent, step by step. It ends at the first step that fails, and leaves the
/// build that stood before in its place until the new one is whole. In a step `$d` is the folder. What is
/// written to a file holds no backslash: a line has none doubled, which fish reads as one.
pub struct Line {
    folder: String,
    name: String,
    fetches: Vec<String>,
    after: Vec<String>,
}

impl Line {
    /// `builds` holds what the product `name` is fetched from on each system it is built for.
    #[must_use]
    pub fn new(folder: &str, name: &str, builds: &[(System, &[Fetch])]) -> Self {
        let mut cases = String::new();
        for (system, fetches) in builds {
            cases.push_str(&format!("\"{}\") ", system.said()));
            for fetch in *fetches {
                let Fetch {
                    address,
                    sha256,
                    into,
                    under,
                    only,
                } = fetch;
                let only = only.map_or_else(String::new, |only| format!(" {only}"));
                cases.push_str(&format!("get {address} {sha256} {into} {under}{only}; "));
            }
            cases.push_str(";; ");
        }
        let none =
            format!("echo \"There is no {name} for this system, $(uname -sm).\" >&2; exit 1");
        Self {
            folder: folder.to_owned(),
            name: name.to_owned(),
            fetches: vec![
                GET.to_owned(),
                format!("case \"$(uname -sm)\" in {cases}*) {none};; esac"),
            ],
            after: Vec::new(),
        }
    }

    /// Writes `bin/start/<name>`, a file that starts `command` with these variables set, since an approved
    /// command has none of its own. What stands in them the agent can't change.
    #[must_use]
    pub fn starts(mut self, name: &str, variables: &[(&str, &str)], command: &str) -> Self {
        let mut script = "#!/bin/sh\n".to_owned();
        for (name, value) in variables {
            script.push_str(&format!("export {name}='{value}'\n"));
        }
        script.push_str(&format!("exec {command} \"$@\"\n"));
        let at = format!("$d/new/start/{name}");
        self.fetches.push(written(&at, &script));
        self.fetches.push(format!("chmod 755 \"{at}\""));
        self
    }

    /// Writes a file into `home`, where the agent can change it.
    #[must_use]
    pub fn at_home(mut self, path: &str, text: &str) -> Self {
        self.after.push(written(&format!("$d/home/{path}"), text));
        self
    }

    /// Goes on with a step of the product's own, such as its sign-in.
    #[must_use]
    pub fn then(mut self, step: &str) -> Self {
        self.after.push(step.to_owned());
        self
    }

    #[must_use]
    pub fn text(&self) -> String {
        let Self { folder, name, .. } = self;
        let start = format!(
            "set -e; d={folder}; [ \"$(cat \"$d/{MARK}\" 2>/dev/null)\" = \"{name}\" ] || \
             [ -z \"$(ls -A \"$d\" 2>/dev/null)\" ] || \
             {{ echo \"Stopped: $d holds something else than {name}. Pick a folder of its own.\" >&2; exit 1; }}; \
             mkdir -p \"$d\"; echo \"{name}\" > \"$d/{MARK}\"; \
             mkdir -p \"$d/home\"; chmod 700 \"$d/home\"; rm -rf \"$d/new\"; mkdir \"$d/new\"; cd \"$d/new\""
        );
        let put = "cd \"$d\"; rm -rf bin; mv new bin".to_owned();
        let steps = [start].into_iter().chain(self.fetches.iter().cloned());
        let steps = steps.chain([put]).chain(self.after.iter().cloned());
        alone(&steps.collect::<Vec<_>>().join("; "))
    }
}

/// A step that runs `command` for a person at the terminal with the agent's home as its own, and nothing
/// of what their shell has set but where commands lie.
#[must_use]
pub fn at_home(folder: &str, command: &str) -> String {
    format!("env -i HOME={folder}/home PATH=\"$PATH\" TERM=\"$TERM\" BROWSER=true {command}")
}

/// A step as a line of its own, whatever shell the person uses.
#[must_use]
pub fn alone(step: &str) -> String {
    format!("sh -c '{}'", step.replace('\'', "'\\''"))
}

/// A shell's word that reads as `text`.
fn quoted(text: &str) -> String {
    let mut quoted = "\"".to_owned();
    for letter in text.chars() {
        if matches!(letter, '"' | '\\' | '$' | '`') {
            quoted.push('\\');
        }
        quoted.push(letter);
    }
    quoted.push('"');
    quoted
}

fn written(path: &str, text: &str) -> String {
    let lines: Vec<String> = text.lines().map(quoted).collect();
    let folder = path.rsplit_once('/').map_or(".", |(folder, _)| folder);
    format!(
        "mkdir -p \"{folder}\"; printf \"%s\\n\" {} > \"{path}\"",
        lines.join(" ")
    )
}

/// `folder`, where it can stand in a line for a shell as it is.
pub(crate) fn plain(folder: &str) -> Result<&str, Error> {
    let letters = |letter: char| letter.is_ascii_alphanumeric() || "/_.-".contains(letter);
    let parts = folder.strip_prefix('/').unwrap_or_default().split('/');
    let mut parts = parts.map(|part| !part.is_empty() && part != "." && part != "..");
    if folder.chars().all(letters) && parts.all(|good| good) {
        return Ok(folder);
    }
    Err(invalid(format!(
        "{folder:?} is no folder an agent can be set up in: give its whole path, like /home/ada/agents/garden, of letters, digits, /, _, . and - alone"
    )))
}
