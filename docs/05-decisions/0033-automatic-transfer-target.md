---
title: "ADR-0033 — Transfers to an automatic target, the most caught-up member (v1.22)"
type: adr
status: accepted
created: 2026-10-27
updated: 2026-10-27
tags: [chronos]
---

# ADR-0033 — Transfers to an automatic target, the most caught-up member (v1.22)

## Context

The fifth of the eleven milestones the owner chose after v1.17 ("okay go ahead
with candidates 1-11 in order"): transfers to an automatic target, from
[EXP-0023](../06-experiments/EXP-0023-leadership-transfer.md). Its row in the open
questions said, before v1.22, "Choosing a target automatically, and the §4.2.3
rule on real votes, are open".

[ADR-0019](0019-leadership-transfer.md) transfers only to a named target. It
rejected choosing one: "Needs a notion of suitability this model does not have."

Ongaro 2014, §3.10 (the copy with PDF SHA-256 `c9b8a814…`):
- "In some cases, one or more servers may be more suitable to lead the cluster
  than others. For example, a server with high load would not make a good
  leader, or in a WAN deployment, servers in a primary datacenter may be
  preferred in order to minimize the latency between clients and the leader."
  (p. 28)
- "Other consensus algorithms may be able to accommodate these preferences
  during leader election, but Raft needs a server with a sufficiently up-to-date
  log to become leader, which might not be the most preferred one. Instead, a
  leader in Raft can periodically check to see whether one of its available
  followers would be more suitable, and if so, transfer its leadership to that
  server." (pp. 28–29)
- "It is also possible for the target server to fail; in this case, the cluster
  must resume client operations. If leadership transfer does not complete after
  about an election timeout, the prior leader aborts the transfer and resumes
  accepting client requests." (p. 29)

Two implementations choose a target when none is named (their `main` branches,
read on 2026-10-24; SHA-256 in [sources.md](../08-research/sources.md)):
- hashicorp/raft: `LeadershipTransfer()` "will transfer leadership to a server
  in the cluster". With no server named the leader calls `pickServer`, whose
  comment reads "pickServer returns the follower that is most up to date and
  participating in quorum". It takes the voter other than itself with the
  highest next index, the first in configuration order on a tie, once.
- etcd: a leader shutting down gracefully transfers to `longestConnected`:
  "longestConnected chooses the member with longest active-since-time. It
  returns false, if nothing is active."

What this model knows of a member is its log, as far as the leader has heard
(the match index), and when the leader last heard from it. It has no load and
no places. So "suitable" here means caught up and available.

The §4.2.3 rule is not open in the code: [ADR-0021](0021-membership-changes.md)
added it as the opt-in vote lease (item 11) with the transfer's flag (item 12),
and [ADR-0024](0024-lease-reads.md) extended it in v1.18. Ongaro 2014, §4.2.3
(p. 42): "if a server receives a RequestVote request within the minimum election
timeout of hearing from a current leader, it does not update its term or grant
its vote", and the transfer's requests "can include a special flag to indicate
this behavior (“I have permission to disrupt the leader—it told me to!”)". No
experiment has measured a transfer under it: EXP-0023 ran without the vote
lease.

## Decision

1. **An input `AutoTransfer()`,** handed to a server like `TransferLeadership`:
   a transfer whose target the leader chooses.
2. **The choice.** Among the members of the leader's latest membership, other
   than itself, that it heard from lately, the one with the highest match index.
   - **Heard from lately:** the leader received an `AppendReply` of its own term
     from the member (a refusal counts, as for CheckQuorum) within the minimum
     election timeout of its own clock. A member it has not heard from yet in
     this leadership counts from the tick it became leader.
   - **Ties** go to the first such member after the leader in server order,
     wrapping around (n3's order is n4, n5, n1, n2): the server the handover demo
     names (ADR-0019 item 9).
   - Learners, a change's or caught up ahead
     ([ADR-0032](0032-joint-consensus-and-catch-up-ahead.md)), are not members
     and are never chosen.
3. **Once.** The target is chosen when the leader accepts the request and is not
   chosen again.
4. **Then it is a named transfer** (ADR-0019): `TransferStarted(term, target)`
   names the choice, and steps 1 to 3, the abort, the refusals with the target as
   hint, the lease given up (ADR-0024 item 7), the held writes refused
   ([ADR-0028](0028-fifo-client-order.md)), and the flagged `RequestVote` follow
   unchanged.
5. **Refusals,** observed as `AutoTransferRejected(reason)`: `NOT_LEADER`;
   `BUSY` when a named transfer would be refused as busy (a transfer or a change
   in progress, a joint configuration, or the leader's own configuration entry
   uncommitted; ADR-0021, ADR-0032); `NO_TARGET` when no member qualifies, as for
   a leader that is the only member.
6. **The monitor** checks every transfer, named or chosen: its target is another
   member of the leader's latest membership.
7. **Demos:** `handover auto` (EXP-0023's maintenance, the leader choosing),
   `handover down-target` and `handover down-auto` (the server after the leader
   crashes at the maintenance tick; two minimum election timeouts later the
   leader of that tick is asked to transfer to it, or to choose). Catalog names
   `handover-auto`, `handover-down-target`, `handover-down-auto`, in all eight
   configurations.
8. **The laboratory:** a **Transfer (auto)** control in the inspector, below Add
   to cluster and Remove from cluster, which hands the current leader an
   `AutoTransfer`, and a script line `transfer NODE auto`.
9. **No change to any vote rule.** The experiment measures transfers under the
   vote lease.
10. **A pre-registered experiment
    ([EXP-0037](../06-experiments/EXP-0037-automatic-transfer-target.md))** against
    EXP-0023's named targets.

## Alternatives

- **Named targets only** (ADR-0019 as it was): the caller must know which
  servers are up and caught up.
- **The highest next index** (hashicorp/raft): the next index is the leader's
  guess, equal for every member at the start of a leadership; the match index is
  what a member has said it stores.
- **The longest connection** (etcd): this model has no connections; the window
  of recent replies is its counterpart, and the log decides among those.
- **A fresh choice until `TimeoutNow`, or the first member to answer with the
  whole log after the start.** The latter would avoid a target lost in the very
  tick of the request, at the price of a round trip on every transfer; a fresh
  choice gains at most the jitter of one round trip, since the leader appends
  nothing while it transfers; both need a way to report a changed target.
- **Counting the votes (or pre-votes) the leader received as contact,** so that
  a member that neither voted nor answered does not count: this would keep a
  fresh leader from choosing a silent member in its first round trip. Not taken:
  the rule without it is simpler, a transfer is safe whoever is chosen, and the
  limit is stated below.
- **Ties to the lowest server, or a seeded draw:** the lowest server differs from
  the demo's named target whenever the leader is not n1 or n5, which would mix
  the tie rule into every comparison with EXP-0023; a draw needs a keyed stream
  (ADR-0007) for no gain.
- **A `TransferLeadership` with no target** (a null target): one type fewer,
  but a null would mean "choose", and a refusal would need a target it does not
  have.
- **A leader that checks periodically and transfers on its own** (§3.10's
  suggestion): a policy, not a mechanism, that would change runs no input asked
  to change.
- **A toolbar button:** the toolbar is full at 1440 pixels.

## Consequences

- New types: `AutoTransfer` (input), `AutoTransferRejected` (observation).
  `RaftNode` gains when it became leader and each member's latest reply time,
  both volatile and set or cleared when it becomes leader.
- The monitor's transfer discipline gains the target rule; it cannot fire in an
  earlier run, since a named transfer to a non-member or to itself is refused.
- `LabAction` gains `AutoTransfer`; scripts gain `transfer NODE auto`.
- **Limits:**
  - a server that fails in the tick of the request, or within the window, looks
    available: the leader may choose it, and the transfer then aborts after the
    minimum election timeout, as a named one to a lost target does;
  - in the first round trip of a leadership the choice is by position alone: a
    member never heard from, even one that did not vote, counts as available.
    So a member down for two windows is never chosen by a leader that has heard
    from its live members since its election, but a leader asked within a
    round trip of its election (only after a leader change, so only under loss;
    development seed 38: elected at t=159, asked at t=160) may have heard from
    nobody yet, and then takes the first member after it;
  - the window is the leader's own clock; under loss a live member whose replies
    were lost for a whole window is passed over, and a leader that heard from
    nobody refuses (`NO_TARGET`);
  - the window assumes a member answers at least once per minimum election
    timeout. `RaftConfig` only requires a heartbeat interval below the minimum
    election timeout, so with a heartbeat
    near the timeout plus jitter, a live member can drop out between heartbeats,
    and a lesser member is chosen or the request is refused `NO_TARGET`;
  - suitability is the log and recent contact only: no load, no place;
  - one choice per request; an aborted transfer is not retried with another
    target;
  - in EXP-0023's scenario the choice nearly always is the named target, so the
    automatic choice changes little there.

## Validation

- **Server, against scripted peers:** the most caught-up member, its match index
  rather than its next index; ties after the leader; the window, at its
  boundary, counted from the election for a member not heard from, afresh in
  each leadership, refusals counting and replies of other terms not; learners
  never chosen; each refusal; the choice kept while another member catches up
  first, and the chosen target as a refused client's hint.
- **A cluster case** that pins the window's length: the minimum election
  timeout, not the maximum.
- **A property test:** automatic transfers handed to leaders and to other
  servers under crashes, partitions, jitter, and loss, in sixteen
  configurations: no violation, the target rule included, and every request
  answered in its tick.
- **Monitor:** hand-built traces with a transfer to itself and to a spare.
- **Demos:** golden masters checked by hand; on seeds 1 to 12 without jitter the
  automatic run equals the named one but for its input; with a server down, the
  named transfer aborts and the chosen one completes, and under loss the leader
  of the asking tick is the one asked.
- **Laboratory:** script round trip and replay, the refusal of a client,
  controller, panel, and the window under Xvfb.
- **Unchanged:** every earlier fixture and committed dataset.
- **A mutation probe and the pre-registered experiment.**

## Relationships

Extends [ADR-0019](0019-leadership-transfer.md) (the transfer it runs). Uses
[ADR-0021](0021-membership-changes.md) (members, the vote lease and its flag),
[ADR-0032](0032-joint-consensus-and-catch-up-ahead.md) (when a transfer is busy;
learners), [ADR-0024](0024-lease-reads.md) (the lease given up),
[ADR-0013](0013-checkquorum.md) (a refusal counts as hearing from a member),
and [ADR-0026](0026-lab-membership-controls.md) (the inspector's controls).
Sources: Ongaro 2014, §3.10 (pp. 28–29) and §4.2.3 (p. 42); hashicorp/raft and
etcd, as above.

Later (2026-10-27): [ADR-0034](0034-message-sizes-and-chunked-snapshots.md) item 7 counts a `SnapshotReply` of the
leader's term as hearing from a member, beside an `AppendReply` (item 2 here),
so a member receiving a snapshot in chunks can be chosen; ADR-0034 states the
cost among its limits.
