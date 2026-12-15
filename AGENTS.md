# Agent instructions

## Engineering principles

- YAGNI: implement only requirements needed by the current milestone. No speculative features or extension points.
- KISS: prefer straightforward, readable solutions and small, focused changes.
- Prefer the language's standard library and native platform APIs before adding dependencies. Justify each new dependency.
- No obtuse abstractions: introduce an abstraction only when concrete use cases demonstrate its value. Prefer explicit control flow and descriptive names.
- Keep responsibilities narrow; test observable behavior and document important tradeoffs.

## Development workflow

- Work in small, independently reviewable slices.
- Run applicable formatters, linters and tests before committing.
- Report checks that could not be run; never claim unverified success.
- Keep documentation current; do not weaken acceptance checks to pass CI.

## Testing and quality assurance

- All new and modified code must be covered by meaningful automated tests appropriate to its behavior and risk. Testing is part of the definition of done.
- Write unit tests for isolated logic, including relevant edge cases and failure paths.
- Write integration tests where components, services, persistence or external interfaces interact.
- Add regression tests for bug fixes wherever applicable; demonstrate the original failure before the fix when practical.
- Use Playwright for end-to-end tests when browser-based user journeys require validation. Prioritize critical workflows over exhaustive UI coverage.
- Prefer deterministic tests of observable behavior over implementation details. Avoid unnecessary mocks, brittle tests and arbitrary coverage targets.
- Run relevant tests before committing and keep applicable CI test gates enabled. Explicitly report any tests that cannot be executed or justified exceptions; never claim unverified success.

## Code quality and architecture

- Follow DRY where duplication represents the same knowledge or business rule. Do not introduce abstractions merely to eliminate similar-looking code.
- Maintain clear separation of concerns and well-defined responsibilities.
- Prefer composition over inheritance where appropriate.
- Handle errors explicitly. Never silently swallow failures.
- Prefer immutable data where practical and minimise shared mutable state.
- Comments should explain intent, constraints and reasoning rather than restate the code.
- Avoid premature optimisation. Measure before introducing complexity for performance reasons.

## Security and dependency management

- Design for security and privacy by default.
- Follow the principle of least privilege.
- Never commit secrets, credentials or sensitive personal information.
- Validate untrusted input at system boundaries.
- Never disable security controls to work around implementation problems.
- Evaluate dependencies for necessity, maintenance status, security and licence compatibility.
- Avoid unnecessary collection, retention or transmission of user data.

## Change management

- Stay within the agreed scope of the task.
- Do not introduce unrelated refactoring or formatting changes.
- Do not silently change public contracts, APIs or established behaviour.
- Document breaking changes and provide migration guidance where applicable.
- Preserve existing functionality unless its removal is explicitly requested.
- Remove obsolete code rather than leaving commented-out implementations.
- When requirements are ambiguous and the decision has significant consequences, request clarification rather than inventing requirements.

## Documentation and observability

- Keep documentation, architecture descriptions and implementation aligned.
- Document significant architectural decisions and their rationale.
- Provide actionable error messages with sufficient diagnostic context.
- Use appropriate structured logging where applicable.
- Never expose secrets or sensitive information through logs or error messages.

## Definition of done

A change is complete when:

- The agreed requirements are implemented.
- Applicable formatting, linting, compilation and tests pass.
- Relevant documentation is updated.
- Security and compatibility implications have been considered.
- No unrelated changes have been introduced.
- Known limitations, assumptions and unverified checks are explicitly reported.

## Mandatory Rust formatting

Whenever Rust source code is created or modified, agents MUST run the following commands from the repository root before committing or pushing:

```sh
cargo fmt --all
cargo fmt --all -- --check
```

Always run the formatter itself, not just the check. Include all resulting formatting changes in the commit. Do not knowingly commit or push unformatted Rust code.

If the execution environment lacks a Rust toolchain or repository checkout, explicitly report that formatting could not be executed. Do not claim formatting passed. Use a formatting-capable environment before treating the changes as ready to merge.

Keep existing CI formatting checks enabled.

## Automated fallback

When local formatting is unavailable, use a draft PR on a `feat/` or `fix/` branch and let CI apply formatting. The repository requires a `FORMAT_BOT_TOKEN` secret with contents write access for the correction job. Never expose the token to source execution. Require Final Rust acceptance on the corrected revision before merging.

## Cargo lockfile maintenance

For repositories that commit a root Cargo.lock, resolve manifest changes with
`cargo metadata --format-version 1` and verify with
`cargo metadata --locked --format-version 1`. Preserve existing locked versions
where Cargo permits; do not run cargo update or regenerate the entire lockfile
merely to repair consistency. Review dependency changes.

The automated formatting fallback may also add or modify the root Cargo.lock.
It must not modify Cargo.toml, delete the lockfile, or accept other paths beyond
the existing source allowlist. Keep FORMAT_BOT_TOKEN, same-repository feat/fix
branch restrictions, non-force pushes, and fresh acceptance checks on the
corrected revision. Locked Clippy and tests remain mandatory.
