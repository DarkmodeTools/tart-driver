# Definition of done — v0.1

- Discover Tart using an explicit executable path or PATH; report missing binary and version errors.
- List and inspect local VMs using supported structured CLI output, including externally started VMs.
- Start and stop VMs with typed, verified CLI options for headless operation and networking; support display configuration according to actual Tart semantics.
- Support explicit cloning, resource configuration and deletion using verified CLI semantics; never implicitly delete resources.
- Retrieve VM IP addresses with bounded waits and clear errors.
- Document process ownership, shutdown, readiness and cancellation; test that dropping a client does not unexpectedly stop a VM.
- Use argument vectors, not shell interpolation; preserve meaningful exit status and diagnostics.
- Unit tests with a fake executable; opt-in real Tart integration tests on Apple Silicon.
- Validate compatibility with Forge and Slice independently; neither consumer blocks the other's adoption. Forge must pin a tested driver revision before live M2 operations.
- Document public API, examples, supported Tart versions and release under 0BSD.

Non-goals: generic hypervisor abstraction, scheduling, SSH provisioning, persistent state, UI.

All changes must also satisfy the engineering definition of done in [AGENTS.md](../AGENTS.md).
