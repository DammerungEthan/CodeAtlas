# Contributing to CodeAtlas

Thank you for helping. These rules are the same whether you write the code by hand or with an AI tool. Also available [in Spanish](docs/CONTRIBUTING.es.md).

## What helps most

- A **small file that CodeAtlas gets wrong**: a missing link, a wrong one, or a crash. Send the file (or the few lines that reproduce it), what you expected and what you saw. Only share code you have the right to publish.
- Fixes with a test.
- Trying it where it has not been tried: Windows, and Linux distributions other than Debian 13.

Open an issue before a large change, such as a new language or a new view, so that the work is not wasted.

## Set up

You need stable Rust ([rustup](https://rustup.rs)) and a C/C++ compiler (see [Build from source](README.md#build-from-source)).

```sh
cargo run --release
cargo test --test graph_tests   # one suite, while you work
```

[`docs/OVERVIEW.md`](docs/OVERVIEW.md) says what each file does and [`PROJECT_STATUS.md`](PROJECT_STATUS.md) lists what is known not to work.

## Rules

- **Never execute the analyzed code.**
- **Never invent a relationship.** If static evidence does not establish it, mark it partial or unresolved, and say why (`Why` in `src/models/relationship.rs`).
- The application is Rust only; JavaScript, Python and C++ are input.
- `analyzer`, `models`, `graph` and `services` do not depend on the interface.
- Walk syntax trees iteratively, so that deeply nested input cannot overflow the stack.
- Text the user sees goes through `tr` or `trf!`, in English and Spanish.
- A new dependency needs a clear technical reason.
- Keep the change focused. Do not mix a fix with unrelated reformatting or refactoring.

## Tests

A change in analysis behavior needs a test. For call resolution, add a case to [`tests/corpus`](tests/corpus): a `//>` comment (`#>` in Python) after a line names what each call really runs, as described at the top of [`tests/accuracy_tests.rs`](tests/accuracy_tests.rs). Write the truth, even where the analyzer cannot reach it. A wrong link marked as resolved fails the build.

For interface changes, run the application and try them. Compiling is not enough.

## Before a pull request

```sh
cargo fmt
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

CI runs these and a release build on Linux and Windows.

In the description, say what changes, why, **how you checked it** and, if you used AI, **which tool and for what** (required). Name what you could not try. Add a screenshot for visible changes. Update the README or `PROJECT_STATUS.md` if behavior or limitations change.

## Using an AI tool

AI assistance is welcome, but **you must say that you used it**. Any pull request or issue written wholly or partly with AI, including code, tests, documentation, translations or the description itself, has to state it, naming the tool and what it did. Contributions that hide it may be closed.

The contribution is still yours:

- Read and understand every line before sending it, and be able to answer questions about it.
- Run the commands and the application yourself, or have the tool run them and read the real output. Never report a test, a platform or a screenshot that did not happen.
- Check that the APIs, crates and language rules it mentions exist and behave as it says.
- Watch for the usual excesses: code for features nobody asked for, rewrites of whole files, new dependencies, tests that only repeat the implementation, or a test weakened to make it pass.
- Do not paste private code, secrets or personal data into a tool, and only contribute code that you can license under Apache 2.0.

Point your tool to [`AGENTS.md`](AGENTS.md), which has the commands, layout and rules in short form. [`CLAUDE.md`](CLAUDE.md) is the full specification. The roadmap in `AGENTS.md` is a list of proposals: agree on a phase in an issue before working on it.

## License

Contributions are published under the [Apache 2.0 license](LICENSE), with the credits in [NOTICE](NOTICE).
