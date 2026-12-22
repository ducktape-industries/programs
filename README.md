# programs

The ducktape program SDK, system programs and applications.
The host and kernel ABI come from the revision pinned in `Cargo.toml`. Native consumers
that link core alongside the SDK use that same revision so their ABI types agree.

## Guides

- [Development and builds](docs/development.md)
- [Opt-in agent-ready founding and default agents](crates/sdk/founding/agents/README.md)
- [Writing a program](crates/system/programs/README.md)
- [Roles and accounts](docs/roles.md)
- [SDK](docs/sdk.md)
- [Building an agent workspace](docs/ducktape-for-self-improvement.md)
- [Tool files](docs/tool-files.md)
- [Widgets](docs/widgets.md)

## Crate contracts

- [abi (from the pinned host)](docs/abi.md)
- [crates/sdk/error](crates/sdk/error/README.md)
- [crates/sdk/program](crates/sdk/program/README.md)
- [crates/sdk/store](crates/sdk/store/README.md)
- [crates/sdk/conformance](crates/sdk/conformance/README.md)
- [crates/sdk/describe](crates/sdk/describe/README.md)
- [crates/sdk/ducklink](crates/sdk/ducklink/README.md)
- [crates/sdk/view-wire](crates/sdk/view-wire/README.md)
- [crates/sdk/view](crates/sdk/view/README.md)
- [crates/sdk/view-derive](crates/sdk/view-derive/README.md)
- [crates/sdk/design](crates/sdk/design/README.md)
- [crates/sdk/policy-view](crates/sdk/policy-view/README.md)
- [crates/sdk/markdown](crates/sdk/markdown/README.md)
- [crates/system/programs](crates/system/programs/README.md)
- [crates/system/valset](crates/system/valset/README.md)
- [crates/system/identity](crates/system/identity/README.md)
- [crates/system/blobs](crates/system/blobs/README.md)
- [crates/system/awaits](crates/system/awaits/README.md)
- [crates/system/halo](crates/system/halo/README.md)
- [crates/system/scheduler](crates/system/scheduler/README.md)
- [crates/system/access](crates/system/access/README.md)
- [crates/system/ownership](crates/system/ownership/README.md)
- [crates/system/crosspond](crates/system/crosspond/README.md)
- [crates/app/chat](crates/app/chat/README.md)
- [crates/app/chat-view](crates/app/chat-view/README.md)
- [crates/app/forge](crates/app/forge/README.md)
- [crates/app/forge-view](crates/app/forge-view/README.md)
- [crates/app/actions](crates/app/actions/README.md)
- [crates/app/actions-pods](crates/app/actions-pods/README.md)
- [crates/app/activity](crates/app/activity/README.md)
- [crates/app/files](crates/app/files/README.md)
- [crates/app/files-view](crates/app/files-view/README.md)
- [crates/app/attribution](crates/app/attribution/README.md)
- [crates/app/connect](crates/app/connect/README.md)
- [crates/app/wake](crates/app/wake/README.md)
- [crates/app/egress](crates/app/egress/README.md)
- [crates/halo-extension-speech/chain](crates/halo-extension-speech/chain/README.md)
- [crates/app/speech-view](crates/app/speech-view/README.md)
- [crates/app/harness](crates/app/harness/README.md)
- [crates/app/members-view](crates/app/members-view/README.md)
- [crates/app/node-view](crates/app/node-view/README.md)
- [crates/app/explorer-view](crates/app/explorer-view/README.md)
- [crates/app/apps-view](crates/app/apps-view/README.md)
- [crates/app/updates](crates/app/updates/README.md)
- [crates/app/updates-view](crates/app/updates-view/README.md)
- [crates/app/approvals-view](crates/app/approvals-view/README.md)
- [crates/app/settings-view](crates/app/settings-view/README.md)
- [crates/lib/gitcore](crates/lib/gitcore/README.md)
- [crates/lib/borsh-json](crates/lib/borsh-json/README.md)
- [crates/lib/state-proof](crates/lib/state-proof/README.md)

## License

[Apache-2.0](LICENSE). What others made keeps its own license, beside it: each crate under `crates/vendor`,
the typefaces in `crates/sdk/design/assets/fonts`, Phaser in `crates/app/town-view/web/vendor`, and
Unicode's emoji list in `crates/app/conversations/src/emoji.rs`.
