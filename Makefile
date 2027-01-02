# programs — the wasm32 gates. Every wasm artifact is a build output under
# $(BUILD_TARGET); none is committed.
CARGO ?= cargo
# make runs the `+` and `$(MAKE)` lines below under `make -n` too, so there each cargo is `true`, and a
# line that is more than a cargo is only shown.
ifneq (,$(findstring n,$(filter-out --%,$(firstword -$(MAKEFLAGS)))))
override CARGO := true $(CARGO)
SHOWN := echo
endif
WASM_OPT ?= wasm-opt

# Every program and view, as FOLDER=NAME: its folder below crates/system or crates/app, and its package's name.
# A program's folder holds its two wasm crates: program/ (`<name>-program`: the `alloc`/`call` exports, and for a
# program with node code, its folder's halo/, its `halo_call` too) and describe/ (`<name>-describe`: its
# `ducktape.describe` module). A program whose ops can take something away holds a third, warning/
# (`<name>-warning`: its `ducktape.warning` module). The program crate itself builds one shape, a library its wasm
# crates and founding link. Whatever only speaks to a program links its contract crate, its folder's contract/.
# founding's build script reads the same list and refuses a program whose wasm crates or contract are missing or
# misnamed, and any other crate that links its code.
crates_named = $(shell grep -m1 '^name = ' $1 /dev/null | sed 's|/Cargo.toml:name = "\(.*\)"$$|=\1|')
names = $(sort $(foreach c,$1,$(lastword $(subst =, ,$c))))
folder = $(patsubst %=$1,%,$(filter %=$1,$2))
PROGRAM_ENTRIES := $(wildcard crates/system/*/program/Cargo.toml crates/app/*/program/Cargo.toml crates/app/*/adapter/*/program/Cargo.toml)
program_folders = $(patsubst %-program,%,$(subst /program=,=,$(call crates_named,$1)))
PROGRAM_FOLDERS := $(call program_folders,$(PROGRAM_ENTRIES))
ALL_PROGRAMS := $(call names,$(PROGRAM_FOLDERS))
PROGRAMS := $(ALL_PROGRAMS)
WARNED_PROGRAMS := $(sort $(foreach p,$(ALL_PROGRAMS),$(if $(wildcard $(call folder,$p,$(PROGRAM_FOLDERS))/warning/Cargo.toml),$p)))
# A program whose wasm supplies getrandom's custom backends says `host_random = true` in its
# program crate, as a view does in its own.
HOST_RANDOM_PROGRAMS := $(call names,$(call program_folders,$(shell grep -l '^host_random = true' $(PROGRAM_ENTRIES))))

# Views are wasm32 cdylibs. A view that ships says so in its Cargo.toml,
# `ships = true` under `[package.metadata.ducktape]`, and names the program a
# founding packs it into with `rides` (chat-view rides chat, settings-view
# programs; notices-view ships alone), in whose folder it stands: `wasm-views`
# builds them all, and gates and places the ones VIEWS names.
# `example-view`, the view a new author reads first, is a workspace member
# (fmt, clippy and its tests are the workspace's) that ships nothing.
# `view-wasm-check` builds it for wasm32 so its `export_view!` cannot rot.
VIEW_FOLDERS := $(call crates_named,$(shell grep -l '^ships = true' $(wildcard crates/system/*/*/Cargo.toml crates/app/*/*/Cargo.toml)))
SHIPPING_VIEWS := $(call names,$(VIEW_FOLDERS))
VIEWS := $(SHIPPING_VIEWS)
views_with = $(call names,$(call crates_named,$(shell grep -l '$1' $(foreach v,$(VIEW_FOLDERS),$(firstword $(subst =, ,$v))/Cargo.toml))))

# What no view links: the signing/identity graph (blst does not build for wasm32, and a view has no
# business holding keys) and the JavaScript one (a view's imports are the host's alone).
VIEW_FORBIDDEN := blst commonware-cryptography wasm-bindgen js-sys web-sys

# Cargo uses this directory for both workspaces.
BUILD_TARGET := $(abspath $(or $(CARGO_TARGET_DIR),target))
# The Cargo.toml profile every wasm build below comes out of, and the tools that pack it: `release`, the
# bytes a release ships (`make wasm-founding`), or `fast`, the edit loop's
# (`make dev` builds with it) and the workflows' (reproducible.toml), whose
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
# A build machine's toolchain may hold the crates of every cargo home once (CRATES in its env), each a link
# in the cargo home that rustc runs behind: they read as the cargo home's own.
RUSTC_COMMIT := $(shell rustc -vV | sed -n 's/^commit-hash: //p')
WASM_RUSTFLAGS := --remap-path-prefix=$(CURDIR)=/build --remap-path-prefix=$(CARGO_HOME_DIR)=/cargo $(if $(CRATES),--remap-path-prefix=$(CRATES)=/cargo/registry/src) --remap-path-prefix=$(SYSROOT)=/rustc --remap-path-prefix=$(SYSROOT)/lib/rustlib/src/rust=/rustc/$(RUSTC_COMMIT)
# Locked: a build takes its dependencies from the Cargo.lock its commit holds and leaves that file
# as it is. `make dev` runs the native tests first, which write a lock an edited Cargo.toml changed.
WASM_CARGO := RUSTFLAGS="$(WASM_RUSTFLAGS)" $(CARGO) build --locked --target wasm32-unknown-unknown
WASM_BUILD = $(WASM_CARGO) --profile $(WASM_PROFILE)
# A view whose wasm supplies getrandom's custom backends from host.random says `host_random = true`
# under `[package.metadata.ducktape]`: every view that links mls-member, as files-sealed does, since
# mls-member exports those backends. Those views build with getrandom's custom cfg, every other
# crate with none, so no other artifact's bytes move.
HOST_RANDOM := $(call views_with,^host_random = true)
HOST_RANDOM_CFG := --cfg getrandom_backend=\"custom\"
HOST_RANDOM_CARGO := RUSTFLAGS="$(WASM_RUSTFLAGS) $(HOST_RANDOM_CFG)" $(CARGO) build --locked --target wasm32-unknown-unknown
HOST_RANDOM_BUILD = $(HOST_RANDOM_CARGO) --profile $(WASM_PROFILE)
# A view's bytes are fetched by every client, so the profile builds the crates views share for size.
# A program's code runs in every block and everyone waits while it does, so all of it, the crates
# it shares with views included, builds for speed, and where it ships with fat LTO in one unit, which
# the profile leaves out for a view's sake. tools/pack.sh builds a program the same way.
FOR_SPEED = --config profile.$(WASM_PROFILE).opt-level=3 $(if $(filter release,$(WASM_PROFILE)),--config profile.release.lto=true --config profile.release.codegen-units=1)
PROGRAMS_BUILD = $(WASM_BUILD) $(FOR_SPEED)
HOST_RANDOM_PROGRAMS_BUILD = $(HOST_RANDOM_BUILD) $(FOR_SPEED)
# The view gate: wasm-opt, then the ABI check; `--fast` skips wasm-opt for
# any profile but release (tools/view-gate.sh).
VIEW_GATE = $(VIEW_CORES) tools/view-gate.sh $(if $(filter release,$(WASM_PROFILE)),,--fast)
# The views gated at once share make's -j: one alone takes all of it, more views than that one core
# each. Without a -j they go one after another, and wasm-opt takes the machine's cores. Programs
# packed at once, each with its view, share it the same way.
MAKE_JOBS = $(patsubst -j%,%,$(filter -j%,$(MAKEFLAGS)))
cores_each = $(if $(MAKE_JOBS),BINARYEN_CORES=$(shell expr $(MAKE_JOBS) / $1 \| 1))
VIEW_CORES = $(call cores_each,$(words $(VIEWS)))

# Every program's wasm crates and the founding procedure build in one cargo invocation, in one
# target dir, so each library they link builds once for all of them. A program in
# HOST_RANDOM_PROGRAMS builds its program crate in a second invocation with getrandom's custom
# cfg, in a target dir of its own, since one invocation has one RUSTFLAGS; its describe
# and warning crates build with the rest. Both build every program whatever PROGRAMS names, and `make dev` builds
# the same package sets, so a program's bytes never depend on what a command narrowed to. Each
# invocation, the views' and the packers' too, is a target of its own, so `make -j` runs them beside
# one another: none waits for another's last crate, which one core compiles while the rest stand
# idle. A `+` recipe hands cargo make's jobserver, so together they keep to that one -j.
PROGRAMS_TARGET = $(BUILD_TARGET)/programs
HOST_RANDOM_TARGET = $(BUILD_TARGET)/programs-host-random
built_in = $1/wasm32-unknown-unknown/$(WASM_PROFILE)
program_built = $(call built_in,$(if $(filter $1,$(HOST_RANDOM_PROGRAMS)),$(HOST_RANDOM_TARGET),$(PROGRAMS_TARGET)))/$(subst -,_,$1)_program.wasm
pure_built = $(call built_in,$(PROGRAMS_TARGET))/$(subst -,_,$1)_$2.wasm
PROGRAMS_PACKAGES = $(addprefix -p ,$(addsuffix -program,$(filter-out $(HOST_RANDOM_PROGRAMS),$(ALL_PROGRAMS))) $(addsuffix -describe,$(ALL_PROGRAMS)) $(addsuffix -warning,$(WARNED_PROGRAMS))) -p founding-procedure
HOST_RANDOM_PROGRAMS_PACKAGES = $(addprefix -p ,$(addsuffix -program,$(HOST_RANDOM_PROGRAMS)))
# place FROM,TO: an artifact lands under a temporary name and is renamed into place,
# so a reader of $(WASM_OUT) never sees half of one.
place = cp $1 $2.$$$$.part && mv -f $2.$$$$.part $2
# place_pure NAME,SHAPE: a program's describe or warning module, placed and ABI-checked.
place_pure = $(call place,$(call pure_built,$1,$2),$(WASM_OUT)/$(subst -,_,$1).$2.wasm) && python3 tools/check-describe-abi.py $(WASM_OUT)/$(subst -,_,$1).$2.wasm
export CARGO BUILD_TARGET WASM_PROFILE WASM_OUT WASM_BUILD HOST_RANDOM HOST_RANDOM_BUILD WASM_OPT
export PROGRAMS_BUILD HOST_RANDOM_PROGRAMS_BUILD HOST_RANDOM_PROGRAMS PROGRAMS_TARGET HOST_RANDOM_TARGET VIEWS_TARGET HOST_RANDOM_VIEWS_TARGET
export ALL_PROGRAMS SHIPPING_VIEWS PROGRAMS_PACKAGES HOST_RANDOM_PROGRAMS_PACKAGES VIEWS_PACKAGES HOST_RANDOM_VIEWS_PACKAGES

.PHONY: dev wasm-why new-program new-view guide-check
.PHONY: wasm-programs programs-built random-programs-built wasm-views view-wasm-check test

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

## writes crates/app/NAME, examples/tally under that name, with its contract/,
## program/ and describe/ crates, and adds its line to founding's and program-parts' Cargo.toml; every list finds it
## by its folder. A repository of its own instead: `tools/scaffold.py workspace`.
new-program:
	@test -n "$(NAME)" || { echo "usage: make new-program NAME=<program>"; exit 1; }
	@tools/scaffold.py program $(NAME)

## writes crates/app/PROGRAM/view (NAME is PROGRAM-view), examples/tally/view over the program it
## names, shipping and riding that program (its Cargo.toml's `[package.metadata.ducktape]`), and
## its line in Cargo.toml, which builds it for speed.
new-view:
	@test -n "$(NAME)" || { echo "usage: make new-view NAME=<program>-view"; exit 1; }
	@tools/scaffold.py view $(NAME)

## what someone outside this repository does, from this checkout: the guide's own commands
## in an empty folder and, beside them, new-program and new-view inside another copy of it; then
## release's judge taking the program the guide packed second over the first (tools/guide-check.py).
guide-check:
	@tools/guide-check.py

## builds every program's code into $(WASM_OUT)/<name>.wasm and its describe
## module (the `alloc`, `tell` and `describe` exports over its `describe` fn, no imports) into
## $(WASM_OUT)/<name>.describe.wasm, the same module over `warning` for a program that
## holds a warning/ crate into $(WASM_OUT)/<name>.warning.wasm, both ABI-checked, and the
## founding procedure (crates/founding/procedure) into $(WASM_OUT)/founding_procedure.wasm, which a
## founding packs as founding.wasm: one cargo invocation, and one more for
## HOST_RANDOM_PROGRAMS. qa's pack embeds them as the
## `ducktape.describe` and `ducktape.warning` sections of their program.
wasm-programs: programs-built random-programs-built
	@mkdir -p $(WASM_OUT)
	@$(foreach p,$(PROGRAMS),$(call place,$(call program_built,$p),$(WASM_OUT)/$(subst -,_,$p).wasm) && \
	  $(call place_pure,$p,describe) && $(if $(filter $p,$(WARNED_PROGRAMS)),$(call place_pure,$p,warning) && )) \
	  $(call place,$(call built_in,$(PROGRAMS_TARGET))/founding_procedure.wasm,$(WASM_OUT)/founding_procedure.wasm)
programs-built:
	+@$(PROGRAMS_BUILD) --target-dir $(PROGRAMS_TARGET) $(PROGRAMS_PACKAGES)
random-programs-built:
	+@$(if $(HOST_RANDOM_PROGRAMS_PACKAGES),$(HOST_RANDOM_PROGRAMS_BUILD) --target-dir $(HOST_RANDOM_TARGET) $(HOST_RANDOM_PROGRAMS_PACKAGES),true)

## the whole suite.
test:
	$(CARGO) test --workspace

.PHONY: wasm-schemas

## writes every program's schema (its Op, Query and Reply as one borsh schema
## container, from its crate linked natively) into $(WASM_OUT)/<name>.schema,
## what it tells agents of each op and query into $(WASM_OUT)/<name>.tools, and
## its crate's README.md, its guide, into $(WASM_OUT)/<name>.guide, and each other part
## its code carries (parts::PARTS), which the packer reads back whole.
wasm-schemas:
	@mkdir -p $(WASM_OUT)
	@$(CARGO) run --locked -p founding --bin schemas -- $(WASM_OUT) $(PROGRAMS)

.PHONY: wasm-modules wasm-reproducible wasm-founding packers-built

# What `pack` and wasm-founding run over the wasm, one invocation each as `cargo run` builds them.
# founding links every program natively, so it is built beside the wasm it packs, not after it.
packers-built:
	+@$(CARGO) build --locked --profile $(WASM_PROFILE) -p founding --bin founding
	+@$(CARGO) build --locked --profile $(WASM_PROFILE) -p pack --bin found

# pack ARGUMENTS: runs founding over what was built, once it was built, with the commit it stamps
# into each program and each view listed alone (their `ducktape.source` section, which the programs
# role's `Sources` reads back for a program). tools/source-commit.sh names it, and fails the pack
# where git sees a change in the checkout, so no pack leaves its commit out or names a wrong one.
pack = commit=$$(tools/source-commit.sh) && echo "source: $$commit" && \
	  $(CARGO) run --locked --profile $(WASM_PROFILE) -p founding -- pack --commit $$commit $1

## builds every program, its describe module and schema, every view (with
## its notifier, when it has one) and the founding procedure under $(WASM_OUT)/, unpacked.
wasm-modules: wasm-programs wasm-schemas wasm-views
	@cd $(WASM_OUT) && ls -l $(ARTIFACTS)

## packs what wasm-modules built and founds from it: `founding pack` packs each program
## into $(WASM_OUT)/packed, `founding config` writes founding.toml, catalog.toml and every
## file they name into $(WASM_OUT)/config, and `found` (crates/sdk/pack) makes the bundle of
## the two under $(WASM_OUT)/founding/ and as $(WASM_OUT)/founding.tar.gz. PACKED names
## folders of programs packed elsewhere, for the ids the catalog says are, and RELEASED one of codes a
## release channel holds, <id>.wasm, each founded in place of the one built here. Its SHA256SUMS lists every file the bundle
## wrote into its fresh directory. The
## archive is the same bytes each time the same modules are packed at the
## same commit (names sorted, owner 0, each file dated at the commit), so a
## second publish of it finds it unchanged. ANCHORS=FILE names the networks and the page for public
## links whoever publishes the pack recommends (docs/development.md); with none, a network founded from
## it is told of nobody.
export FOUNDING_ANCHORS := $(if $(ANCHORS),$(abspath $(ANCHORS)))
wasm-founding: wasm-modules packers-built
	@rm -rf $(WASM_OUT)/founding $(WASM_OUT)/founding.tar.gz $(WASM_OUT)/packed $(WASM_OUT)/config
	@$(call pack,$(WASM_OUT) $(WASM_OUT)/packed)
	@$(CARGO) run --locked --profile $(WASM_PROFILE) -p founding -- config $(if $(FOUNDING_ANCHORS),--anchors $(FOUNDING_ANCHORS)) $(WASM_OUT) $(WASM_OUT)/config
	@$(CARGO) run --locked --profile $(WASM_PROFILE) -p pack --bin found -- $(if $(RELEASED),--released $(RELEASED)) $(WASM_OUT)/config $(WASM_OUT)/founding $(WASM_OUT)/packed $(PACKED)
	@cd $(WASM_OUT)/founding && find . -type f ! -name SHA256SUMS -print0 | LC_ALL=C sort -z | xargs -0 sha256sum > SHA256SUMS
	@tar --sort=name --format=gnu --owner=0 --group=0 --numeric-owner --mtime=@$$(git show -s --format=%ct HEAD) \
	  -cf $(WASM_OUT)/founding.tar -C $(WASM_OUT) founding && gzip -n $(WASM_OUT)/founding.tar
	@echo "founding.tar.gz  $$(wc -c < $(WASM_OUT)/founding.tar.gz)"

.PHONY: wasm-program

# The folder of a program's crate, and the view crate packed into it: V where it is given, else the one its
# Cargo.toml names (`view` under `[package.metadata.ducktape]`) where several ride it, else the one that
# does, as a founding packs it (crates/founding/src/derive.rs).
program_home = $(call folder,$1,$(PROGRAM_FOLDERS))
view_home = $(call folder,$1,$(VIEW_FOLDERS))
riders = $(call views_with,^rides = "$1"$$)
named_view = $(shell sed -n 's/^view = "\(.*\)"$$/\1/p' $(call program_home,$1)/Cargo.toml)
packed_view = $(or $V,$(call named_view,$1),$(call riders,$1))
VIEWS_ALONE := $(filter-out $(call views_with,^rides = ),$(SHIPPING_VIEWS))
PACK_ALONE = $(SHOWN) $(call cores_each,$(words $P)) REPO=programs tools/pack.sh $(if $(filter release,$(WASM_PROFILE)),,--fast)

## packs what a deploy ships into $(WASM_OUT)/program/<P>.wasm: `make wasm-program P=chat`, or several at
## once with `make wasm-program P="chat forge"`. Each is built with nothing beside it, by tools/pack.sh, as
## a program kept in any other repository is: its own crates and the view that rides it (`P=harness
## V=agents-log-view` packs another that does), or alone a view a founding lists alone (`P=notices-view`).
## So a deploy compiles what it ships and no other program, and a crate has only the features that program
## and what it links turn on. A founding builds every program at once, with all their features, so its
## bytes for the same commit are others.
wasm-program: $(addprefix wasm-program/,$P)
	@test -n "$P" || { echo "usage: make wasm-program P='<program or view listed alone>...' [V=<view that rides it>]"; exit 1; }
	@tools/source-commit.sh > /dev/null
define packed_alone
.PHONY: wasm-program/$1
wasm-program/$1:
	@mkdir -p $(WASM_OUT)/program
	+@$$(if $$(filter-out $$(call riders,$1),$V),echo "$V is not a view that rides $1"; exit 1,$$(PACK_ALONE) $2 $(WASM_OUT)/program/$1.wasm)
endef
$(foreach p,$(filter $(ALL_PROGRAMS),$P),$(eval $(call packed_alone,$p,$$(addprefix --view ,$$(call view_home,$$(call packed_view,$p))) $(call program_home,$p))))
$(foreach v,$(filter $(VIEWS_ALONE),$P),$(eval $(call packed_alone,$v,--alone $(call view_home,$v))))

## builds every program and view twice, the second time into a target
## directory of its own, and requires the same sha256 for every artifact and no path of
## this checkout, cargo's home or this toolchain inside any of them.
wasm-reproducible:
	$(MAKE) wasm-modules
	@cd $(WASM_OUT) && sha256sum $(ARTIFACTS) > first.sha256 && cat first.sha256
	$(MAKE) wasm-modules CARGO_TARGET_DIR=$(BUILD_TARGET)/repro
	@cd $(BUILD_TARGET)/repro/wasm32-unknown-unknown/$(WASM_PROFILE) && sha256sum $(ARTIFACTS) > second.sha256 && cat second.sha256
	@diff $(WASM_OUT)/first.sha256 $(BUILD_TARGET)/repro/wasm32-unknown-unknown/$(WASM_PROFILE)/second.sha256 && echo "every program and view rebuilds to the same bytes"
	@for a in $(ARTIFACTS); do f=$(WASM_OUT)/$$a; \
	  if grep -aoE "($(CURDIR)|$(CARGO_HOME_DIR)|$(if $(CRATES),$(CRATES)|)$(SYSROOT)|/rustc/lib/).{0,80}" $$f | head -3 | grep .; then echo "$$f embeds a path of this machine"; exit 1; fi; \
	done; echo "no program or view embeds a path of this checkout, cargo's home or this toolchain"

## builds every view for wasm32 under $(WASM_OUT)/, optimized (the bytes
## before wasm-opt stay beside it as <name>.wasm.unoptimized; a fast build
## is not optimized), ABI-checked and its size printed: `name  bytes`.
wasm-views: $(addprefix wasm-views/,$(VIEWS))

# Every shipping view builds in one cargo invocation, in one target dir, so each library the views
# link builds once for all of them; the views in HOST_RANDOM build in a second invocation, in a
# target dir of its own, since one invocation has one RUSTFLAGS. Each builds all of its views
# whichever of them VIEWS names, and does not run where it names none, and `make dev` builds the
# same package sets, so a view's bytes are the same in a founding and out of the edit loop.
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
view_built = $(if $(filter $1,$(HOST_RANDOM)),random-views-built,views-built)
view_out = $(WASM_OUT)/$(subst -,_,$1).wasm
view_work = $(WASM_OUT)/gate/$(subst -,_,$1).wasm
VIEW_GATE_TOOLS = tools/view-gate.sh tools/optimize-view.sh tools/wasm-features.sh tools/check-view-abi.py
.PHONY: views-built random-views-built
views-built:
	+@$(if $(VIEWS_PACKAGES),$(WASM_BUILD) --target-dir $(VIEWS_TARGET) $(VIEWS_PACKAGES),true)
random-views-built:
	+@$(if $(HOST_RANDOM_VIEWS_PACKAGES),$(HOST_RANDOM_BUILD) --target-dir $(HOST_RANDOM_VIEWS_TARGET) $(HOST_RANDOM_VIEWS_PACKAGES),true)
define view_rules
.PHONY: wasm-views/$1
wasm-views/$1: $(call view_out,$1)
$(call view_out,$1): $(call view_artifact,$1) $(VIEW_GATE_TOOLS)
	@mkdir -p $(WASM_OUT)/gate
	@cp $$< $(call view_work,$1) && { $$(VIEW_GATE) $1 $(call view_work,$1) || { rm -f $$@ $(call view_work,$1); exit 1; }; } && \
	  { [ ! -e $(call view_work,$1).unoptimized ] || mv -f $(call view_work,$1).unoptimized $$@.unoptimized; } && \
	  mv -f $(call view_work,$1) $$@
$(call view_artifact,$1): $(call view_built,$1)
	@:
endef
$(foreach v,$(VIEWS),$(eval $(call view_rules,$(v))))


## builds the exported view probe of view and the example view, which no founding packs, for
## wasm32, and fails if the normal wasm32 dependency tree of any view names a VIEW_FORBIDDEN crate.
## The example view is built with the shipping views' packages, so cargo takes what those built.
view-wasm-check: views-built
	+@$(WASM_BUILD) --target-dir $(VIEWS_TARGET) $(VIEWS_PACKAGES) -p example-view
	+@$(WASM_BUILD) --target-dir $(VIEWS_TARGET) -p view --example exported_view
	@tree=$$(cargo tree --locked --target wasm32-unknown-unknown -e normal --prefix none $(addprefix -p ,$(SHIPPING_VIEWS) example-view)) || exit 1; \
	  reached=$$(echo "$$tree" | grep -oE "^($$(echo $(VIEW_FORBIDDEN) | tr ' ' '|')) v" | sort -u); \
	  if [ -n "$$reached" ]; then echo "a view links a crate no view may: $$reached"; exit 1; fi; \
	  echo "no view reaches the signing/identity or JavaScript graphs"
