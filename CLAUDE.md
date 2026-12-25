# Chronos — Claude Code instructions

## Mission and active scope

Build a pure Java distributed-systems simulation laboratory the student can explain.
The active milestone is **v0.1 foundation**: headless scheduler, tests, and vault.
No nodes, transport, Raft, desktop UI, replay, or time travel without a new milestone
request. Future package descriptions are plans only.

## Read the vault first

At each session read:
1. `docs/00-home.md` and `docs/01-project/status.md`.
2. `docs/01-project/v0.1-scope.md` and `docs/99-claude/session-handoff.md`.
3. `docs/99-claude/backlog.md`, relevant architecture/OOP notes, and accepted ADRs.
4. `docs/99-claude/workflow.md` for the full development process.

Detailed knowledge belongs in `docs/`; keep this file concise. Historical records
are evidence of earlier configurations, not current tooling instructions.

## Pure Java constraint and architecture

- JDK 25 or newer; compile application/tests for Java 25 without preview features.
- **JDK standard library only** for application, tests, build, packaging, and vault
  checks. Do not add external dependencies, build frameworks, or scripting runtimes.
- `tools/Chronos.java` is the source-launched JDK utility. Tests are explicit Java
  cases with always-active checks; they do not depend on the JVM `-ea` flag.
- Future desktop visualization uses the JDK's Swing/AWT, with simulation logic kept
  outside the UI. No desktop interface is implemented in v0.1.
- `app` wires components; `core` holds values/contracts; `simulation` owns time/order.
  `network`, `consensus`, and `visualization` are future packages. No real sockets or
  thread-per-node design. The engine never imports UI classes.
- Logical time is non-negative ticks, ordered by `(time, insertion sequence)`.
  Equal-time events use insertion order. No wall-clock decisions, sleeps, ambient
  randomness, unordered iteration, or uncontrolled concurrency in simulation policy.
- Future randomness must be seeded, injected, and recorded with generator identity
  and draw order. v0.1 has no random behavior.
- Prefer immutable value records, encapsulated state, composition, and purposeful
  interfaces. Do not add inheritance or layers just to demonstrate OOP.
- Four-space Java indentation; clear names; Javadoc for public behavioral contracts.
  Fail explicitly on invalid state. Do not weaken checks to make failing tests pass.

## The Rust part

`rust/` checks evidence bundles and writes IntelligenceOS envelopes (ADR-0072). It
uses the Rust standard library only and does not change the Java rules above. No
simulator is there yet: the work branch lands in the parts that ADR lists. Its checks,
from `rust/`: `cargo fmt --check`, `cargo clippy --release --all-targets -- -D warnings`,
`cargo test --release`.

## Verify

From the repository root, with a full JDK available:

```sh
java tools/Chronos.java verify
```

Individual tasks: `build`, `test`, `run`, `check-docs`, `clean`. The packaged program
runs with `java -jar build/chronos.jar`. Generated outputs stay in ignored `build/`.
Record actual command, JDK/OS, result, source revision, and limitations. Report
`not run` or `blocked` honestly. Passing scheduler checks is not Raft correctness or
a benchmark. Historical test results do not validate changed code.

## Maintain the vault with the code

Update status and relevant architecture/OOP notes when behavior changes. Add a
numbered ADR for significant tradeoffs; preserve and link superseded decisions.
Record real experiments under `docs/06-experiments/`, append a dated journal entry,
and refresh handoff/backlog. Use `docs/90-templates/` and relative Markdown links.
Separate accepted design, implemented behavior, planned work, and verified results.

## Git and academic integrity

Inspect user changes first and keep commits focused. Exclude credentials, generated
outputs, local JDKs, IDE caches, and Obsidian workspace/plugin state. Keep GitHub
private. Commit/push only within user/session authorization; never force-push or
publish releases by default. Record AI assistance and explain design tradeoffs so
the student can defend the code. Do not claim student mastery or course approval.
