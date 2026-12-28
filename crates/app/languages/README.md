# languages

The programming languages a network adds to those every app colours in code by itself. The app carries 112 grammars and, for each, the names and extensions that mean it. What it lacks is said here: more names for a language it knows (`Makefile`, `Cargo.lock`, `.plist`), and whole languages (WGSL). A network's apps follow as the program's new code is Set, with no update of their own.

The `ducktape-industries/languages` program keeps nothing on chain: it takes no op and answers no query. It fills the role `languages` (`Program::FILLS`), and what it says stands in custom sections of its code, which the app reads out of whatever program fills that role:

- `ducktape.languages` is `assets/languages.json`, an entry a language with the names that mean it. A name here stands before the app's own.
- `ducktape.language.<language>` is `assets/<language>.wasm`, a grammar for an entry whose language the app lacks, or colours another way than the network wants.

The format, what a module exports and how the app runs one are the app's to say: `grammars/README.md` in the `app` repository.

## Adding a language

A name more for a language the app knows is a line of `assets/languages.json`. A language it lacks takes a module too. `grammars/build.py OUT <language>` in the `app` repository builds one, by a compute run on a trusted machine, and writes its crate, license and source beside it. Commit the module and that line of `LICENSES.txt` to `assets/`, give it its entry, and name it in `program/src/lib.rs`. A module is data here, as a typeface is: this repository builds no grammar, and none under the GPL stands here.

`wgsl.wasm` was built by `app`'s change 1471.
