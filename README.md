# tart-driver

A small Rust library providing a typed interface to the Tart CLI. Mechanisms, not orchestration policy.

**Status:** TD1–TD5 implemented, bounded inventory and standalone directory identity available; initial native consumer lifecycle passed on Tart 2.43.0. Full acceptance and release pending.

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

Use `TartClient::from_executable` for explicit paths (including GUI launches with limited PATH). Without a home override, Tart inherits the process environment. Version queries are synchronous and return trimmed UTF-8 output; no version compatibility guarantee or timeout is implemented yet. See native evidence below.

## TD2 inventory

`client.list()` returns local VM summaries; `client.inspect(name)` returns CPU, memory in MiB, display, MAC, OS and observed state. State is preserved as text, including future values. Unknown JSON fields are ignored; required fields and malformed JSON produce errors. Disk fields are intentionally deferred because Tart versions differ in their representation. Inventory is a point-in-time observation, not ownership evidence. Commands remain synchronous without deadlines.

Schema references: [List.swift](https://github.com/openai/tart/blob/main/Sources/tart/Commands/List.swift), [Get.swift](https://github.com/openai/tart/blob/main/Sources/tart/Commands/Get.swift). See native evidence below.

## TD3 provisioning

`clone_local(source, destination, timeout)` accepts local names only and never requests overwrite. `configure_resources(name, VmResources { cpu, memory_mib }, timeout)` sets both resources. Caller must authorize targets and ensure appropriate VM state. Mutation commands set TART_NO_AUTO_PRUNE=1, discard stdout/stderr, and report exit status or timeout. Timeout kills and reaps the direct child, not its descendants; partial changes may remain and callers must reconcile before retrying. Read-only queries remain unbounded. See native evidence below. Flags checked against upstream Clone.swift and Set.swift on main; installed version compatibility remains pending.

## TD4 lifecycle

`run(name, &RunOptions)` spawns Tart and returns a `RunProcess`; spawn is not readiness. Shared NAT is default; bridged networking takes an interface name. Headless mode maps to --no-graphics. Display dimensions are configured separately with set --display before launch. Run output is discarded and Unix children use a separate process group. `try_wait` and `wait_timeout` observe the direct child without killing it; dropping the handle attempts to start a background reaper and never signals the VM. Reaper thread creation can fail; no persistence across host shutdown is promised. `stop(name, graceful_seconds, timeout)` invokes Tart's named stop, which may force termination or discard suspended state; caller authorizes the target. Outer timeout must exceed graceful timeout. Stop success is not independent confirmation of absence or stopped state. Real Apple Silicon validation remains required; upstream Run.swift, Stop.swift and Set.swift checked on main, not installed version.

## TD5 IP and deletion

`ip(name, resolver, wait_seconds, timeout)` returns an IPv4Addr using DHCP, ARP or guest agent. An IP is not proof of readiness. The outer deadline must exceed Tart's wait. `delete_local(name, timeout)` deletes one explicit local name and verifies absence in a fresh local inventory within the remaining budget. Errors do not prove absence; callers must authorize deletion and prevent concurrent replacement. No implicit stop or cleanup. Bounded capture discards stderr, limits stdout to 8 MiB and uses a reader thread which may outlive the deadline if descendants retain the pipe. Direct-child termination is best effort. See native evidence below.

## Bounded inventory (TD6b)

Use `list_timeout(Duration)` and `inspect_timeout(name, Duration)` in orchestration loops. Existing list/inspect methods remain unbounded for compatibility. Bounded calls share TD5 capture limits, discarded stderr and best-effort child termination; a reader may outlive the deadline if descendants retain stdout. Errors are not empty inventory. Inspection accepts local names only. Deletion verification uses the same bounded list API.

## Local filesystem identity

On Unix, local_directory_identity observes device, inode and creation time for standalone VMs under an explicit canonical absolute TART_HOME/vms/name. Verified against upstream VMStorageLocal.swift and VMDirectory.swift. Requires regular config.json, nvram.bin and disk.img on the same device, rejects symlinks and stacked layouts. No Tart subprocess or directory creation. Missing creation time fails closed. Device numbers are not persistent volume UUIDs; callers must independently verify volume identity and exclude concurrent changes. This is not an atomic filesystem snapshot or proof of ownership. See native evidence below.

## Native evidence (2026-12-15)

A downstream consumer reported a successful disposable Apple Silicon macOS lifecycle using Tart 2.43.0, covering local inventory, standalone identity, clone, CPU/memory configuration, headless shared-NAT run, DHCP IP, stop, deletion and child exit. This is consumer-reported happy-path evidence, not comprehensive compatibility certification. Bridged launch, display configuration, failure/recovery paths and other versions remain unverified. Prefer bounded inventory methods in orchestration.
