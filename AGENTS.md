# Agent instructions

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

## Engineering principles

- YAGNI: implement only requirements needed by the current milestone. No speculative features or extension points.
- KISS: prefer straightforward, readable solutions and small, focused changes.
- Prefer Rust's standard library (and platform standard APIs) before adding dependencies. Justify each new dependency.
- No obtuse abstractions: introduce an abstraction only when concrete use cases demonstrate its value. Prefer explicit control flow and descriptive names.
- Keep responsibilities narrow; test observable behavior and document important tradeoffs.
