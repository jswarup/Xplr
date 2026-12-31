# Component method reference

See the [source guide](../AGENTS.md#source-guide) for the layout of the component examples and the scope of the desktop build.

### 1.1 `cove` (`src/pedestel/cove/`)

| File | Types & Traits | Key Methods / Macros & Responsibility |
| --- | --- | --- |
| [`cove/mod.rs`](../src/pedestel/cove/mod.rs) | — | Exposes `context`, `jeeves` (aliased as `macros`), `runner`, `_tests` (`feature = "tests"`); re-exports runner and test context types. |
| [`cove/context.rs`](../src/pedestel/cove/context.rs) | Enum `TestKind` (`Test`, `Console`, `Example`); Structs `TestContext`, `TestCase`. | `TestContext::new(suite, name, kind, verbosity, asserts_enabled, console_output)` initializes assertion/pass/fail counters; `TestCase` registers static `fn(&mut TestContext)` entries into `inventory`; `StandardTestGuard()` serializes `#[test]` runs under Cargo. |
| [`cove/jeeves.rs`](../src/pedestel/cove/jeeves.rs) | Macros `jeeves_test!`, `jeeves_assert!`, `jeeves_assert_eq!`, `jeeves_assert_ne!`, `jeeves_println!`. | `jeeves_test!` expands a `#[test]` wrapper plus `inventory::submit!` registration (including `XplrExample` entries in `fenst::example`); assertion macros update `TestContext` pass/fail counters without panicking during Cove runs. |
| [`cove/runner.rs`](../src/pedestel/cove/runner.rs) | Struct `RunOptions`. | `RunOptions::from_args(Arr<'_, String>)` parses CLI filter/verbosity/kind flags; `run_all(opts)` filters `inventory::iter::<TestCase>()`, runs matching cases, prints `[ RUN ]` / `[ PASS ]` / `[ FAIL ]`, and returns `0` or `1`. |

### 1.4 `silo` (`src/pedestel/silo/`)

| File | Traits & Trait Methods | Structs / Enums & Key Methods |
| --- | --- | --- |
| [`silo/mod.rs`](../src/pedestel/silo/mod.rs) | — | Re-exports `Arr`, `MutArr`, `Buff`, `Stash`, `Stk`, `Fifo`, `DisjointSet`, `USeg`, `IArr`, `IArrMut`, and `cast` helpers. |
| [`silo/traits.rs`](../src/pedestel/silo/traits.rs) | `IArr<T>` (`Arr`, `Len`, `Size`, `IsEmpty`, `USeg`, `Traverse`, `Span`, `TraverseRev`); `IArrMut<T>: IArr<T>` (`MutArr`, `TraverseMut`). | Contiguous zero-virtual collection contracts. |
| [`silo/useg.rs`](../src/pedestel/silo/useg.rs) | — | `USeg` (`_First`, `_Last` closed `u32` interval): `Empty`, `NewInf`, `New`, `FromLen`, `WithLen`, `First`, `Last`, `Begin`, `End`, `Mid`, `IsEmpty`, `Len`, `Size`, `Contains`, `IsWithin`, `Overlaps`, `Intersect`, `LSnip`, `RSnip`, `Span`, `Traverse`, `TraverseRev`, `Partition`, `QSort`, `BinarySearch`. |
| [`silo/arr.rs`](../src/pedestel/silo/arr.rs) | Implements `IArr`, `Index`, `From`, `IArrExt` on `Arr`; `IArrMut`, `IndexMut`, `IMutArrExt` on `MutArr`. | `Arr<'a, T>` (`Empty`, `FromRaw`, `Size`, `Len`, `IsEmpty`, `Data`, `First`, `Last`, `Get`, `USeg`, `LSnip`, `RSnip`, `Slice`, `ReadValue`, `TryStr`, `Str`, `CastArr`, `CastArrFrom`); `MutArr<'a, T>` (+ `SplitAt`, `CopyFrom`, `MoveFrom`, `QSort`, `Swap`, `WriteValue`, `CastMutArr`). |
| [`silo/buff.rs`](../src/pedestel/silo/buff.rs) | Implements `Index`, `IndexMut`, `Clone`, `PartialEq`, `Eq`, `Drop`. | `Buff<T>` fixed-capacity owning buffer (`New`, `FromRawParts`, `FromDispenser`, `FromArr`, `Cap`, `Size`, `Len`, `IsEmpty`, `Arr`, `MutArr`, `CastArr*`, `USeg`, `Traverse*`, `Span`, `Take`, `IntoRawParts`, `Destroy`, `IntoStash`, `ExtractAt`); macro `Buff!`. |
| [`silo/stash.rs`](../src/pedestel/silo/stash.rs) | Implements `Default`, `Clone`, `Index`, `IndexMut`, `Drop`. | `Stash<T>` growable dynamic vector (`New`, `WithCapacity`, `FromDispenser`, `Reserve`, `Push`, `PushBack`, `Pop`, `Top`, `TopMut`, `PushX`, `Clear`, `Resize`, `ExtractBuff`, `IntoBuff`, `TakeBuff`, `ToBuff`, `Arr`, `MutArr`, `Stk`, `USeg`); macro `Stash!`. |
| [`silo/stk.rs`](../src/pedestel/silo/stk.rs) | — | `Stk<'a, T>` non-owning concurrent stack over external `&AtomicU32` MSB lock (`New`, `Create`, `Size`, `Capacity`, `SzVoid`, `USeg`, `Pop`, `Push`, `PushX`, `Arr`, `MutArr`). |
| [`silo/fifo.rs`](../src/pedestel/silo/fifo.rs) | — | `Fifo<T, const N: usize>` inline circular ring buffer (`New`, `IsEmpty`, `IsFull`, `Size`, `Capacity`, `PushBack`, `PopFront`, `Front`, `Clear`). |
| [`silo/dset.rs`](../src/pedestel/silo/dset.rs) | — | `DisjointSet` union-find (`New`, `WithCapacity`, `Size`, `FindConst`, `Find`, `Union`, `Same`, `Grow`). |
| [`silo/cast.rs`](../src/pedestel/silo/cast.rs) | `ICastExt` (`Cast`); `IConstPtrMutRefExt`, `IPtrRefExt`, `IConstPtrRefExt`, `IPtrAtExt`, `IConstPtrAtExt`, `IAllocRawExt`, `IArrExt`, `IMutArrExt`. | `MutAliasPtr<T>` (`New`, `NewMut`, `MutRef`, `Ref`, `AsPtr`). |

### 2.2 `flock` (`src/skene/flock/`)

| File | Types & Traits | Key Methods / Functions & Responsibility |
| --- | --- | --- |
| [`flock/mod.rs`](../src/skene/flock/mod.rs) | — | Declares `kernel` and re-exports `CpuKernelFn`, `CpuOutputPartition`, `StandardOpCpuKernelFn`. |
| [`flock/kernel.rs`](../src/skene/flock/kernel.rs) | Struct `CpuOutputPartition<'a, T>`; Type alias `CpuKernelFn`. | `CpuOutputPartition::{New, GlobalBase, Count, SplitAt, ExecuteScoped, ForEach, ForEachScoped, IntoOutput}` guarantees disjoint writable ownership across workers; `StandardOpCpuKernelFn(StandardOp)` builds CPU SIMT closures. |
