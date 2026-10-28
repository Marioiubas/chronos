---
title: "ADR-0032 — Membership, continued: catching a server up ahead, and joint consensus (v1.21)"
type: adr
status: accepted
created: 2026-10-24
updated: 2026-10-27
tags: [chronos]
---

# ADR-0032 — Membership, continued: catching a server up ahead, and joint consensus (v1.21)

## Context

The fourth of the eleven milestones the owner chose after v1.17 ("okay go ahead
with candidates 1-11 in order"): membership, continued, from
[EXP-0025](../06-experiments/EXP-0025-membership-changes.md) and the status note's
"Not claimed" before v1.21: "Membership changes are single-server only: no joint consensus, a
new server is caught up only once its change has started".

[ADR-0021](0021-membership-changes.md) changes the membership one server at a
time. A leader handed `AddServer` starts the change at once: it refuses other
changes and transfers from then on, replicates to the new server from index 1 as a
non-voting learner, in rounds, and starts the `catchup` timer. It appends the
configuration entry only once a round has ended within the minimum election
timeout and an entry of its term has committed. That is the phase Ongaro 2014
describes (§4.2.1, p. 37): "In order to avoid availability gaps, Raft introduces
an additional phase before the configuration change, in which a new server joins
the cluster as a non-voting member. The leader replicates log entries to it, but
it is not yet counted towards majorities for voting or commitment purposes." So
the gap of his Figure 4.4 does not arise here: in EXP-0025, at jitter 0 without
snapshots, every committed addition took exactly 4×latency, one round trip to
catch up and one to commit the entry with the new member counted.

What remains is where the catch-up sits. The empty log is shipped inside the
change, against the change's timer, which starts before the first reply. So a
change lasts two round trips; a server whose round trip reaches the minimum
election timeout can never be added (EXP-0025: all 800 additions at latency 10 and
12 aborted); and a retry starts again from index 1, although the dissertation
expects the opposite: "The caller may always try again (it will be more likely to
succeed the next time, since the new server's log will already be partially
caught up)" (p. 39). The same section notes other uses: "The mechanism to support
non-voting servers can also be useful in other contexts; for example, it can be
used to replicate the state to a large number of servers, which can serve
read-only requests with relaxed consistency" (pp. 37–38).

Joint consensus is the dissertation's first approach, "described only for
completeness" (§4.3, p. 43):
- "Now that we know about the simpler single-server approach, we recommend that
  one instead, since handling arbitrary changes requires extra complexity" (p. 43).
- "Log entries are replicated to all servers in both configurations. Any server
  from either configuration may serve as leader. Agreement (for elections and
  entry commitment) requires separate majorities from both the old and new
  configurations." (p. 44)
- "each server starts using a new configuration as soon as it stores the
  configuration in its log. This means that the leader will use the rules of
  Cold,new to determine when the log entry for Cold,new is committed." (p. 45)
- "Once Cold,new has been committed, neither Cold nor Cnew can make decisions
  without approval of the other, and the Leader Completeness Property ensures that
  only servers with the Cold,new log entry can be elected as leader. It is now safe
  for the leader to create a log entry describing Cnew and replicate it to the
  cluster." (p. 45)
- "a leader rejects additional configuration changes when a configuration change
  is already in progress (when its latest configuration is not committed or is not
  a simple majority)." (p. 45)
- "Implementing this required finding and changing about six comparisons in our
  Raft implementation" (p. 45). In Chronos every majority already goes through
  `Membership.isMajority`.
- A leader that is not in the new configuration "steps down once the Cnew entry is
  committed" (§4.2.2, p. 39); meanwhile "it replicates log entries but does not
  count itself in majorities" (p. 40).
- A removed server "can be shut down" once its removal commits (§4.1, p. 35), and
  "it is preferable to add servers before removing servers" in a series of
  single-server steps (§4.4, p. 46).

## Decision

### Catching a server up ahead of its change

1. **An input `CatchUp(server)`,** handed to a server like `AddServer`. A leader
   replicates its log to the server from index 1 (or its snapshot) as a non-voting
   learner: with no rounds, no timer, and no abort. It counts in no majority,
   because majorities count members only (ADR-0021 item 4). It is not a change: no
   entry, and other changes and transfers go on. Observed as `CatchUpStarted(term,
   server)`; refused as `CatchUpRejected(server, reason)` by a non-leader
   (`NOT_LEADER`), and for the leader itself, a member, or a server already
   replicated to (`NO_CHANGE`).
2. **It ends** when a configuration entry makes the server a member, or when the
   leader stops leading (a step-down or a crash forgets it, as it forgets the
   catch-up inside a change). An addition of the server that aborts leaves it a
   learner.
3. **A change keeps a learner's progress.** An `AddServer` or a joint change for a
   server caught up ahead starts its first round from what the server holds; if
   it holds the round's target already, the change is ready at once. ADR-0021's
   rounds, bound, and abort are otherwise unchanged.

### Joint consensus

4. **A membership may be joint.** `Membership` has incoming members and outgoing
   ones: a simple configuration has incoming members only; C_old,new has C_old as
   outgoing and C_new as incoming. Its members are both, and a majority is a
   majority of each. Since every majority goes through `Membership.isMajority` —
   votes and pre-votes, commitment, CheckQuorum, ReadIndex confirmations, and the
   lease — each follows §4.3's rule; a server counts itself in each half it belongs
   to. A joint membership prints `n1,n2,n3->n1,n4,n5`; a simple one as before.
5. **An input `JointChange(target)`:** a change to any non-empty simple membership
   in one step. Refused like `AddServer` (`NOT_LEADER`; `BUSY` for a change or
   transfer in progress, a leader outside its own membership, a joint latest
   configuration, or its own configuration entry uncommitted; `NO_CHANGE` for the
   same members). Observed as `MembershipChangeStarted`.
6. **New servers first:** every server of the target that is not a member is a
   learner of the change, caught up in ADR-0021's rounds, all together: a round
   ends when every learner holds its target, and progress is the slowest learner's.
   A target with no new server is ready at once.
7. **C_old,new** is appended once the change is ready and an entry of the leader's
   term has committed (the rule of ADR-0021 item 8, kept for every configuration
   entry). It takes effect at once.
8. **C_new** is appended by any leader whose latest configuration is a committed
   C_old,new, after a commit of its own term: the leader that started the change,
   or one that inherited the joint configuration, which would otherwise stay joint
   and refuse every change. From then on the servers only in C_old get no more
   entries (as a removed server, ADR-0021 item 10). The change ends when C_new
   commits (`MembershipChangeCommitted`, with C_new's index), and a leader outside
   C_new then steps down (§4.2.2).
9. **One change at a time:** while a leader's latest configuration is joint, it
   refuses every change and every transfer (`BUSY`), also when the change was not
   its own; and while its latest configuration is an entry of its own term that
   has not committed, every change and every transfer (p. 45: "a leader rejects
   additional configuration changes when a configuration change is already in
   progress (when its latest configuration is not committed or is not a simple
   majority)"). So a leader that inherited C_old,new and appended C_new behaves
   like the one that started the change: it hands over its leadership only once
   C_new has committed, and if it is outside C_new it steps down knowing that. An
   uncommitted entry of an earlier term still makes a change wait, as in
   ADR-0021.
10. **Snapshots** keep a joint configuration like any other (ADR-0021 item 13), and
    a truncated configuration entry falls back to the one before it.
11. **Single-server changes stay the default.** `AddServer` and `RemoveServer` run
    as before. No earlier demo, plan, or script sends `JointChange` or `CatchUp`,
    so every earlier trace, fixture, and dataset is unchanged.

### Checking and measuring

12. **The monitor** allows a configuration entry one server apart from a simple
    membership (ADR-0021), a joint one leaving the leader's own simple membership,
    or the incoming members of the leader's joint membership, each after the waits
    ADR-0021 checks. Leader legitimacy and the final-log check count a majority of
    each half of a joint membership.
13. **Demos:** `membership add-ahead` (the leader of t=60 is asked to catch the
    spare up; the leader 100 ticks later, to add it), `membership replace` (the
    leader keeps its place and every other member is replaced by a spare: four
    single-server steps, additions first, each handed to the leader of the moment
    once the step before has committed), and `membership replace-joint` (the same
    replacement in one joint change). In both replacements a removed server is
    shut down the tick after its removal commits, and an aborted change is handed
    again. Catalog names `membership-add-ahead`, `membership-replace`, and
    `membership-replace-joint`, in all eight configurations. No new metric.
14. **A pre-registered experiment
    ([EXP-0036](../06-experiments/EXP-0036-catch-up-ahead-and-joint-consensus.md)):** catching a server up ahead against
    EXP-0025's additions over distance, and replacing two servers in four steps
    against one joint change.

## Alternatives

- **Single-server changes only** (ADR-0021 as it was): arbitrary changes as a
  series of steps, which the dissertation recommends. Joint consensus is the
  approach most of the literature assumes and the one the Raft paper presents; a
  student should be able to show it, and measure what the extra mechanism buys.
- **Joint consensus for every change** (`AddServer` and `RemoveServer` through
  C_old,new): one path, but every earlier trace with a change would change, and a
  single-server change would take a round trip more for nothing.
- **A configuration flag** turning the single-server inputs into joint changes: a
  change of several servers needs a new input anyway.
- **Durable learners** in the configuration, as etcd keeps them: they survive a
  leader change, but need a third set in every configuration, entries that only add
  or drop learners, and rules for learners in a joint configuration.
- **A deadline for a catch-up ahead:** a learner counts in nothing, so a slow one
  costs only messages; the deadline belongs to the change, which still has
  ADR-0021's.
- **Only the leader that started a joint change leaves it:** a leader that
  inherits C_old,new would stay joint for good.
- **Overlapping changes** (p. 45: "there would not be much practical advantage").
- **The leader leaves by a transfer** before C_new (§4.2.2's other approach):
  C_old and C_new may share no server to transfer to, the case for which the
  dissertation kept a leader managing a configuration without itself.

## Consequences

- `Membership` gains outgoing members, `isJoint`, `jointWith`, `leaving`, and
  `mayChangeTo`; `members()` returns both halves.
- New types: `JointChange`, `CatchUp`, `CatchUpStarted`, `CatchUpRejected`.
  `MembershipChange` no longer names one server.
- `RaftNode` keeps a set of learners for the change in progress and a set caught
  up ahead.
- A transfer now also waits for a leader's own uncommitted configuration entry
  (item 9). Without a joint change this changes nothing: a leader's own
  uncommitted configuration entry means its own change is pending, which refused
  transfers already (ADR-0021).
- **Limits:**
  - one change at a time;
  - **a joint change cannot be abandoned.** Once C_old,new is appended, it commits
    only with a majority of C_new as well; while a majority of C_new is down or cut
    off, nothing commits, and every change and every transfer is refused (item 9),
    so no change can undo it. The dissertation offers no way back either; the
    catch-up just before C_old,new makes the window small. If a majority of C_new
    is lost for good after C_new is appended, the cluster has no majority at all,
    as after any configuration losing its majority;
  - a catch-up ahead lives as long as its leader's leadership, and a learner
    receives configuration entries like any server, so one that leaves it out,
    uncommitted, lets it stand until it learns the entry committed (ADR-0021
    item 5). Such a learner can even lead: standing on an uncommitted C_old,new
    that leaves it out, it can win both majorities, append C_new, and step down
    when C_new commits, as a leader outside C_new does;
  - a joint change finished by a later leader is observed as aborted by the leader
    that started it, as a single-server change whose entry outlives its leader is;
  - no laboratory control or script line for either input; the laboratory's view
    shows a joint membership's members as one set;
  - removed servers still disrupt unless shut down or protected (EXP-0025);
  - no automatic replacement, no client-side discovery.

## Validation

- **Membership values:** the joint majority, members, refusals of invalid joint
  memberships, and the allowed transitions.
- **Server, against scripted peers:** a joint change catches its new servers up
  together, waits on the slowest, is ready at once when it adds no server, commits
  C_old,new only with a majority of each half, and appends C_new at once; a
  candidate in a joint configuration needs both majorities, and loses with a
  majority of C_new alone; a leader that inherits C_old,new appends C_new, and
  refuses a change and a transfer before that for the joint configuration alone; a
  leader outside C_new stops counting itself and steps down when C_new commits;
  everything else is refused while joint, and every change and every transfer
  while a leader's own configuration entry is uncommitted, while an earlier
  term's still makes a change wait; a server only in C_old still stands;
  snapshots and truncations keep and restore joint configurations, and a
  follower adopts one from an installed snapshot; a server caught up ahead gets
  its first entries at once, is ready at once, has no deadline, survives an
  aborted addition, and is forgotten with the leadership.
- **Not tested, known from reading the code:** a learner caught up ahead can lead
  while a member of neither half. It stands on an uncommitted C_old,new that leaves
  it out, wins with both majorities, appends C_new, and steps down when C_new
  commits. It is safe (its votes come from majorities of both halves); no test
  builds it, the build audit's property harness saw it in 14 random development
  stories, all safe; the Limits name it.
- **Monitor:** hand-built traces for each new rule.
- **Every decision, across a cut:** one cluster schedule, in three
  configurations, where the leader's side holds all of C_new but no majority of C_old: it
  answers no lease read beyond its earlier lease and no ReadIndex read, and steps
  down under CheckQuorum.
- **A property test:** joint changes to four targets under six kinds of fault, in
  every configuration, the lease included, through both monitors.
- **Demos:** golden masters checked by hand.
- **Unchanged:** every earlier fixture and committed dataset.
- **A mutation probe and the pre-registered experiment.**

## Relationships

Extends [ADR-0021](0021-membership-changes.md) (single-server changes, the
catch-up, the vote lease) and touches [ADR-0024](0024-lease-reads.md) (the lease
counts a majority of each half) and [ADR-0019](0019-leadership-transfer.md)
(transfers wait for a joint configuration to end, and for the leader's own
configuration entry to commit). Sources: Ongaro 2014, §4.1–4.4
(pp. 33–46).

Later (2026-10-27): [ADR-0034](0034-message-sizes-and-chunked-snapshots.md) item 8 extends the slowest learner to
records: among the learners at the lowest match index, the fewest records any
has held of a snapshot sent in chunks.
