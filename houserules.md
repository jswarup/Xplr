# Xplr house rules

These rules cover code management, Rust conventions, formatting and verification. See the [agent guide](AGENTS.md) for collaboration, documentation and the [source map](AGENTS.md#source-guide).

## Change management

- Make the smallest change that satisfies the request. Leave unrelated code, comments and formatting alone.
- Remove imports, variables and other leftovers made obsolete by your own changes. Preserve other work in the checkout.
- Prefer direct solutions. Avoid speculative features, abstractions and error handling.
- Review the final diff for scope, correctness and compliance with these rules. Complete the [verification steps](#verification) before reporting success.
- Run `git commit` or `git push` only when the user explicitly requests that action.

## Architecture and performance

Use the stable Rust toolchain and the owning module’s established APIs and conventions for the desktop app. Apply the component-specific types, macros and layout conventions in the [source examples](AGENTS.md#source-guide) that define them.

- Preserve the boundaries between browsing, file operations, search, editing, preview and UI code.
- Reuse small, purpose-specific traits and established ownership and traversal patterns. Introduce a trait when callers or implementations share a meaningful contract. Give recurring behavior a consistent name and check during review that each name accurately describes the behavior.
- Use types and signatures to show ownership, read and write access, and the range touched. Make allocation, layout assumptions and synchronization explicit wherever they affect correctness or cost. Enforce guarantees through types, validation or focused tests.
- Model execution APIs on [`CpuOutputPartition`](src/skene/flock/kernel.rs). It owns a disjoint mutable range, splits it without overlap, preserves the global index base and joins scoped workers before returning.
- Keep hot paths allocation-conscious. Prefer stack storage, borrowing, moves and compact contiguous representations. Use fixed-capacity `Buff` where practical. Add heap storage only for a clear ownership or growth requirement.
- Do not introduce `serde` or `tokio`. See the [stream interface](src/pedestel/flux/instream.rs) and [scoped executor](src/skene/heist/scoped.rs) for design examples.

## Data and APIs

- Only records may expose public fields. A record passively carries data, such as coordinates, a configuration or a statistics snapshot. It has no operational state or lifecycle logic.
- Keep every field of a non-record struct private and prefix it with an underscore, as in `_Ptr`, `_Size` and `_Inner`. This includes containers, engines, schedulers, workers, caches and other stateful components. Never declare `pub _Field` on these structs. Expose state, diagnostics and mutations through methods.
- Legacy UI and prototype code with unusual visibility or `Cell` usage is technical debt. Do not reproduce it in new code.
- In core public APIs and data structures, use `Arr<'a, T>`, `MutArr<'a, T>`, `Buff<T>`, `Stash<T>` and `USeg` as appropriate. Do not expose `&[T]` or `Vec<T>` there.
- Construct views from Rust borrows where possible. Document any unsafe boundary that constructs a view from raw storage. Keep writable storage represented by `MutArr`. Never recover mutable access from `Arr`.
- Use checked UTF-8 conversion for untrusted bytes and `bytemuck::Pod` for typed byte reinterpretation.
- Prefer sorted arrays over hash maps. Use the construction helpers `Buff![...]`, `Stash![...]`, `USeg::New` and `USeg::FromLen`.
- Use `u32` for container indexes, counts and segment bounds unless an external API or address space requires a different width. Use `u32::MAX` for invalid values. Never use `Option<u32>`.
- Prefer `From` and `.into()` for conversions. Accept `impl Into<u32>` or an equivalent bounded generic type where callers would otherwise need routine numeric casts.

## Ownership, memory and concurrency

- Do not use `std::rc::Rc` anywhere in the repository. Prefer contiguous storage in `Buff` or `Stash`, lightweight handles or IDs, or unique ownership through `Box`.
- Do not use `std::cell::Cell` or `std::cell::RefCell`. Use exclusive borrows such as `&mut self` or explicitly stage changes before applying them.
- Avoid `std::sync::Arc`. Use copyable handles or arena indexes for shared identity, `Box<dyn Fn(...) + Send + Sync>` for owned callbacks and `std::thread::scope` for borrowed data in tests and parallel work.
- Permit `Arc` only when an asynchronous operation must outlive the caller and has no parent scope, such as a background loader communicating with the UI. Never wrap domain models, syntax tree nodes, simulation endpoints or core data structures in `Arc`.
- Reserve `std::cell::UnsafeCell` for low-level concurrency primitives such as `SpinMutex<T>`. Never use it or raw pointer transmutation to bypass the borrow checker in non-concurrent data structures.

## Traversal

Use [`USeg`](src/pedestel/silo/useg.rs) for component algorithms. Do not use native `for` loops or integer ranges for those algorithms.

- Use `Traverse` and `TraverseRev` for forward and reverse visits.
- Use `TraverseMut` and `TraverseRevMut` for mutable visits and `Span` for early exit.
- Use the segment’s search and sort operations in place of the corresponding standard library methods.

## Naming and syntax

- Use `PascalCase` for types, functions and methods. Keep standard Rust trait implementation methods in `snake_case`.
- Prefix pure interface traits with `I`, as in `IArr`, `IStream` and `IWorker`.
- Use `camelCase` for local variables and parameters. Follow the [field visibility rules](#data-and-apis) for private fields.
- Put each `return` statement on its own line.

## Formatting

Run `cargo fmt --check` from the repository root for the desktop app. Follow the surrounding module’s style. The [rustfmt settings](tools/formatting/rustfmt.toml) and [EditorConfig](tools/formatting/.editorconfig) describe the component examples. Keep the nightly formatter options separate from the stable desktop build.

### File layout

Begin implementation files with a filename banner.

```rust
// arr.rs ---------------------------------------------------------------------------------------------------------
```

Add a short comment describing the file’s responsibility after the opening imports. In files without imports, place it after the banner, module attributes and module documentation.

- Describe each record, operational struct and trait immediately above its attributes and declaration. Use `///` for new type descriptions. Explain what a record carries, what a struct owns or borrows, or what behavior a trait requires.
- Give functions and methods a descriptive comment heading. An existing comment or Rustdoc summary can serve as the heading. Simple getters and setters need no separate heading. Keep headings with their attributes.
- Leave a blank line between function, struct and trait definitions.
- Use the separator below between substantial sections or implementation groups and at the end of each file. Leave one blank line on each side of an internal separator. Avoid framing empty blocks.

```rust
//-------------------------------------------------------------------------------------------------
```

### Whitespace, braces and alignment

- Use UTF-8, Unix LF line endings and four spaces per indentation level. Avoid literal tabs. End each file with a newline. Trim trailing whitespace except in Markdown.
- Follow an opening parenthesis with a space unless the parentheses are empty.
- After `fn`, `let` and `use`, insert at least one space and advance to the next four-column tab stop.
- Put opening braces on the next line for definitions and control flow. In multiline imports, keep the outer opening brace on the `use` line.

```rust
use crate::flux::{
    FieldExp, FieldImp, IFluxExportSource, IFluxImportSource,
};
```

- Align related declarations, local variables and constructions to a four-column tab stop after at least three spaces. Align field types vertically and align the right-hand sides of multiline initializers.
- Start trailing comments at column 72 or later.

## Verification

Start with the narrowest relevant check. Put desktop regression tests in [src/fenst/xplr/tests.rs](src/fenst/xplr/tests.rs) or the owning module. Keep component cases in the component’s existing `_tests.rs` using [`jeeves_test!`](src/pedestel/cove/jeeves.rs). Those cases are outside the desktop test suite.

Maintain [tools/xplr.natvis](tools/xplr.natvis) when changing a data structure covered by the MSVC debugger visualizers.

Verify each change with a clean build. Use a fresh target directory to preserve existing build artifacts. For broad changes, run the [desktop workflow](.github/workflows/desktop.yml) checks from the repository root.

```sh
cargo build --locked --target-dir target/verify
cargo test --locked
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
```
