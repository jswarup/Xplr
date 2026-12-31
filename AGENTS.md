# Xplr agent guide

Read and follow [houserules.md](houserules.md) before changing code. It covers [change management](houserules.md#change-management), [engineering conventions](houserules.md#architecture-and-performance), [formatting](houserules.md#formatting) and [verification](houserules.md#verification).

## Working together

The user defines the goal and constraints. The agent implements the change and explains the result so the user can review it. Aim for Rust code a reader can understand and maintain. A reviewer should be able to tell where data lives, who can change it and when the work is complete.

State assumptions and relevant trade-offs before implementation. Recommend a simpler approach when one meets the goal. Ask for clarification when the intended outcome is unclear. Define success in observable terms and verify the result independently.

## Source guide

The desktop application starts in [src/main.rs](src/main.rs). Its [UI](src/fascia/xplrui/mod.rs) and [file manager modules](src/fenst/xplr/mod.rs) share the application state in [src/app.rs](src/app.rs). [Search](src/fenst/xplr/search.rs) uses [Flux replacement templates](src/pedestel/flux/replacement.rs) for editor and folder replacements. The remaining examples in `src/pedestel`, `src/skene` and `src/parvis` sit outside the desktop module tree. Some depend on additional modules.

To follow a writable range through a handoff, start with the [six-slot example](wiki/modules/flock.md). Read [`CpuOutputPartition::SplitAt` and `ExecuteScoped`](src/skene/flock/kernel.rs), then check the [expected indexes and worker results](src/skene/flock/_tests.rs).

| Topic | Local references |
| --- | --- |
| Storage, borrowing and traversal | [Silo guide](wiki/modules/silo.md), [complete Silo folder](src/pedestel/silo/), [`USeg`](src/pedestel/silo/useg.rs), [tests](src/pedestel/silo/_tests.rs) |
| Scoped workers | [Flock](src/skene/flock/), [Heist executor](src/skene/heist/scoped.rs), [Stalks locks and worker traits](src/pedestel/stalks/work.rs) |
| Kernel operations | [Symph operation definitions](src/skene/symph/compute.rs), [computation helpers](src/skene/symph/compshade.rs) |
| Stream contracts | [Flux input streams](src/pedestel/flux/instream.rs) |
| Test registration and examples | [Cove guide](wiki/modules/cove.md), [Cove](src/pedestel/cove/), [`jeeves_test!`](src/pedestel/cove/jeeves.rs), [Fenst example types](src/parvis/fenst/example.rs) |
| Terminology and methods | [Glossary](wiki/glossary.md), [Cove, Silo and Flock method tables](wiki/project-reference.md) |
| Source layout and debugging | [EditorConfig](tools/formatting/.editorconfig), [rustfmt](tools/formatting/rustfmt.toml), [MSVC visualizers](tools/xplr.natvis) |

## Writing documentation

Write the README and wiki for an absolute beginner. Assume the reader has never used Xplr and may also be new to terminals, Rust, or the domain. Use a conversational voice and give the reader enough detail to follow the reasoning at their own pace.

- Start with a concrete goal or situation. Walk through a small example using specific inputs, explain why each step matters, and show the result the reader can observe or calculate.
- Explain unfamiliar terms and acronyms in plain language when they first matter. Connect them to the example and link to the [wiki glossary](wiki/glossary.md) or a focused guide where useful.
- When giving a command, explain where to run it, what the reader needs beforehand, and how to recognize success. Explain common failure output when it helps the reader finish the example. Label hand-worked examples as such when there is no corresponding command.
- Keep detailed reference material available after the walkthrough. Explain who owns the data, who can change it, where it goes next, and when an operation is complete whenever those details matter.
- Mark dated findings and proposals as such. Check statements about current behavior against the owning code or tests when revising a guide, and link to the source or a relevant test that readers can follow.
