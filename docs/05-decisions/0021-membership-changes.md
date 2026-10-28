---
title: "ADR-0021 — Membership changes, one server at a time (v1.10)"
type: adr
status: accepted
created: 2026-10-21
updated: 2026-10-27
tags: [chronos]
---

# ADR-0021 — Membership changes, one server at a time (v1.10)

## Context

The third of the four milestones the owner chose after v1.7 ("lets do 1
through 4 in order").

Every Chronos cluster has had a fixed membership: `RaftNode` counts majorities
over the members it was built with. Ongaro's dissertation, chapter 4
(pp. 32–47), changes membership through the log:
- "Raft restricts the types of changes that are allowed: only one server can be
  added or removed from the cluster at a time", because then "any majority of
  the old cluster overlaps with any majority of the new cluster" (§4.1).
- "The new configuration takes effect on each server as soon as it is added to
  that server's log ... each server always uses the latest configuration found
  in its log", and "a server must be prepared to fall back to the previous
  configuration in its log" when an uncommitted entry is removed.
- A leader starts no change until the previous one has committed, and
  "servers process incoming RPC requests without consulting their current
  configurations".
- A new server first catches up as a non-voting member, in rounds; the leader
  aborts if it "does not make progress for an election timeout" (§4.2.1,
  Figure 4.1).
- A leader that removes itself manages the new configuration without counting
  itself, and steps down once it has committed it (§4.2.2).
- Removed servers can disrupt the cluster with higher terms; the remedy is that
  "if a server receives a RequestVote request within the minimum election
  timeout of hearing from a current leader, it does not update its term or
  grant its vote", with a flag for leadership transfer (§4.2.3).
- A snapshot stores "the latest configuration as of that index" (§5.1; ADR-0020
  had none to keep).

After the dissertation, Ongaro reported a bug in single-server changes on the
raft-dev list ("bug in single-server membership changes", 10 July 2015,
<https://groups.google.com/g/raft-dev/c/t4xj6dJTP6E>; read in a headless
browser on 2026-10-21). Two concurrent changes across term boundaries can have
quorums that do not overlap, so two leaders can be elected for one term; the
post gives counter-examples from a four-server cluster. The fix: "a leader may
not append a new configuration entry until it has committed an entry from its
current term ... This change would mean rejecting or delaying membership change
requests until the no-op entry is committed."

## Decision

### Configurations

1. **A `Membership` value** is the set of voting servers. A configuration entry
   is a `LogEntry` with command `config` and a membership, printed only when
   set, so every earlier entry prints as before.
2. **Each server uses the latest membership in its log,** else its snapshot's,
   else its bootstrap membership, committed or not, and falls back when a
   configuration entry is truncated. It observes `MembershipAdopted(index,
   membership)` whenever that changes.
3. **Bootstrap:** the cluster's initial members start with the initial
   membership. Spare servers start with an empty membership and an empty log,
   and learn the membership through replication (§4.4).
4. **Majorities count members only:** votes, commitment, CheckQuorum, and
   ReadIndex confirmations count the members of the server's latest
   membership, and the server itself only if it is one. Messages are processed
   whoever sends them (§4.1); a server only checks that a sender is a server.
5. **Elections:** a server with an empty membership never times out. A server
   outside its own non-empty membership still stands, without voting for
   itself (§4.2.2; implementation note 1), and asks the members.

### Changes

6. **Inputs `AddServer(node)` and `RemoveServer(node)`,** handed to a server
   like `TransferLeadership`. A non-leader, a leader with a change in progress
   or a transfer, and a change that changes nothing (adding a member, removing
   a non-member) are refused with `MembershipChangeRejected(change, reason)`.
   Started changes are observed as `MembershipChangeStarted(term, change)`.
7. **Catching up (§4.2.1):** a server to be added first receives the log as a
   non-voting learner, from index 1 (or the snapshot): the leader cannot know
   its log, and backing off one entry per round trip could outlast the
   timeout. Replication is split into rounds; a round ends when the learner
   holds the leader's last index from the round's start. The first round that
   ends within the minimum election timeout completes the catch-up. After ten
   rounds, or after a minimum election timeout without progress (the
   `catchup` timer), the leader aborts with `MembershipChangeAborted(term,
   change, TIMEOUT)`.
8. **The configuration entry** is appended once the change is ready, the
   previous configuration is committed, and an entry of the leader's current
   term is committed (the 2015 fix); until then the change waits. The new
   membership differs from the old by exactly one server.
9. **The change completes when the entry commits** (`MembershipChangeCommitted
   (term, change, index)`). A leader that has removed itself then steps down
   (§4.2.2). A leader that stops leading drops a change in progress
   (`MembershipChangeAborted(term, change, LEADERSHIP_LOST)`).
10. **Replication follows the membership:** a leader replicates to the members
    of its latest membership and to a learner; a removed server no longer gets
    heartbeats.

### Disruptive servers

11. **An opt-in vote lease (`RaftConfig.voteLease`, `leasevote=on`):** a server
    that heard from a leader within the minimum election timeout answers a
    `RequestVote` with a refusal in its own term, without adopting the higher
    one (§4.2.3). Off by default, so every earlier trace and dataset is
    unchanged; PreVote (ADR-0012) already applies the same lease to pre-votes.
12. **The transfer flag:** an election started by `TimeoutNow` sends
    `RequestVote(..., transfer=true)` (printed only when set), which the lease
    does not refuse.

### Snapshots, checking, measuring

13. **A snapshot carries the latest membership at or below its index,** when a
    configuration entry was compacted (printed only then); installing or
    restoring one adopts it.
14. **The monitor learns memberships** from the bootstrap and the
    `MembershipAdopted` observations:
    - leader legitimacy counts votes from a majority of the leader's own
      membership;
    - a leader appends a configuration entry only after applying its previous
      configuration entry and an entry of its own term, and only one server
      apart;
    - the final-log check counts the members of the latest committed
      membership.
15. **`RaftCluster` with spares:** `members()` still lists every server, spares
    included, and `bootstrap()` gives the initial membership. `converged()`
    compares the members of the latest committed membership; for a cluster that
    never changes, the old meaning. The timeline counts a leader as available
    when its side holds a majority of its own membership.
16. **Metrics group `membership`:** changes started, committed, aborted, and the
    ticks from start to commit summed over committed changes.
17. **A demo, `membership add|remove|remove-leader`:**
    - `add`: three members, a spare n4, and a writer; at t=60 (or the first tick
      after with a leader) the leader is asked to add n4;
    - `remove`: five members and a writer; the server after the leader is
      removed and keeps running, so it stops hearing heartbeats;
    - `remove-leader`: the leader is asked to remove itself.
    The run ends 300 ticks after the request.
18. **A pre-registered experiment (EXP-0025):** a removed server left running,
    with and without the vote lease and PreVote; catch-up rounds for a new
    server, with and without snapshots.
19. **Command line and plans:** the Raft demos and `lab` take `leasevote=on`,
    and a lab script's header carries it (written only when on). The catalog
    gains the vote lease as a fourth option, so every demo has eight
    configurations (`NAME-leasevote`, `NAME-prevote-leasevote`, and so on). The
    laboratory's controls for membership are left to a later milestone (the
    backlog lists them).

## Alternatives

- **Joint consensus (§4.3):** arbitrary changes in one step, at the cost of a
  second kind of majority everywhere. The dissertation recommends single-server
  changes.
- **Apply the configuration when committed** (as etcd does when applied): equally
  safe with single-server changes, but not the dissertation's rule, and the
  leader would need to know when a majority had adopted it.
- **Remove the leader through a leadership transfer** (§4.2.2's other option):
  simpler for the leader, but the dissertation's own approach shows a leader
  managing a membership it is not in, which is worth seeing.
- **The vote lease always on:** it would change every earlier trace and dataset
  in which a higher term reaches a follower that still hears its leader.
- **Followers reporting their log length** to speed up the catch-up (§4.2.1):
  would change the backoff in every earlier run.

## Consequences

- `RaftNode` computes its membership from its log, snapshot, and bootstrap,
  and every majority goes through it.
- New types: `Membership`, `AddServer`, `RemoveServer`, `MembershipAdopted`,
  `MembershipChangeStarted`, `MembershipChangeCommitted`,
  `MembershipChangeAborted`, `MembershipChangeRejected`.
- `LogEntry`, `Snapshot`, and `RequestVote` gain an optional field each, and so
  do `EntryAppended` and `EntryApplied` (implementation note 4).
- **Limits:** one change at a time, single-server changes only, no automatic
  replacement, no client-side discovery of new servers (clients know every
  server, spares included), no membership controls in the laboratory yet.

## Implementation notes

Settled while implementing, on 2026-10-21, before any result was seen. The
dissertation's wording was checked in its source (`membership/availability.tex`
in Ongaro's public dissertation repository).
1. **Standing (decision 5).** "Without voting for itself" means its own vote does
   not count: "It does not count its own vote in elections unless it is part of
   its latest configuration". Like every candidate it still votes for itself, so it
   cannot vote for another in that term. Such a server stands because "it might
   still be needed until the C_new entry is committed"; one that knows its
   exclusion is committed no longer stands. A leader outside its committed
   membership steps down, which also covers a removed server that wins an election
   before it learns that its removal committed.
2. **Refusals (decision 6).** Two more cases: `LAST_MEMBER` for removing the only
   member, and `BUSY` also for a leader outside its own membership. A transfer is
   refused with `BUSY` during a change, and with a new `NOT_MEMBER` for a server
   outside the membership (before, a non-member target failed as an input error).
3. **The wait for the previous configuration (decision 8)** follows from the wait
   for an entry of the term, under one change at a time. An earlier leader's
   configuration entry precedes this term's entries, and this leader's own changes
   end only when their entries commit. The server therefore checks it as an
   invariant (an `IllegalStateException`), and the monitor checks both waits
   independently.
4. **Entry observations.** `EntryAppended` and `EntryApplied` also carry a
   configuration entry's membership (printed only then), so the monitor rebuilds
   the exact entry for its log checks.
5. **The `add` demo (decision 17)** runs on the demos' five-node cluster, like
   every other demo (ADR-0015): four members and a spare n5.
6. **Earlier output.** The transfer flag prints in the elections a transfer
   starts. So the `handover-transfer` golden master and one `RaftNodeTest`
   expectation gain `, transfer=true` on those `RequestVote` lines. Every other
   fixture, and all 54 committed datasets, are unchanged (regenerated and
   compared).

## Validation

- **Server:** catch-up rounds, completion, and both aborts; the waits for the
  previous configuration and for an entry of the term; fallback on truncation;
  majorities over the membership; a leader removing itself; a removed server's
  elections; the vote lease and the transfer flag; spares that never stand;
  snapshots carrying the membership.
- **Monitor:** hand-built traces for each new rule.
- **Demo:** golden masters checked by hand.
- **Unchanged:** every earlier fixture and committed dataset.
- **A mutation probe and the pre-registered experiment.**

## Relationships

Extends [ADR-0009](0009-replication-recovery-partitions.md) (replication),
[ADR-0012](0012-prevote.md) (the lease rule on pre-votes),
[ADR-0019](0019-leadership-transfer.md) (the transfer flag it left out), and
[ADR-0020](0020-snapshots-and-log-compaction.md) (the membership in a
snapshot). Sources: Ongaro 2014, chapter 4 and §5.1; Ongaro, raft-dev, 10 July 2015.

Later (2026-10-27): [ADR-0034](0034-message-sizes-and-chunked-snapshots.md) item 8 also counts a learner's progress in
a snapshot sent in chunks: its records held, past the most it held since its
match index last grew, restart the catch-up timer. Rounds still end only on
match indexes.
