# programs — the wasm32 gates. Every wasm artifact is a build output under
# $(BUILD_TARGET); none is committed.
CARGO ?= cargo
WASM_OPT ?= wasm-opt

# What a program links: abi, program and store build for wasm32 with nothing else.
PROGRAM_LINKABLE := abi program store

crates_with = $(sort $(notdir $(patsubst %/Cargo.toml,%,$(shell grep -l '$1' crates/system/*/Cargo.toml crates/app/*/Cargo.toml))))
# Every program, system, app and extension: each crate under crates/system or crates/app, and
# each extension's chain crate (crates/halo-extension-<name>/chain, named <name>), whose folder
# holds its two wasm crates: program/ (`<name>-program`: the `alloc`/`call` exports, and for an
# extension with node code (crates/halo-extension-<name>/halo) its `halo_call` too) and describe/
# (`<name>-describe`: its `ducktape.describe` module). A program whose ops can take something away
# holds a third, warning/ (`<name>-warning`: its `ducktape.warning` module). The program crate
# itself builds one shape, a library its wasm crates and founding link. Whatever only speaks to a
# program links its contract crate (CONTRACTS). founding's build script reads the same list and
# refuses a program whose wasm crates or contract are missing or misnamed, and any other crate that
# links its code.
PROGRAM_ENTRIES := $(wildcard crates/system/*/program/Cargo.toml crates/app/*/program/Cargo.toml crates/halo-extension-*/chain/program/Cargo.toml)
program_names = $(foreach m,$(patsubst %/,%,$(dir $(patsubst %/Cargo.toml,%,$1))),$(if $(filter crates/halo-extension-%,$m),$(patsubst crates/halo-extension-%/chain,%,$m),$(notdir $m)))
ALL_PROGRAMS := $(sort $(call program_names,$(PROGRAM_ENTRIES)))
PROGRAMS := $(ALL_PROGRAMS)
WARNED_PROGRAMS := $(sort $(call program_names,$(wildcard $(PROGRAM_ENTRIES:/program/Cargo.toml=/warning/Cargo.toml))))
CONTRACTS := $(sort $(shell sed -n 's/^name = "\(.*\)"$$/\1/p' crates/system/*/contract/Cargo.toml crates/app/*/contract/Cargo.toml crates/halo-extension-*/contract/Cargo.toml))
# A program whose wasm supplies getrandom's custom backends says `host_random = true` in its
# program crate, as a view does in its own.
HOST_RANDOM_PROGRAMS := $(sort $(call program_names,$(shell grep -l '^host_random = true' $(PROGRAM_ENTRIES))))

# Views are wasm32 cdylibs. A view that ships says so in its Cargo.toml,
# `ships = true` under `[package.metadata.ducktape]`, and names the program a
# founding packs it into with `rides` (chat-view rides chat, settings-view the
# programs role; explorer-view ships alone): `wasm-views` builds them all, and
# gates and places the ones VIEWS names.
# `example-view`, the view a new author reads first, is a workspace member
# (fmt, clippy and its tests are the workspace's) that ships nothing: it would
# ride identity, which ships members-view. `view-wasm-check` builds it for
# wasm32 so its `export_view!` cannot rot.
SHIPPING_VIEWS := $(call crates_with,^ships = true)
VIEWS := $(SHIPPING_VIEWS)

# What a wasm32 view may link. A crate a view links must never reach the
# signing/identity graph (blst does not build for wasm32, and a view has no
# business holding keys). Every contract crate is here, since a view may speak
# to any program.
VIEW_LINKABLE := ducklink program view-wire view design store policy-view markdown settings-view $(CONTRACTS)
VIEW_FORBIDDEN := blst commonware-cryptography wasm-bindgen js-sys web-sys

# Cargo uses this directory for both workspaces.
BUILD_TARGET := $(abspath $(or $(CARGO_TARGET_DIR),target))
# The Cargo.toml profile every wasm build below comes out of: `release`, the
# bytes a release ships (`make wasm-founding`), or `fast`, the edit loop's
# (`make dev` builds with it) and the merge line's (gates.toml#wasm), whose
# views wasm-opt skips. Each profile has its own output dir,
# so fast bytes are never where release bytes are read from. Only the command
# line sets it, never the environment: a shell that exports it must not turn
# the next founding's code into fast bytes.
WASM_PROFILE = release
WASM_OUT = $(BUILD_TARGET)/wasm32-unknown-unknown/$(WASM_PROFILE)
# The artifacts wasm-modules leaves there (the target dir may hold others).
ARTIFACTS := $(foreach a,$(PROGRAMS) $(VIEWS),$(subst -,_,$(a)).wasm) $(foreach p,$(PROGRAMS),$(subst -,_,$(p)).describe.wasm) $(foreach p,$(filter $(WARNED_PROGRAMS),$(PROGRAMS)),$(subst -,_,$(p)).warning.wasm) $(foreach p,$(PROGRAMS),$(p).schema $(p).tools)

# A wasm artifact is the same bytes from any checkout on any machine of one
# host triple: panic locations would otherwise carry this checkout's, cargo's
# and the toolchain's absolute paths. Across host triples (a Mac and a Linux
# box) the bytes differ and no flag here changes that: cargo mixes the host
# into the `-C metadata` of every crate with a build script or a proc macro
# beneath it. The reference host is x86_64-unknown-linux-gnu (owner,
# 2026-10-09): bytes someone will compare by hash (a founding, a release) are
# built there, and a Mac's build is a development build.
CARGO_HOME_DIR := $(or $(CARGO_HOME),$(HOME)/.cargo)
SYSROOT := $(shell rustc --print sysroot)
# Where the rust-src component is installed (rust-analyzer asks for it), rustc
# names std's sources by their place under the sysroot, not by /rustc/<commit>
# as it does without it. The last matching remap wins: both read /rustc/<commit>.
RUSTC_COMMIT := $(shell rustc -vV | sed -n 's/^commit-hash: //p')
WASM_RUSTFLAGS := --remap-path-prefix=$(CURDIR)=/build --remap-path-prefix=$(CARGO_HOME_DIR)=/cargo --remap-path-prefix=$(SYSROOT)=/rustc --remap-path-prefix=$(SYSROOT)/lib/rustlib/src/rust=/rustc/$(RUSTC_COMMIT)
# Locked: a build takes its dependencies from the Cargo.lock its commit holds and leaves that file
# as it is. `make dev` runs the native tests first, which write a lock an edited Cargo.toml changed.
WASM_CARGO := RUSTFLAGS="$(WASM_RUSTFLAGS)" $(CARGO) build --locked --target wasm32-unknown-unknown
WASM_BUILD = $(WASM_CARGO) --profile $(WASM_PROFILE)
# A view whose wasm supplies getrandom's custom backends from host.random says `host_random = true`
# under `[package.metadata.ducktape]`: every view that links mls-member, as files-sealed does, since
# mls-member exports those backends. Those views build with getrandom's custom cfg, every other
# crate with none, so no other artifact's bytes move.
HOST_RANDOM := $(call crates_with,^host_random = true)
HOST_RANDOM_CFG := --cfg getrandom_backend=\"custom\"
HOST_RANDOM_CARGO := RUSTFLAGS="$(WASM_RUSTFLAGS) $(HOST_RANDOM_CFG)" $(CARGO) build --locked --target wasm32-unknown-unknown
HOST_RANDOM_BUILD = $(HOST_RANDOM_CARGO) --profile $(WASM_PROFILE)
# The view gate: wasm-opt, then the ABI check; `--fast` skips wasm-opt for
# any profile but release (tools/view-gate.sh).
VIEW_GATE = tools/view-gate.sh $(if $(filter release,$(WASM_PROFILE)),,--fast)

# Every program's wasm crates and the founding procedure build in one cargo invocation, in one
# target dir, so each library they link builds once for all of them. A program in
# HOST_RANDOM_PROGRAMS builds its program crate in a second invocation with getrandom's custom
# cfg, in a target dir of its own, since one invocation has one RUSTFLAGS; its describe
# and warning crates build with the rest. Both build every program whatever PROGRAMS names, and `make dev` builds
# the same package sets, so a program's bytes never depend on what a command narrowed to. A `+` recipe hands cargo make's jobserver, so the views' invocations under
# `make -j` share its -j with this one.
PROGRAMS_TARGET = $(BUILD_TARGET)/programs
HOST_RANDOM_TARGET = $(BUILD_TARGET)/programs-host-random
built_in = $1/wasm32-unknown-unknown/$(WASM_PROFILE)
program_built = $(call built_in,$(if $(filter $1,$(HOST_RANDOM_PROGRAMS)),$(HOST_RANDOM_TARGET),$(PROGRAMS_TARGET)))/$(subst -,_,$1)_program.wasm
pure_built = $(call built_in,$(PROGRAMS_TARGET))/$(subst -,_,$1)_$2.wasm
PROGRAMS_PACKAGES = $(addprefix -p ,$(addsuffix -program,$(filter-out $(HOST_RANDOM_PROGRAMS),$(ALL_PROGRAMS))) $(addsuffix -describe,$(ALL_PROGRAMS)) $(addsuffix -warning,$(WARNED_PROGRAMS))) -p founding-procedure
HOST_RANDOM_PROGRAMS_PACKAGES = $(addprefix -p ,$(addsuffix -program,$(HOST_RANDOM_PROGRAMS)))
# place FROM,TO: an artifact lands under a temporary name and is renamed into place,
# so a reader of $(WASM_OUT) never sees half of one.
place = cp $1 $2.part && mv -f $2.part $2
# place_pure NAME,SHAPE: a program's describe or warning module, placed and ABI-checked.
place_pure = $(call place,$(call pure_built,$1,$2),$(WASM_OUT)/$(subst -,_,$1).$2.wasm) && python3 tools/check-describe-abi.py $(WASM_OUT)/$(subst -,_,$1).$2.wasm
export CARGO BUILD_TARGET WASM_PROFILE WASM_OUT WASM_BUILD HOST_RANDOM HOST_RANDOM_BUILD WASM_OPT
export HOST_RANDOM_PROGRAMS PROGRAMS_TARGET HOST_RANDOM_TARGET VIEWS_TARGET HOST_RANDOM_VIEWS_TARGET
export ALL_PROGRAMS SHIPPING_VIEWS PROGRAMS_PACKAGES HOST_RANDOM_PROGRAMS_PACKAGES VIEWS_PACKAGES HOST_RANDOM_VIEWS_PACKAGES

.PHONY: dev wasm-why new-program new-view scaffold-check
.PHONY: program-wasm-check wasm-programs wasm-views view-wasm-check test

# `make dev P=forge` / `V=forge-view` narrow the loop to one artifact.
DEV_PROGRAMS = $(if $(or $P,$V),$P,$(PROGRAMS))
DEV_VIEWS = $(if $(or $P,$V),$V,$(VIEWS))

## the edit loop: runs the native tests of the crates whose test binaries
## cargo rebuilt, then rebuilds the programs and views cargo finds stale and
## gates the rebuilt views (ABI: wasm-tools, python3); one line per artifact.
## It builds with the fast profile; `make dev WASM_PROFILE=release` builds
## and gates the bytes that ship (Binaryen wasm-opt 132 too).
dev: WASM_PROFILE = fast
dev:
	@tools/dev.sh "$(DEV_PROGRAMS)" "$(DEV_VIEWS)"

## where a view's bytes go: `twiggy top` over a release build that keeps its
## names (`--profile why`: release + `strip = "debuginfo"`, the name section
## kept, its own output dir, so the release artifact is untouched). Install:
## `cargo install twiggy`.
wasm-why:
	@test -n "$V" || { echo "usage: make wasm-why V=<view>"; exit 1; }
	@command -v twiggy >/dev/null || { echo "twiggy is not on PATH: cargo install twiggy"; exit 1; }
	@$(if $(filter $V,$(HOST_RANDOM)),$(HOST_RANDOM_CARGO),$(WASM_CARGO)) --target-dir $(BUILD_TARGET) --profile why -p $V
	twiggy top -n 25 $(BUILD_TARGET)/wasm32-unknown-unknown/why/$(subst -,_,$V).wasm

## scaffolds crates/app/NAME in valset's shape, with its contract/, program/ and describe/
## crates, and adds its line to founding's Cargo.toml; every list finds it by its
## folder. `make dev P=NAME` must pass on it.
new-program:
	@test -n "$(NAME)" || { echo "usage: make new-program NAME=<program>"; exit 1; }
	@tools/scaffold.sh program $(NAME)

## scaffolds crates/app/NAME (NAME ends in -view) over the program it names,
## in members-view's shape, shipping and riding that program (its Cargo.toml's
## `[package.metadata.ducktape]`).
new-view:
	@test -n "$(NAME)" || { echo "usage: make new-view NAME=<program>-view"; exit 1; }
	@tools/scaffold.sh view $(NAME)

## new-program and new-view in a throwaway worktree, then `make dev` and the
## wasm build over what they wrote (tools/scaffold-check.sh).
scaffold-check:
	@tools/scaffold-check.sh

## builds abi, program and store for wasm32-unknown-unknown.
program-wasm-check:
	@for crate in $(PROGRAM_LINKABLE); do \
	  $(CARGO) build --target wasm32-unknown-unknown -p $$crate || exit 1; \
	done; \
	echo "abi, program and store build for wasm32"

## builds every program's code into $(WASM_OUT)/<name>.wasm and its describe
## module (the `alloc`/`describe` exports over its `describe` fn, no imports) into
## $(WASM_OUT)/<name>.describe.wasm, the same module over `warning` for a program that
## holds a warning/ crate into $(WASM_OUT)/<name>.warning.wasm, both ABI-checked, and the
## founding procedure (crates/sdk/founding-procedure) into $(WASM_OUT)/founding_procedure.wasm, which a
## founding packs as founding.wasm: one cargo invocation, and one more for
## HOST_RANDOM_PROGRAMS. qa's pack embeds them as the
## `ducktape.describe` and `ducktape.warning` sections of their program.
wasm-programs:
	@mkdir -p $(WASM_OUT)
	+@$(WASM_BUILD) --target-dir $(PROGRAMS_TARGET) $(PROGRAMS_PACKAGES)
	+@$(if $(HOST_RANDOM_PROGRAMS_PACKAGES),$(HOST_RANDOM_BUILD) --target-dir $(HOST_RANDOM_TARGET) $(HOST_RANDOM_PROGRAMS_PACKAGES),true)
	@$(foreach p,$(PROGRAMS),$(call place,$(call program_built,$p),$(WASM_OUT)/$(subst -,_,$p).wasm) && \
	  $(call place_pure,$p,describe) && $(if $(filter $p,$(WARNED_PROGRAMS)),$(call place_pure,$p,warning) && )) \
	  $(call place,$(call built_in,$(PROGRAMS_TARGET))/founding_procedure.wasm,$(WASM_OUT)/founding_procedure.wasm)

## the whole suite.
test:
	$(CARGO) test --workspace

.PHONY: wasm-schemas

## writes every program's schema (its Op, Query and Reply as one borsh schema
## container, from its crate linked natively) into $(WASM_OUT)/<name>.schema,
## what it tells agents of each op and query into $(WASM_OUT)/<name>.tools, and
## its crate's README.md, its guide, into $(WASM_OUT)/<name>.guide, and the programs
## it calls with their interfaces into $(WASM_OUT)/<name>.calls, what it needs of a network into
## $(WASM_OUT)/<name>.requires and the agent tools it brings into $(WASM_OUT)/<name>.tool-files. A
## founding packs each as the `ducktape.` section of its extension.
wasm-schemas:
	@mkdir -p $(WASM_OUT)
	@$(CARGO) run --locked -p founding --bin schemas -- $(WASM_OUT) $(PROGRAMS)

.PHONY: wasm-modules wasm-reproducible wasm-founding

# pack ARGUMENTS: runs founding over what was built, once it was built, with the commit it stamps
# into each program and each view listed alone (their `ducktape.source` section, which the programs
# role's `Sources` reads back for a program). tools/source-commit.sh names it, and fails the pack
# where git sees a change in the checkout, so no pack leaves its commit out or names a wrong one.
pack = commit=$$(tools/source-commit.sh) && echo "source: $$commit" && \
	  $(CARGO) run --locked --release -p founding -- --commit $$commit $1

## builds every program, its describe module and schema, every view (with
## its notifier, when it has one) and the founding procedure under $(WASM_OUT)/, unpacked.
wasm-modules: wasm-programs wasm-schemas wasm-views
	@cd $(WASM_OUT) && ls -l $(ARTIFACTS)

## packs what wasm-modules built as a founding (crates/sdk/founding):
## founding.toml and every file it names, under $(WASM_OUT)/founding/ and as
## $(WASM_OUT)/founding.tar.gz. Its SHA256SUMS lists every file the bundle
## wrote into its fresh directory. The
## archive is the same bytes each time the same modules are packed at the
## same commit (names sorted, owner 0, each file dated at the commit), so a
## second publish of it finds it unchanged. ANCHORS=FILE names the networks whoever publishes
## the pack recommends (docs/development.md); with none, a network founded from it is told of nobody.
export FOUNDING_ANCHORS := $(if $(ANCHORS),$(abspath $(ANCHORS)))
wasm-founding: wasm-modules
	@rm -rf $(WASM_OUT)/founding $(WASM_OUT)/founding.tar.gz
	@$(call pack,$(if $(PACKED),--packed $(PACKED)) $(if $(FOUNDING_ANCHORS),--anchors $(FOUNDING_ANCHORS)) $(WASM_OUT) $(WASM_OUT)/founding)
	@cd $(WASM_OUT)/founding && find . -type f ! -name SHA256SUMS -print0 | LC_ALL=C sort -z | xargs -0 sha256sum > SHA256SUMS
	@tar --sort=name --format=gnu --owner=0 --group=0 --numeric-owner --mtime=@$$(git show -s --format=%ct HEAD) \
	  -cf $(WASM_OUT)/founding.tar -C $(WASM_OUT) founding && gzip -n $(WASM_OUT)/founding.tar
	@echo "founding.tar.gz  $$(wc -c < $(WASM_OUT)/founding.tar.gz)"

.PHONY: wasm-program

## builds programs' code as wasm-founding packs it, into
## $(WASM_OUT)/program/<P>.wasm: `make wasm-program P=chat`, or several at once
## with `make wasm-program P="chat forge"`. It builds every program's wasm as
## wasm-modules does, in the one invocation, so its bytes are founding/<P>.wasm's,
## and only what those programs carry beside it (each one's schema, and the view
## `founding`'s `modules` names for it, or with V the one named, of the views that
## ride it: `make wasm-program P=harness V=agents-log-view`). A deploy of programs
## builds this, not the whole founding. A view a founding lists alone is packed
## here too, `make wasm-program P=explorer-view`, and alone builds no program's wasm.
wasm-program:
	@test -n "$(P)" || { echo "usage: make wasm-program P='<program or view listed alone>...' [V=<view that rides it>]"; exit 1; }
	+@$(if $(filter-out $(SHIPPING_VIEWS),$(P)),$(MAKE) --no-print-directory wasm-programs,true)
	+@views=""; \
	  for p in $(P); do \
	    modules=$$($(CARGO) run --locked -q -p founding --bin modules -- $$p $V) || exit 1; \
	    views="$$views $${modules#VIEWS=}"; \
	  done; \
	  $(MAKE) --no-print-directory wasm-schemas wasm-views \
	    PROGRAMS="$(filter-out $(SHIPPING_VIEWS),$(P))" VIEWS="$$views"
	@$(call pack,$(if $V,--view $V) $(WASM_OUT) $(WASM_OUT)/program $(P))
	@cd $(WASM_OUT)/program && sha256sum $(addsuffix .wasm,$(P))

## builds every program and view twice, the second time from a fresh target
## directory, and requires the same sha256 for every artifact and no path of
## this checkout, this home or this toolchain's own sources inside any of them.
wasm-reproducible:
	$(MAKE) wasm-modules
	@cd $(WASM_OUT) && sha256sum $(ARTIFACTS) > first.sha256 && cat first.sha256
	$(MAKE) wasm-modules CARGO_TARGET_DIR=$(BUILD_TARGET)/repro
	@cd $(BUILD_TARGET)/repro/wasm32-unknown-unknown/$(WASM_PROFILE) && sha256sum $(ARTIFACTS) > second.sha256 && cat second.sha256
	@diff $(WASM_OUT)/first.sha256 $(BUILD_TARGET)/repro/wasm32-unknown-unknown/$(WASM_PROFILE)/second.sha256 && echo "every program and view rebuilds to the same bytes"
	@for a in $(ARTIFACTS); do f=$(WASM_OUT)/$$a; \
	  if strings $$f | grep -qE "$(CURDIR)|$(HOME)|/rustc/lib/"; then echo "$$f embeds a path of this machine"; strings $$f | grep -E "$(CURDIR)|$(HOME)|/rustc/lib/" | head -3; exit 1; fi; \
	done; echo "no program or view embeds a path of this checkout, home or toolchain"

## builds every view for wasm32 under $(WASM_OUT)/, optimized (the bytes
## before wasm-opt stay beside it as <name>.wasm.unoptimized; a fast build
## is not optimized), ABI-checked and its size printed: `name  bytes`.
wasm-views: $(addprefix wasm-views/,$(VIEWS))

# Every shipping view builds in one cargo invocation, in one target dir, so each library the views
# link builds once for all of them; the views in HOST_RANDOM build in a second invocation, in a
# target dir of its own, since one invocation has one RUSTFLAGS. Both build every shipping view
# whatever VIEWS names, and `make dev` builds the same package sets, so a view's bytes are the same
# whether it ships alone, in a founding or out of the edit loop.
# Cargo unifies the features the views turn on in a crate they share, and each of those features
# only adds items; no crate links a view, so a view's wasm carries only its own `export_view!`.
# Views never share the programs' invocation: a view turns on features of program crates
# (conversations' `document`) that a program's wasm must not link.
# Each view's artifact is gated under $(WASM_OUT)/gate and
# renamed into $(WASM_OUT) last, only when cargo wrote it anew or a gate script
# changed (make's own freshness), so a warm build keeps the gated bytes and runs
# no wasm-opt, and a gate cut short leaves nothing in $(WASM_OUT) that reads as
# gated. A failed gate removes the view, so the next build gates it again.
VIEWS_TARGET = $(BUILD_TARGET)/views
HOST_RANDOM_VIEWS_TARGET = $(BUILD_TARGET)/views-host-random
VIEWS_PACKAGES = $(addprefix -p ,$(filter-out $(HOST_RANDOM),$(SHIPPING_VIEWS)))
HOST_RANDOM_VIEWS_PACKAGES = $(addprefix -p ,$(filter $(HOST_RANDOM),$(SHIPPING_VIEWS)))
view_artifact = $(call built_in,$(if $(filter $1,$(HOST_RANDOM)),$(HOST_RANDOM_VIEWS_TARGET),$(VIEWS_TARGET)))/$(subst -,_,$1).wasm
view_out = $(WASM_OUT)/$(subst -,_,$1).wasm
view_work = $(WASM_OUT)/gate/$(subst -,_,$1).wasm
VIEW_GATE_TOOLS = tools/view-gate.sh tools/optimize-view.sh tools/wasm-features.sh tools/check-view-abi.py
.PHONY: views-built
views-built:
	+@$(if $(VIEWS_PACKAGES),$(WASM_BUILD) --target-dir $(VIEWS_TARGET) $(VIEWS_PACKAGES),true)
	+@$(if $(HOST_RANDOM_VIEWS_PACKAGES),$(HOST_RANDOM_BUILD) --target-dir $(HOST_RANDOM_VIEWS_TARGET) $(HOST_RANDOM_VIEWS_PACKAGES),true)
define view_rules
.PHONY: wasm-views/$1
wasm-views/$1: $(call view_out,$1)
$(call view_out,$1): $(call view_artifact,$1) $(VIEW_GATE_TOOLS)
	@mkdir -p $(WASM_OUT)/gate
	@cp $$< $(call view_work,$1) && { $$(VIEW_GATE) $1 $(call view_work,$1) || { rm -f $$@ $(call view_work,$1); exit 1; }; } && \
	  { [ ! -e $(call view_work,$1).unoptimized ] || mv -f $(call view_work,$1).unoptimized $$@.unoptimized; } && \
	  mv -f $(call view_work,$1) $$@
$(call view_artifact,$1): views-built
	@:
endef
$(foreach v,$(VIEWS),$(eval $(call view_rules,$(v))))


## builds every VIEW_LINKABLE crate for wasm32-unknown-unknown, plus the
## exported view probe of view and the example view, then fails
## if the normal wasm32 dependency tree of any of them names a VIEW_FORBIDDEN crate.
view-wasm-check:
	@for crate in $(filter-out $(HOST_RANDOM),$(VIEW_LINKABLE)); do \
	  $(CARGO) build --target wasm32-unknown-unknown -p $$crate || exit 1; \
	done; \
	for crate in $(filter $(HOST_RANDOM),$(VIEW_LINKABLE)); do \
	  RUSTFLAGS="$(HOST_RANDOM_CFG)" $(CARGO) build --target wasm32-unknown-unknown -p $$crate || exit 1; \
	done; \
	$(CARGO) build --target wasm32-unknown-unknown -p view --example exported_view || exit 1; \
	$(CARGO) build --target wasm32-unknown-unknown -p example-view || exit 1; \
	reached=""; \
	for crate in $(VIEW_LINKABLE); do \
	  tree=$$($(CARGO) tree --target wasm32-unknown-unknown -e normal -p $$crate --prefix none) || exit 1; \
	  for dep in $(VIEW_FORBIDDEN); do \
	    if echo "$$tree" | grep -q "^$$dep v"; then reached="$$reached $$crate->$$dep"; fi; \
	  done; \
	done; \
	if [ -z "$$reached" ]; then \
	  echo "every view-linkable crate builds for wasm32 and stays off the signing/identity and JavaScript graphs"; \
	else \
	  echo "view-linkable crates reach a forbidden dependency:$$reached"; \
	  exit 1; \
	fi
