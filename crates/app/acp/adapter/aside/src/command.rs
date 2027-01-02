//! The protocol on one side of aside.pl, and on the other the two streams of Aside 2.26.1229,
//! in pieces chosen here. Each call of the command finishes unasked.
use std::fs::{File, read_to_string, write};
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use acp_adapter_trait::{Adapter, Value, json};
use tempfile::TempDir;

use crate::AcpAdapterAside as It;

const PLAYED: &str = r#"#!/bin/sh
printf "%s\n" "$*" >> ran
case "$1 $2" in
"session stop") echo "Stopped session $3 (running)" ;;
"session inspect") cat inspected 2>/dev/null || { echo "Error: Session not found" >&2; exit 1; } ;;
*) cat err >&2; cat out; exit "$EXIT" ;;
esac
"#;

const DRIVER: &str = r#"
require './aside.pl';
while (<STDIN>) {
    if (/^err (.*)/) { works(pack('H*', $1)) }
    elsif (/^out (.*)/) { words(pack('H*', $1)) }
    else { heard($_) }
}
1 while listen_to();
"#;
const SESSION: &str = "np5bcIErnqK4hmxt";
const BEGUN: &str = "created new session: np5bcIErnqK4hmxt\n";

struct Mac(TempDir);

impl Mac {
    fn new() -> Self {
        let mac = Self(tempfile::tempdir().unwrap());
        let file = mac.0.path().join("aside");
        write(&file, PLAYED).unwrap();
        std::fs::set_permissions(&file, PermissionsExt::from_mode(0o755)).unwrap();
        mac.put("aside.pl", include_str!("../aside.pl"));
        mac.put("err", "");
        mac.put("out", "");
        mac.is_now("idle");
        mac
    }

    fn put(&self, name: &str, text: &str) {
        write(self.0.path().join(name), text).unwrap();
    }

    fn is_now(&self, status: &str) {
        let context = json!({ "usedTokens": 14_690, "totalTokens": 500_000 });
        let session = json!({ "id": SESSION, "status": status, "contextWindow": context });
        self.put(
            "inspected",
            &json!({ "session": session, "error": null }).to_string(),
        );
    }

    fn ran(&self) -> String {
        read_to_string(self.0.path().join("ran")).unwrap()
    }

    fn run(&self, args: &[&str], lines: &[String], exit: u8) -> Vec<Value> {
        let home = self.0.path();
        self.put("lines", &format!("{}\n", lines.join("\n")));
        let input = File::open(home.join("lines")).unwrap();
        let output = Command::new("perl")
            .args(args)
            .current_dir(home)
            .env("HOME", home)
            .env("ASIDE_CLI", home.join("aside"))
            .env("EXIT", exit.to_string())
            .stdin(input)
            .output()
            .unwrap();
        let errors = String::from_utf8(output.stderr).unwrap();
        assert!(output.status.success(), "{errors}");
        assert_eq!(errors, "");
        let words = String::from_utf8(output.stdout).unwrap();
        words.lines().map(|line| line.parse().unwrap()).collect()
    }

    fn begins(&self) -> String {
        let init = ask("initialize", json!({"protocolVersion":1}));
        let new = ask("session/new", json!({"cwd":"/", "mcpServers":[]}));
        let said = self.run(&["aside.pl"], &[init, new], 0);
        let opening = It::opens(&said[0]["result"], "You tend the garden.").unwrap();
        assert_eq!((opening.asks_first, opening.meta), (None, None));
        said[1]["result"]["sessionId"].as_str().unwrap().to_owned()
    }

    fn says(&self, lines: &[String], exit: u8) -> Vec<String> {
        self.run(&["-e", DRIVER], lines, exit)
            .iter()
            .map(told)
            .collect()
    }
}

fn ask(method: &str, params: Value) -> String {
    json!({ "jsonrpc":"2.0", "method":method, "id":1, "params":params }).to_string()
}

fn prompt(talk: &str, text: &str) -> String {
    let content = json!([{ "type":"text", "text":text }]);
    ask(
        "session/prompt",
        json!({ "sessionId":talk, "prompt":content }),
    )
}

fn part(on: &str, bytes: impl AsRef<[u8]>) -> String {
    let hex: String = bytes.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    format!("{on} {hex}")
}

fn told(said: &Value) -> String {
    let update = &said["params"]["update"];
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let words = text(&update["content"]["text"]);
    let step = text(&update["toolCallId"]);
    let step = step.rsplit('-').next().unwrap_or_default();
    match update["sessionUpdate"].as_str() {
        Some("agent_message_chunk") => format!("words: {words}"),
        Some("agent_thought_chunk") => format!("thinks: {words}"),
        Some("tool_call") => format!(
            "{} {step}: {}",
            text(&update["kind"]),
            text(&update["title"])
        ),
        Some("tool_call_update") => format!("{} {step}", text(&update["status"])),
        Some("usage_update") => format!("holds {} of {}", update["used"], update["size"]),
        _ => match &said["result"] {
            Value::Null => format!(
                "{}: {}",
                said["error"]["code"],
                text(&said["error"]["message"])
            ),
            result => result.to_string(),
        },
    }
}

#[test]
fn the_steps_and_headings_are_the_same_however_the_pipe_is_read() {
    let mac = Mac::new();
    let clock = "\nget_time()\n\n > Thursday, December 31, 2026\n";
    let search = "\nwebsearch(objective: 'Auckland\\'s forecast (tomorrow).',\n     search_queries: [\n       'Auckland weather',\n       \"Auckland's rain\"\n     ],\n     max_age_seconds: 600) [call_e6e4|fc_0c0f]\n";
    let page = "\n > # A page\n\nThinking: of you\n\nget_time()\n\nrepl(title: 'Buy it')\n";
    let heading = "Thinking: **예보 비교**\n\n";
    let two = "\n\nwebfetch(url: 'https://example.org/a')\n\nrepl(title: 'Open B',\n     code: \"await openTab('https://example.org/b')\")\n\n > 27\n\n > 28\n";
    let trace = format!("{BEGUN}{clock}{search}{page}{heading}{two}");
    for width in [1, trace.len()] {
        let mut lines = vec![prompt(&mac.begins(), "- 내일 따뜻해?")];
        lines.extend(
            trace
                .as_bytes()
                .chunks(width)
                .map(|chunk| part("err", chunk)),
        );
        lines.push(part("out", "Yes."));
        assert_eq!(
            mac.says(&lines, 0),
            [
                "other 1: get_time",
                "completed 1",
                "search 2: Auckland weather, Auckland's rain",
                "completed 2",
                "thinks: **예보 비교**\n\n",
                "fetch 3: https://example.org/a",
                "execute 4: Open B",
                "completed 3",
                "completed 4",
                "words: Yes.",
                "holds 14690 of 500000",
                r#"{"stopReason":"end_turn"}"#
            ]
        );
    }
    let ran = mac.ran();
    assert!(
        ran.starts_with("exec -- What you answer is read as Markdown"),
        "{ran}"
    );
    let asked = format!("\n\n- 내일 따뜻해?\nsession inspect --json {SESSION}\n");
    assert!(ran.ends_with(&asked), "{ran}");
}

#[test]
fn a_session_name_and_a_source_can_both_be_in_pieces() {
    let mac = Mac::new();
    let lines = [
        prompt(&mac.begins(), "How warm?"),
        part("err", "created new sess"),
        part("out", b"27\xc2"),
        part("out", b"\xb0C <citation re"),
        part("err", format!("ion: {SESSION}\n")),
        part("out", "fs=\"a\">[A](https://example.org/a)</cita"),
        part("out", "tion>, <30\n"),
    ];
    assert_eq!(
        mac.says(&lines, 0),
        [
            "words: 27",
            "words: °C ",
            "words: [A](https://example.org/a)",
            "words: , <30\n",
            "holds 14690 of 500000",
            r#"{"stopReason":"end_turn"}"#
        ]
    );
}

#[test]
fn a_talk_goes_on_in_a_later_process_until_aside_has_it_no_more() {
    let mac = Mac::new();
    let talk = mac.begins();
    mac.put("err", BEGUN);
    let first = mac.says(&[prompt(&talk, "Is it warm?")], 0);
    assert_eq!(
        first,
        ["holds 14690 of 500000", r#"{"stopReason":"end_turn"}"#]
    );
    mac.is_now("running");
    let load = ask(
        "session/load",
        json!({"sessionId":talk,"cwd":"/", "mcpServers":[]}),
    );
    mac.put("err", &format!("continuing existing session: {SESSION}\n"));
    mac.put("out", "Yes.");
    let next = mac.says(&[load.clone(), prompt(&talk, "And tomorrow?")], 0);
    assert_eq!(
        next,
        [
            "{}",
            "words: Yes.",
            "holds 14690 of 500000",
            r#"{"stopReason":"end_turn"}"#
        ]
    );
    let resumed = format!("session stop {SESSION}\nsession resume {SESSION} -- And tomorrow?\n");
    assert!(mac.ran().contains(&resumed), "{}", mac.ran());
    std::fs::remove_file(mac.0.path().join("inspected")).unwrap();
    let never = ask("session/load", json!({"sessionId":"0".repeat(32)}));
    for missing in [load, never] {
        assert_eq!(mac.says(&[missing], 0), ["-32002: Session not found"]);
    }
}

#[test]
fn a_stop_waits_for_the_session_name_and_stops_only_the_talk_asked_about() {
    let mac = Mac::new();
    let talk = mac.begins();
    let stop = |id: &str| {
        json!({"jsonrpc":"2.0", "method":"session/cancel", "params":{"sessionId":id}}).to_string()
    };
    let begin = prompt(&talk, "Compare five recipes.");
    mac.put("err", BEGUN);
    let lines = [begin.clone(), stop(&talk), stop(&talk)];
    assert_eq!(
        mac.says(&lines, 1),
        ["holds 14690 of 500000", r#"{"stopReason":"cancelled"}"#]
    );
    assert_eq!(
        mac.ran()
            .matches(&format!("session stop {SESSION}\n"))
            .count(),
        1
    );
    let other = [begin, stop(&mac.begins())];
    assert_eq!(
        mac.says(&other, 0),
        ["holds 14690 of 500000", r#"{"stopReason":"end_turn"}"#]
    );
    assert_eq!(mac.ran().matches("session stop").count(), 1);
}

#[test]
fn losing_the_client_before_the_session_name_still_stops_aside() {
    let mac = Mac::new();
    mac.put("err", BEGUN);
    let begin = prompt(&mac.begins(), "Compare five recipes.");
    mac.run(&["aside.pl"], &[begin], 1);
    assert!(
        mac.ran().contains(&format!("session stop {SESSION}\n")),
        "{}",
        mac.ran()
    );
}

#[test]
fn a_turn_that_fails_says_why() {
    let mac = Mac::new();
    let talk = mac.begins();
    let asks = [prompt(&talk, "Will it rain?")];
    mac.put("err", "Error: Aside isn't running on this machine.\n");
    assert_eq!(
        mac.says(&asks, 1),
        ["-32603: Aside isn't running on this machine."]
    );
    mac.is_now("interrupted");
    mac.put("err", BEGUN);
    let why = "-32603: It was stopped in Aside itself.";
    assert_eq!(mac.says(&asks, 1), ["holds 14690 of 500000", why]);
}
