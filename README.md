# tart-driver

A small Rust library providing a typed interface to the Tart CLI. Mechanisms, not orchestration policy.

**Status:** TD1 discovery and version query; acceptance pending.

## Scope

Binary discovery, VM discovery, typed launch options, process lifecycle, inspection and IP lookup.

See [roadmap](docs/roadmap.md), [definition of done](docs/definition-of-done.md) and [engineering rules](AGENTS.md).

## Development

Prefer simple solutions and standard libraries. Run `cargo fmt --all` and `cargo fmt --all -- --check` before committing Rust changes. The formatting bot requires a repository secret named `FORMAT_BOT_TOKEN`. CI is intentionally lightweight; real Tart tests are opt-in.

## License

[Zero-Clause BSD (0BSD)](LICENSE).

## Engineering standards

This repository follows the [DarkmodeTools engineering standards](https://github.com/DarkmodeTools/engineering-standards). The local [AGENTS.md](AGENTS.md) combines the common rules and applicable language-specific instructions. Testing is part of the definition of done.

## Usage (TD1)

```rust
use tart_driver::TartClient;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = TartClient::discover()?.with_home("/path/to/tart");
    println!("{}", client.version()?);
    Ok(())
}
```

Use `TartClient::from_executable` for explicit paths (including GUI launches with limited PATH). Without a home override, Tart inherits the process environment. Version queries are synchronous and return trimmed UTF-8 output; no version compatibility guarantee or timeout is implemented yet. Real Tart validation is pending.
