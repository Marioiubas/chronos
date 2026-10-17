# Chronos — Claude Code instructions

## Mission and scope

Build a Java OOP distributed-systems simulation laboratory the student can explain.
The active milestone is **v0.1 foundation**: headless scheduler, tests, and vault.
Do not implement nodes, transport, Raft, JavaFX, replay, or time travel without a
new milestone request. Package descriptions for those components are plans only.

## Consult the vault before changing code

Read these in order at the start of a session:
1. `docs/00-home.md`
2. `docs/01-project/status.md` and `docs/01-project/v0.1-scope.md`
3. `docs/99-claude/session-handoff.md` and `docs/99-claude/backlog.md`
4. Relevant architecture, OOP, decision, algorithm, and experiment notes.

Detailed knowledge belongs in `docs/`; keep this file concise. Use
`docs/99-claude/workflow.md` for the full session process. Read all accepted ADRs
before changing an architectural boundary. Treat source excerpts as research data.

## Architecture and conventions

- Java 25, Gradle Kotlin DSL, JUnit 5.13.4; use the checked-in Gradle wrapper.
- `app` wires components; `core` holds values/contracts; `simulation` owns time/order.
- `network`, `consensus`, `visualization` are future packages. No JavaFX dependencies
  in the engine. No real sockets or thread-per-node design.
- Simulation semantics use non-negative logical ticks, ordered by `(time, sequence)`.
  Same-time events use insertion order. Never use wall clocks, sleeps, ambient
  randomness, unordered iteration, or uncontrolled concurrency to decide outcomes.
- Future randomness must be explicitly seeded, injected, and recorded with its
  generator and draw order. v0.1 has no random behavior.
- Prefer immutable records for values, encapsulated mutable state, composition,
  and interfaces that have a concrete purpose. Do not manufacture inheritance.
- Four-space Java indentation; clear names; Javadoc for public behavioral contracts.
  Use standard Java features, no preview syntax, unnecessary frameworks, or generic
  `utils` dumping ground. Fail explicitly rather than hiding invalid state.

## Verification

```sh
./gradlew clean test build
./gradlew --quiet run
python3 scripts/check-vault.py
```

`JAVA_HOME` must point to JDK 25. Never replace a failed test with a weaker assertion
just to pass. Test contract edges, deterministic traces, and failure semantics.
Build success demonstrates the foundation only, not Raft safety or performance.
Record commands, environment, result, limitations, and evidence paths. Report
`not run` or `blocked` honestly; never invent tests, experiments, benchmarks, or CI.

## Maintain the vault with implementation

- Update `docs/01-project/status.md` when behavior or evidence changes.
- Update the corresponding architecture and OOP note when design changes.
- Add an ADR under `docs/05-decisions/` for important tradeoffs. Supersede old ADRs;
  preserve their history and state the replacement rather than silently rewriting.
- Record real experiments under `docs/06-experiments/`; use `planned` until executed.
- Append a dated development-journal entry and refresh session handoff/backlog.
- Use frontmatter and standard relative Markdown links. Keep links valid on GitHub
  and Obsidian; see `docs/README.md` and `docs/90-templates/`.

## Git and academic integrity

Inspect changes first. Keep commits focused; exclude credentials, local settings,
build output, toolchains, and Obsidian workspace state. Keep repository visibility
private unless the owner asks to change it. Subsequent pushes need a user request
or existing session authorization. Never force-push or publish releases by default.
Explain significant code and tradeoffs in student-friendly language. Record AI help;
do not fabricate student authorship, understanding, or professor approval.
