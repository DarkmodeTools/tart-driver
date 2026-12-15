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

## TD2 inventory

`client.list()` returns local VM summaries; `client.inspect(name)` returns CPU, memory in MiB, display, MAC, OS and observed state. State is preserved as text, including future values. Unknown JSON fields are ignored; required fields and malformed JSON produce errors. Disk fields are intentionally deferred because Tart versions differ in their representation. Inventory is a point-in-time observation, not ownership evidence. Commands remain synchronous without deadlines.

Schema references: [List.swift](https://github.com/openai/tart/blob/main/Sources/tart/Commands/List.swift), [Get.swift](https://github.com/openai/tart/blob/main/Sources/tart/Commands/Get.swift). Real macOS verification pending.

## TD3 provisioning

`clone_local(source, destination, timeout)` accepts local names only and never requests overwrite. `configure_resources(name, VmResources { cpu, memory_mib }, timeout)` sets both resources. Caller must authorize targets and ensure appropriate VM state. Mutation commands set TART_NO_AUTO_PRUNE=1, discard stdout/stderr, and report exit status or timeout. Timeout kills and reaps the direct child, not its descendants; partial changes may remain and callers must reconcile before retrying. Read-only queries remain unbounded. No real Tart validation yet. Flags checked against upstream Clone.swift and Set.swift on main; installed version compatibility remains pending.
