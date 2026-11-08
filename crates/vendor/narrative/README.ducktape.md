# narrative, vendored

The narrative memory library: per agent, a profile tree of dispositions, a registry tree of
entities and states, an episode stream and the standing rules, with the harvest, consolidation,
routing and projection that keep and read them. The `narrative` program
(`crates/app/narrative`) stores a graph as rows and runs these modules over it.

## Source

- From forge `tools` at `05c4940825084bdd063351782e55c79896aa3475`, `vendor/narrative/`: the
  library at base `751c09c3a3f168aa5f91e9548c019aeae8049dda` plus the J167 callback patch,
  patched tree `a023270ad59aa2951a726d15bc397f27df3ba0da` (that directory's
  README.ducktape.md).
- Taken: Cargo.toml, Cargo.lock, README.md, DESIGN.md, and src/ belief.rs, consolidate.rs,
  harvest.rs, llm.rs, model.rs, projection.rs, routing.rs, unchanged but for the delta below.
- Left out: src/agent.rs, src/replay.rs, src/sim.rs, src/store.rs and src/main.rs (a chat host,
  a replay harness, a simulator, a file store and their binary; none of the kept modules uses
  them).

## Delta

- `Cargo.toml`: the package is `narrative-memory`, so it and the `narrative` program crate are two
  names in one build.
- `src/lib.rs`: declares the kept modules only.
- `src/routing.rs`: `RoutingTable::entries`, the (term, distillant) pairs the table matches, so
  a host indexes each distillant's terms the way the table builds them.
