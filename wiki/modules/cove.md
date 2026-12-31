# How Cove records test results

Open [the Cove test cases](../../src/pedestel/cove/_tests.rs) and find `EqualityTest`. It compares 42 with the result of adding 40 and 2. With assertions enabled, that comparison adds one to the assertion count and one to the pass count. Change the second number to 3 on paper and the comparison would add one failure instead.

## Follow the test through the code

1. [`jeeves_test!`](../../src/pedestel/cove/jeeves.rs) gives the case a suite, a name and a function. It generates a Rust test wrapper and registers a case with the `inventory` crate.
2. [`TestContext`](../../src/pedestel/cove/context.rs) carries the current suite, case name and counters. The assertion macros update these counters as the case runs.
3. [`run_all`](../../src/pedestel/cove/runner.rs) selects registered cases using `RunOptions` and reports their results. The Rust test wrapper checks the failure count when the case finishes.

## Run a desktop test

The desktop app uses Rust’s built-in test harness. The Cove examples are outside its module tree. With Rust and the [native build tools](../../README.md#run) installed, run this command from the Xplr repository root.

```sh
cargo test --locked history_filter_multi_selection_and_sort
```

Look for `1 passed` and `0 failed`. Open [the desktop tests](../../src/fenst/xplr/tests.rs) to see which folder entries the test creates and how it checks the selection.
