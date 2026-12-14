---
title: "2026-12-14 — R5: PreVote and CheckQuorum in Rust"
type: journal
status: verified
created: 2026-12-14
updated: 2026-12-14
tags: [chronos]
---

# 2026-12-14 — R5: PreVote and CheckQuorum in Rust

## Intent

The owner asked to continue with R5
([ADR-0041](../05-decisions/0041-rust-port.md)): the first options, in the
order they were built. These are PreVote (v1.1,
[ADR-0012](../05-decisions/0012-prevote.md)) and CheckQuorum (v1.2,
[ADR-0013](../05-decisions/0013-checkquorum.md)). The parity targets are the
two fixtures that use them: `partition-majority-leader-prevote.trace` and
`stale-leader-prevote-checkquorum.trace`.

## Changes and rationale

- **Both options in one milestone.** The stale-leader fixture runs with both,
  and CheckQuorum is small: one timer and one set.
- **PreVote**, in `rust/src/consensus/node.rs`:
  - two messages, `PreVote` and `PreVoteReply`, with Java's checks and
    printed forms;
  - the pre-candidate: with `prevote=on` the election timer starts a pre-vote
    round, and only a majority of grants for the current term plus one starts
    the real election;
  - a voter grants without changing its term, vote, or timer, and only when
    it has heard from no leader within the minimum timeout;
  - a pre-vote request, or a grant, proposes a term nobody holds, so its term
    is never adopted; a refusal's term is.
- **CheckQuorum**:
  - a leader starts the `quorum` timer at its minimum timeout;
  - it collects the servers that answered it, refusals included;
  - at each check it steps down in its term unless a majority answered,
    counting itself;
  - stepping down cancels the timer, and recovering forgets the answers.
- **Options.** `prevote=` and `checkquorum=` now run in every ported demo.
  When other feature options are on, the refusal names only those, as in
  "Not yet ported to Rust: partition minority-leader snapshot=8".
  `RaftConfig::is_ported` says which options the port runs.
- **Invariants.** The R3 monitor already checked the pre-vote term rule:
  pre-candidates keep their term and vote. Nothing new was needed.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux:

- **`cargo test --release` in `rust/`:**
  - 138 unit tests. The 22 new ones:
    - 21 port Java's `RaftNodeTest` PreVote and CheckQuorum cases with their
      expected lines. Java's lease-bound case waits for leases (v1.13).
    - 1 checks the new messages' fields and printed forms.
  - A sweep of `raft` and `stale-leader` with PreVote, CheckQuorum, and both,
    for 20 seeds under three fault mixes: every run keeps the invariants and
    repeats exactly.
  - 14 parity tests. `partition majority-leader prevote=on` and `stale-leader
    prevote=on checkquorum=on` print their fixtures byte for byte, twice.
- **`cargo clippy --release --all-targets -- -D warnings`:** nothing reported.
- **`cargo fmt --check`:** clean.
- **Differential runs against the Java jar:**
  - 350 command lines across the five Raft demos, each with `prevote=on`,
    `checkquorum=on`, both, and `prevote=off checkquorum=on`. Each demo ran
    under:
    - seeds 0, 1, 7, 42, and -5, each under three fault mixes;
    - drift with bandwidth;
    - regions;
    - two invalid or unported lines.
  - 345 lines matched in stdout, stderr (with R4's rule for failed runs), and
    exit status.
  - The other 5 are the intended difference: `prevote=on snapshot=8` runs in
    Java and is refused here with status 2, since snapshots are not ported yet.
  - The R3 sweep (137 lines) and the R4 sweep (295 lines) ran again on the
    final binary: 0 mismatches.
- **`java tools/Chronos.java verify`:** not re-run for this commit. Nothing
  under `src/` or `tools/` changed since it last passed.

## Findings and limitations

- GitHub CI still cannot confirm this. Both jobs are refused before starting
  by the account's billing block (see the
  [R3 journal](2026-12-14-r3-rust-raft.md)).
- The finite differential runs are evidence, not proof of equivalence.

## Student explain-back

Not assessed. The Rust port is not part of the defense material (ADR-0041).

## Next session

R6: clients on the network with retries and deduplication (v1.5,
[ADR-0016](../05-decisions/0016-client-retries-and-deduplication.md)), with the `client` demo's
three fixtures. The experiment-side features of v1.3, v1.4, and v1.6 (time
series, cluster lines, latency) come with the experiment runner.
