# tart-driver

A small Rust library providing a typed interface to the Tart CLI. Mechanisms, not orchestration policy.

**Status:** Planning / pre-implementation.

## Scope

Binary discovery, VM discovery, typed launch options, process lifecycle, inspection and IP lookup.

See [definition of done](docs/definition-of-done.md) and [engineering rules](AGENTS.md).

## Development

Prefer simple solutions and standard libraries. Run `cargo fmt --all` and `cargo fmt --all -- --check` before committing Rust changes. The formatting bot requires a repository secret named `FORMAT_BOT_TOKEN`. CI is intentionally lightweight; real Tart tests are opt-in.

## License

[Zero-Clause BSD (0BSD)](LICENSE).
