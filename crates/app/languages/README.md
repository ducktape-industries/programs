# languages

A person opens `Dockerfile.prod`, or your code block says `wgsl`, and it stands there in one colour. Every app
colours over a hundred programming languages by itself, wherever code is shown: a message, a page, a file, a
change. This program is where a network adds what its apps don't know yet: one more name for a language they
do (`Cargo.lock` is TOML, `.plist` is XML), or a whole language they lack (WGSL).

It keeps nothing on chain and takes no op. The app reads the additions out of the program's own code, so adding
one is a new version of this program, and every app on the network follows it with no update of its own.

First look whether you need it. A code block in a message or a page is coloured by the word after its opening
fence, so one marked with nothing, or with a word nobody uses, only wants the right one: `rust`, `sh`, `json`.

## Add a name for a language

1. Get the source of this program and start from the commit that runs: programs' guide, `## Change an app that
   runs here`, which also says what the network takes on by changing an app it came with.
2. Put the name into this program's `assets/languages.json`, on the line of its language or on a new one:

   ```json
   {"language": "toml", "names": ["cargo.lock", "poetry.lock", "uv.lock"]}
   ```

   A name is the end of the file's name after its last dot, or the whole of it, always in small letters. One name means
   one language: said twice, the test beside it fails. A name here goes before the app's own, so take none that people
   already see coloured right.
3. Build it, compare it and put it up, as that guide goes on.
4. Ask somebody to open a file of that name. It is coloured as soon as the new version runs.

## Add a whole language

It takes a grammar as well: a tree-sitter grammar built into a module that the app can run. The app's own source
builds one. It is public like this program's: clone it as programs' guide does, with `app` in place of `programs`,
and `grammars/README.md` in it goes on from there. Put `<language>.wasm` into `assets/`, its line into
`assets/LICENSES.txt`, its entry into `languages.json`, and a `section!` line for it into `program/src/lib.rs`, as the
WGSL one stands there. Read the grammar's license before you take it: everyone on the network gets a copy.

What every network would want belongs in the app, and profile's entry `reports` says where its makers hear about it. A network that wants a set of its own gives the
role `languages` to a program of its own, by the validators' vote.

# Inside languages

What the program says stands in custom sections of its code, which the app reads out of whatever program fills the
role `languages` (`Program::FILLS`):

- `ducktape.languages` is `assets/languages.json`, an entry a language with the names that mean it.
- `ducktape.language.<language>` is `assets/<language>.wasm`, a grammar for an entry whose language the app lacks, or
  colours another way than the network wants.

The format, what a module exports and how the app runs one are the app's to say: `grammars/README.md` in the `app`
repository, whose `grammars/build.py OUT <language>` builds one by a compute run on a trusted machine and writes its
crate, license and source beside it. A module is data here, as a typeface is: this repository builds no grammar, and
none under the GPL stands here.
