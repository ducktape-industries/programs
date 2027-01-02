//! Grok Build comes as a single gzip stream rather than a tar archive. The line checks it before
//! unpacking, and replaces only the executable once it is whole.
use acp_adapter_trait::alone;

const VERSION: &str = "1.0.122";
const BUILDS: [(&str, &str, &str); 4] = [
    (
        "Linux x86_64",
        "linux-x86_64",
        "9262e819e7f808cbadb291d89b26162dd05cbb2c70c7e8e1b0cb792c7219108d",
    ),
    (
        "Linux aarch64",
        "linux-aarch64",
        "e2451e67f38d1268e1fa716b800ad1c5c458e119fa9f09ccc3340c06bedbf91b",
    ),
    (
        "Darwin x86_64",
        "macos-x86_64",
        "06f819e173c1035e7d43c4bebf027eae8fc78961d7789708ebe7af98cfc2a681",
    ),
    (
        "Darwin arm64",
        "macos-aarch64",
        "17ea93137bcd1a1658c3f28d00845bcf7506e5bab4956082a1b0e8266508cd1f",
    ),
];

pub(crate) fn line(folder: &str, sign_in: &str) -> String {
    let mut cases = String::new();
    for (system, platform, hash) in BUILDS {
        cases.push_str(&format!(
            "\"{system}\") platform={platform}; hash={hash};; "
        ));
    }
    alone(&format!(
        "set -e; umask 077; d={folder}; \
        case \"$(uname -sm)\" in {cases}*) echo \"There is no Grok Build for $(uname -sm).\" >&2; exit 1;; esac; \
        mkdir -p \"$d\"; cd \"$d\"; \
        [ ! -L .set-up-for ] && [ ! -L home ] && [ ! -L bin ] || \
        {{ echo \"Stopped: the Grok Build folder contains a link. Pick a folder of its own.\" >&2; exit 1; }}; \
        [ \"$(cat .set-up-for 2>/dev/null)\" = \"Grok Build\" ] || [ -z \"$(ls -A)\" ] || \
        {{ echo \"Stopped: $d holds something else. Pick a folder of its own for Grok Build.\" >&2; exit 1; }}; \
        echo \"Grok Build\" > .set-up-for; mkdir -p home bin; chmod 700 home; \
        tmp=$(mktemp -d \"$d/bin/get.XXXXXXXX\"); trap 'rm -rf \"$tmp\"' EXIT; \
        curl -fL \"https://x.ai/cli/grok-{VERSION}-$platform.gz\" -o \"$tmp/grok.gz\"; \
        {{ sha256sum \"$tmp/grok.gz\" || shasum -a 256 \"$tmp/grok.gz\"; }} 2>/dev/null | grep -q \"^$hash \" || \
        {{ echo \"Stopped: Grok Build is not the file it was.\" >&2; exit 1; }}; \
        gzip -dc \"$tmp/grok.gz\" > \"$tmp/grok\"; chmod 700 \"$tmp/grok\"; \
        [ ! -d bin/grok ]; mv -f \"$tmp/grok\" bin/grok; {sign_in}"
    ))
}
