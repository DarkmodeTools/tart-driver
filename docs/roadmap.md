# tart-driver roadmap

## Ownership and scope

All direct Tart CLI execution, argument construction, structured output parsing, VM inspection and process mechanics belong here. Forge Controller and Slice consume this library; neither should invoke Tart directly. Caller-specific configuration, scheduling, ownership authorization, recovery policy, SSH and runner registration remain in consumers.

The initial Forge audit (main, 329496bd8a8def68f021744c1d81ded7235d43d3 search snapshot) found policy, configuration, journal, storage, reconciliation and daemon code, but no implemented Tart lifecycle adapter in the inspected modules. No private Forge code is copied into this public 0BSD repository. Recheck inventory before migration.

| Slice | Deliverable | Acceptance |
|---|---|---|
| TD0 | Boundary and roadmap | Both projects agree on ownership |
| TD1 | Rust crate, executable discovery, explicit executable and TART_HOME configuration, version query | Fake executable tests; missing binary and failed commands reported; locked Linux CI |
| TD2 | Structured list and inspect | Verify actual Tart CLI schema; fixture and fake executable tests; externally started VMs visible |
| TD3 | Typed clone and resource configuration | Verify flags against supported Tart versions; argument safety, errors and timeout tests |
| TD4 | Typed run, stop and process lifecycle | Headless/network/display flags verified; explicit child ownership, bounded waits, no accidental stop on client drop; real macOS lifecycle acceptance |
| TD5 | IP lookup and explicit delete | Bounded IP lookup, error handling and confirmed absence; no implicit deletion or prefix-based cleanup |
| TD6 | Consumer integration | Forge pins tested revision; Slice consumes same API; no direct Tart CLI calls in consumers |
| TD7 | v0.1 release | Document supported versions, examples, limitations and real macOS results |

## Coordination

Forge M1 remains independent of live Tart operations. TD1–TD5 supply the mechanisms needed for Forge M2; Forge must retain its own ownership evidence, golden-image protection, admission and recovery gates. Slice may consume TD2 and TD4 incrementally; its UI is not a prerequisite for Forge adoption. No generic hypervisor abstraction or speculative async runtime. Use standard library first and justify dependencies.

## Testing

Linux fake-executable integration tests exercise argv, environment, exit status, malformed output and timeouts without Tart. Real Apple Silicon tests are opt-in, use disposable resources, and never modify golden images. Verify CLI flags and output against actual supported Tart versions before declaring compatibility. Follow AGENTS.md; enable existing CI when the crate is scaffolded.

## Progress — 2026-12-15

- TD1–TD5 implemented with Linux fake-executable tests; bounded inventory and standalone directory identity added.
- TD6: initial downstream consumer integration and native disposable lifecycle passed on Apple Silicon with Tart 2.43.0. This covers the shared-NAT happy path, not every option or failure path.
- Slice adoption, broader native tests, recovery validation and TD7 release remain outstanding. No general supported-version guarantee yet.
