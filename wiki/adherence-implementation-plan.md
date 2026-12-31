# Desktop adherence implementation plan

> **Dated proposal (2026-12-31):** This plan tracks the remaining work to bring the Xplr desktop application closer to [AGENTS.md](../AGENTS.md) and [houserules.md](../houserules.md). Statements about current code reflect the repository state on that date.

If you are opening this project for the first time, Xplr has two layers sitting in the same repository:

1. **The desktop file manager** compiled by `src/main.rs` (`src/app.rs`, `src/fenst/xplr/`, `src/fascia/xplrui/`, and the modules re-exported through `src/pedestel/`).
2. **Component examples** (`src/pedestel/silo/`, `src/pedestel/cove/`, `src/skene/`, `src/parvis/`) that demonstrate the stricter Xplr conventions for storage, scoped workers and testing.

The house rules in [houserules.md](../houserules.md) were written with those stricter conventions in mind. The desktop app started out as standard idiomatic Rust (`Vec<T>`, `usize`, `snake_case`, public struct fields, and stable `rustfmt`), so aligning the two layers works best in small, verified steps rather than one giant rewrite.

## What is already done

On 2026-12-31, the first low-risk pass landed and passed all desktop checks:

- **Shared `USeg` index segments wired into the desktop build** via [src/pedestel/mod.rs](../src/pedestel/mod.rs) (`#[rustfmt::skip]` and `#[allow(dead_code, non_snake_case)]` around `src/pedestel/silo/useg.rs`) without changing the example file or adding dependencies.
- **Flux replacement templates updated** in [src/pedestel/flux/replacement.rs](../src/pedestel/flux/replacement.rs) to use private `_`-prefixed fields on `Template`, `u32` offsets/group numbers on `Insertion`, `PascalCase` names (`New`, `Append`, `ApplyCase`, `PreserveCase`, `CopyWordCase`), and `USeg::Span` / `USeg::Traverse` instead of native `for` loops. Both call sites in [src/fenst/xplr/search.rs](../src/fenst/xplr/search.rs) were updated.
- **File banners, responsibility comments and trailing separators** added across `src/main.rs`, `src/app.rs`, `src/fenst/xplr/`, and `src/fascia/xplrui/`.
- **`///` type descriptions** added above previously undocumented structs and enums in `src/app.rs` and `src/fenst/xplr/`.
- **Forbidden-API audit confirmed clean:** no `serde`, `tokio`, `Rc`, `Cell`, or `RefCell`; `UnsafeCell` appears only in `src/pedestel/stalks/work.rs`; `Arc` appears only for background search cancellation (`src/fenst/xplr/editor.rs`, `src/fenst/xplr/search.rs`) and shared image preview export (`src/fenst/xplr/preview.rs`).

## Before you start a phase

Run the desktop verification commands from the repository root (`c:\Work\Lapwing\Xplr` on Windows, or your clone root) before and after each phase. You need the stable Rust toolchain specified in [Cargo.toml](../Cargo.toml) (`rust-version = "1.88"`, `edition = "2024"`).

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --target-dir target/verify
```

You know a phase succeeded when all four commands exit with status `0`, the test summary reports `0 failed` (33 tests as of 2026-12-31), and no new warnings appear. Using `--target-dir target/verify` keeps the verification build separate from your normal `target/` artifacts. If `cargo fmt --check` fails, run `cargo fmt` only after checking that the diff only touches files in your current phase.

---

## Phase 1: Encapsulate stateful desktop structs

### Goal

In [houserules.md](../houserules.md#data-and-apis), only passive **records** (types that just carry data, such as `Entry`, `Clipboard`, `Decoded`, `Query`, `FileMatch`, `Results`, and `Row`) may expose public fields. Stateful structs must keep every field private with an underscore prefix (`_field`) and expose reads/changes through methods so reviewers can tell who owns the data and who is allowed to mutate it.

### Status (2026-12-31)

| Order | Struct | Owning file | Status |
| --- | --- | --- | --- |
| 1 | `Document` | [src/fenst/xplr/editor.rs](../src/fenst/xplr/editor.rs) | Done (`_path`, `_original`, `_text`, `_matches`, `_current`, `_reveal`). |
| 2 | `Editor` | [src/fenst/xplr/editor.rs](../src/fenst/xplr/editor.rs) | Done (all fields private and `_`-prefixed). |
| 3 | `Preview` | [src/fenst/xplr/preview.rs](../src/fenst/xplr/preview.rs) | Done (`expanded()`, `take_saved_copy()`, all fields `_`-prefixed). |
| 4 | `FolderTree` | [src/fenst/xplr/tree.rs](../src/fenst/xplr/tree.rs) | Done (`rows()`, `take_reveal()`, all fields `_`-prefixed). |
| 5 | `Browser` | [src/fenst/xplr/browser.rs](../src/fenst/xplr/browser.rs) | Done (all fields private and `_`-prefixed; callers in `src/app.rs`, `src/fascia/xplrui/`, `src/fenst/xplr/tree.rs`, and `src/fenst/xplr/tests.rs` updated). |
| 6 | `Explorer` | [src/app.rs](../src/app.rs) | Pending (UI modules are implemented on `impl Explorer`). |

### Completion check

- None of the six stateful structs above declare `pub` fields or unprefixed private fields.
- All callers compile without weakening visibility (`pub(crate)` fields still violate the rule).
- All four verification commands pass.

---

## Phase 2: Bring Silo containers into the desktop build

### Goal

Use Silo's `Arr`, `MutArr`, `Buff`, and `Stash` types (documented in the [Silo guide](modules/silo.md)) in desktop core APIs where `houserules.md` asks to avoid exposing `Vec<T>` and `&[T]`.

### Key blocker and trade-off

The remaining modules under `src/pedestel/silo/` (`arr.rs`, `buff.rs`, `cast.rs`, `dset.rs`, `fifo.rs`, `stash.rs`, `stk.rs`, `traits.rs`) currently:

1. **Import `bytemuck::Pod` directly.** `bytemuck` (`1.25.2`) is already in `Cargo.lock` as a transitive dependency of `eframe`, but it is not listed under `[dependencies]` in [Cargo.toml](../Cargo.toml). Adding it as a direct dependency will update `Cargo.lock` and must be reviewed explicitly so `cargo build --locked` stays reproducible.
2. **Import `crate::silo::...`.** Either re-export `use pedestel::silo;` in `src/main.rs` or adjust those paths inside `src/pedestel/silo/`. Re-exporting from `src/main.rs` is the smaller diff.
3. **Follow component-example formatting**, not default stable `rustfmt`. Wrap desktop re-exports with `#[rustfmt::skip]` (matching how `useg` is wired in [src/pedestel/mod.rs](../src/pedestel/mod.rs)) so `cargo fmt --check` continues to pass without reformatting the component examples.

### Steps

1. Decide whether to add `bytemuck = "1.25.2"` directly to [Cargo.toml](../Cargo.toml) (and regenerate `Cargo.lock` intentionally).
2. Wire the needed `src/pedestel/silo/` modules into [src/pedestel/mod.rs](../src/pedestel/mod.rs) with `#[rustfmt::skip]` and targeted `#[allow(...)]` attributes.
3. Run the verification commands before migrating any desktop struct so build wiring issues stay isolated from behavior changes.

### Completion check

- Desktop code can import `Arr`, `MutArr`, `Buff`, `Stash`, and `USeg` from `crate::pedestel::silo`.
- Existing component example files keep their formatting untouched.
- All four verification commands pass with `--locked`.

---

## Phase 3: Migrate indexes, traversal and container APIs incrementally

### Goal

Move core desktop algorithms away from `usize`, `Option<usize>`, `Vec<T>`, `&[T]`, and native `for` loops toward `u32`, `u32::MAX` (for "none" / invalid), `USeg`, and Silo views/containers as described in [houserules.md](../houserules.md#traversal).

### Suggested sequence

1. **[src/fenst/xplr/browser.rs](../src/fenst/xplr/browser.rs):** Replace `visible: Vec<usize>`, `selected: BTreeSet<usize>`, `cursor: Option<usize>`, `anchor: Option<usize>`, and `reveal: Option<usize>` with `u32` indexes (`u32::MAX` for unset) and `USeg` traversals for filtering and restore logic.
2. **[src/fenst/xplr/search.rs](../src/fenst/xplr/search.rs):** Use `u32` limits/counts where file sizes and match counts are bounded below `u32::MAX` (file limit is 4 MiB; hit limit is 20,000), and `USeg` traversal where indexing matches or files.
3. **[src/fenst/xplr/tree.rs](../src/fenst/xplr/tree.rs):** Convert `Row::depth` and `reveal` to `u32` (`u32::MAX` for none) and replace integer-range loops with `USeg`.
4. **UI adapters (`src/fascia/xplrui/`):** Keep `eframe`/`egui` boundary conversions local to the UI layer so core modules stay free of `usize` where the external API does not require it.

### Completion check

- Each migrated module preserves behavior under existing tests in [src/fenst/xplr/tests.rs](../src/fenst/xplr/tests.rs).
- New boundary cases (empty list, `u32::MAX` sentinel, single item) are covered by unit tests.
- All four verification commands pass.

---

## Phase 4: Keep formatting and naming rules unambiguous

### The conflict to avoid

[houserules.md](../houserules.md#formatting) specifies two different formatting regimes:

- **Desktop app:** must pass `cargo fmt --check` with stable `rustfmt` defaults (same-line `{`, no space after `(`, `snake_case` lint clean unless explicitly allowed).
- **Component examples:** follow [tools/formatting/rustfmt.toml](../tools/formatting/rustfmt.toml) and [tools/formatting/.editorconfig](../tools/formatting/.editorconfig) (next-line `{`, space after `(`, aligned `fn`/`let`/`use`, `PascalCase` methods).

### Recommended convention

- Do **not** run nightly `rustfmt` over desktop files, and do **not** run stable `rustfmt` over `src/pedestel/silo/`, `src/pedestel/cove/`, `src/skene/`, or `src/parvis/`.
- Keep `#[rustfmt::skip]` explicitly on any module in `src/pedestel/` that is pulled into the desktop build while preserving component-example formatting (as done for `useg` in [src/pedestel/mod.rs](../src/pedestel/mod.rs)).
- Decide per module before renaming desktop methods to `PascalCase`, since Rust's default `non_snake_case` lint must be explicitly allowed on those modules to pass `cargo clippy --locked --all-targets -- -D warnings`.

---

## Related references

- [AGENTS.md](../AGENTS.md) — collaboration workflow, source guide, and documentation standards.
- [houserules.md](../houserules.md) — engineering, ownership, traversal, naming, formatting, and verification rules.
- [Silo guide](modules/silo.md) — how `Arr`, `MutArr`, `Buff`, `Stash`, and `USeg` work.
- [Cove guide](modules/cove.md) — how component `_tests.rs` differ from desktop tests in [src/fenst/xplr/tests.rs](../src/fenst/xplr/tests.rs).
- [Glossary](glossary.md) — plain-language definitions of repository terms.
