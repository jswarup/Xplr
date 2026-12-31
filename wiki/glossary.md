# Xplr glossary

Use this guide alongside the [desktop walkthrough](../README.md) and [component examples](../AGENTS.md#source-guide).

## Running the program and reading the code

| Term | What it means here |
| --- | --- |
| Terminal and shell | The terminal is the window where you type commands. The shell, such as PowerShell, reads the commands and runs programs. |
| Repository root | The top-level folder of your Xplr checkout. It contains the main `Cargo.toml` and the `src` folder. |
| Cargo and rustup | Cargo builds and tests Rust packages. rustup manages Rust compiler versions and components. |
| Package, crate, and module | A Cargo package is described by a `Cargo.toml`. A crate is a unit the Rust compiler builds, such as a library or executable. A module groups related code inside a crate, such as `crate::browser`. |
| Trait | A Rust contract that says what operations a type offers. A caller can use those operations with any type that implements the trait. |
| Assertion | A comparison between an expected and an observed result. A test might assert that the first byte in memory is `78` in hexadecimal. |

## Following data through a program

| Term | What it means here |
| --- | --- |
| Ownership | Responsibility for keeping data alive. A `Buff` can own the coordinates of a model and release its storage when it is done. |
| Borrow | Temporary access to someone else’s data. An `Arr` borrows values for reading. A `MutArr` borrows them for exclusive writing. |
| Index, ID, and segment | An index is a position, usually counted from zero in the [Silo examples](modules/silo.md). An ID is a value used to identify something in an owning model. A `USeg` describes a span of indexes to visit. |
| Contiguous storage | Elements that lie next to each other in memory. Visiting neighboring elements follows that same order in memory. |
| Size and capacity | Size counts the usable elements already stored. Capacity counts how many elements fit in the current storage. |
| Parsing and grammar | Parsing recognizes structure in input. A grammar describes that structure, such as a letter followed by three coordinates in an OBJ vertex line. |
| Serialization and schema | Serialization encodes values for a file or a message. A schema describes what those values mean, such as which fields give a circle’s center and radius. |
| Transaction | A group of operations with a defined completion or rollback point. A failed edit can be discarded so readers continue to see the previous usable document. |
| Queue and backpressure | A queue holds items until something can handle them. When a full queue makes a sender wait, that waiting is a form of backpressure. |

## Running work and drawing results

| Term | What it means here |
| --- | --- |
| Thread, job, and worker | A thread is a sequence of instructions the operating system can schedule. A job describes a piece of work. A worker takes a ready job and runs it. |
| Scoped execution and join | Workers borrow data for the duration of a scope. A join waits for them to finish so the caller knows when their borrowed access has ended. |
| Kernel and dispatch | A kernel describes a calculation, often for one position in an array. A dispatch asks a backend to run it for a range of positions. |
