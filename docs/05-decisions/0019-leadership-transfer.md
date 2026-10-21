---
title: "ADR-0019 — Leadership transfer (v1.8)"
type: adr
status: accepted
created: 2026-10-21
updated: 2026-10-21
tags: [chronos]
---

# ADR-0019 — Leadership transfer (v1.8)

## Context

After v1.7 the owner chose four milestones, in order (2026-10-21): "lets do 1
through 4 in order". The first is leadership transfer.

When a leader must stop, for maintenance or because it is being removed, the
cluster waits for an election timeout before anyone notices. Ongaro's
dissertation, §3.10 (pp. 28–29), gives an extension that avoids the wait:
- "the prior leader sends its log entries to the target server, then the target
  server runs an election without waiting for an election timeout to elapse."
- The steps:
  1. "The prior leader stops accepting new client requests."
  2. "The prior leader fully updates the target server's log to match its own,
     using the normal log replication mechanism."
  3. "The prior leader sends a TimeoutNow request to the target server. This
     request has the same effect as the target server's election timer firing."
- "If leadership transfer does not complete after about an election timeout, the
  prior leader aborts the transfer and resumes accepting client requests."
- Safety needs no new argument: receiving TimeoutNow "is equivalent to the
  target server's clock jumping forwards quickly, which is safe."
- The dissertation adds: "we have not currently implemented or evaluated this
  leadership transfer approach." An experiment here is a measurement the source
  does not contain.

Two existing rules meet the transfer:
- **PreVote** ([ADR-0012](0012-prevote.md)): a voter refuses a pre-vote while it
  hears from a leader. During a transfer the old leader still sends heartbeats,
  so a target that began with a pre-vote would be refused.
- **§4.2.3:** a server that heard from a leader within the minimum election
  timeout ignores a real `RequestVote`. A transfer's election then needs a flag
  ("I have permission to disrupt the leader—it told me to!"). Chronos has no
  such rule on real votes; only pre-votes check for a leader.

## Decision

### The protocol

1. **A scenario asks a leader to transfer** by handing it an input,
   `TransferLeadership(target)`, the way it hands commands.
   - A node that does not lead, a leader already transferring, and a leader asked
     to transfer to itself reject it. A `TransferRejected(target, reason)`
     observation records the rejection, with the reason `NOT_LEADER`, `BUSY`, or
     `SELF`.
   - A target that is not a member is invalid input and throws, as a message
     from a non-member does.
   - Otherwise the leader observes `TransferStarted(term, target)`.
2. **While transferring, the leader stops accepting client operations** (step 1).
   - A `ClientRequest` is refused with a `ClientReply` whose hint is the target.
   - A `ClientQuery`, in either mode, is refused the same way.
   - A command handed as input is rejected (`CommandRejected`) with the target as
     its hint.
   - So its log does not grow while the target catches up. Queries already
     waiting go on as before (ADR-0018).
3. **The leader catches the target up with normal replication** (step 2). It
   sends the target an `AppendEntries` at once if the target is behind, and
   heartbeats continue as usual.
4. **`TimeoutNow(term)` is sent once** (step 3): as soon as the target's match
   index equals the leader's log length, at the start if it already does, or
   on the reply that shows it.
   - It is not sent again: a lost `TimeoutNow` costs the abort timeout, and an
     experiment can see that.
5. **The target starts an election at once:** a follower (or pre-candidate) in
   the message's term becomes a candidate in the next term, as if its election
   timer had fired.
   - **It skips PreVote,** because the other servers would refuse pre-votes
     while the old leader's heartbeats reach them. The election itself is an
     ordinary one: the target needs a majority of real votes.
   - A `TimeoutNow` from an earlier term is ignored.
   - Nothing else changes for voters. Since Chronos has no §4.2.3 rule on real
     votes, `RequestVote` needs no permission flag. If v1.10 adds that rule, it
     adds the flag with it.
6. **The transfer ends in one of three ways:**
   - The leader sees a higher term (usually the target's `RequestVote`) and
     steps down. The transfer is over; the target usually wins.
   - A `transfer` timer of the minimum election timeout fires first. The leader
     observes `TransferAborted(term, target)` and accepts client operations
     again. It stays leader in its term.
   - The leader crashes. A recovered node starts with no transfer.

   Stepping down cancels the timer, so it never fires on a non-leader.

### Checking it

7. **A monitor check: transfer discipline.** A node starts a transfer only
   while it is observed leading that term, and appends no entry from the start
   until its transfer ends (an abort, or any observation not leading that term).
8. **Who won is read from the trace.** One class in `consensus` (`Transfers`)
   computes each transfer's outcome, for the demo's summary and for the
   metrics alike:
   - **completed:** the first leader observed in any later term is the target,
     before any abort;
   - **aborted:** the leader observed `TransferAborted` first;
   - **failed:** neither, for example the leader crashed or another node won.

### The demo and the measurements

9. **A demo, `handover`,** where a leader must go down for maintenance. Five
   servers and a writer client on n6.
   - The writer is handed a write (`x=1`, `x=2`, …) every 10 ticks from t=40.
   - At t=120 (or the first tick after with a leader) the leader L faces
     maintenance, in one of three variants:
     - **`transfer`:** L is asked to transfer to the server after it (wrapping
       around).
     - **`crash`:** L is crashed at once, as without the extension.
     - **`lost-target`:** the server after L is crashed, and L is asked to
       transfer to it in the same tick. L does not know; it aborts after the
       timeout.
   - In `transfer` and `lost-target`, L is crashed one tick after it stops
     leading its term or observes the abort, whichever comes first. The abort
     timer bounds this wait, so no other deadline is needed.
   - Every crashed server recovers 80 ticks after the maintenance tick; the run
     ends 180 ticks after it. Each later tick moves with a late leader.
   - Expected without loss: `transfer` costs about two message latencies
     without an available leader (the target's vote round). `crash` costs an
     election timeout and an election. `lost-target` refuses clients for the
     abort timeout and then costs what `crash` does.

   It runs in the three variants and the four PreVote/CheckQuorum
   configurations (`handover-transfer`, `handover-crash-prevote`, and so on), on
   any cluster of at least three servers (ADR-0015, ADR-0017). From the
   command line it is `handover transfer|crash|lost-target`.
10. **Transfer metrics, as optional columns.** A plan line `metrics transfers`
    adds four columns, only then:
    - `transfers`: transfers started;
    - `transfers_completed` and `transfers_aborted` (item 8);
    - `transfer_ticks`: ticks from the start to the target leading, summed over
      completed transfers.

    With a third optional group, a plan keeps the set of groups it measures
    instead of one flag per group. Plan files do not change.
11. **The laboratory gains a transfer action.**
    - A script line `t=TICK transfer NODE TARGET` hands `NODE` the request.
    - A **Transfer here** button hands the current leader a transfer to the
      selected node.
    - A rejection shows in the event log like a rejected command.
12. **A pre-registered experiment (EXP-0023)** over the three variants,
    PreVote and CheckQuorum, and message loss.

## Alternatives

- **Send `TimeoutNow` on every reply that shows the target caught up.** More
  robust under loss, but a lost message would never be visible, and duplicates
  need care. etcd sends it once, when the target catches up.
- **Keep accepting client requests while catching up.** Under steady load the
  target chases a moving log and may never catch up; step 1 exists for this.
- **Serve `READ_INDEX` reads during a transfer.** Safe, and shorter waits for
  readers. But a `LOCAL` read served after the target has already won would be
  stale. Refusing every client operation keeps one rule.
- **A new transfer replaces one in progress** (etcd aborts the old one). A
  rejection is simpler to explain and keeps one transfer per leadership at a
  time; the caller can ask again after the abort.
- **Choose the target automatically** (the dissertation's second motive: a more
  suitable leader). Needs a notion of suitability this model does not have. The
  scenario names the target.
- **Let the target run PreVote first.** Its pre-votes would be refused while
  the old leader's heartbeats arrive, so every transfer under PreVote would
  abort.
- **Add the §4.2.3 rule and the permission flag now.** The rule belongs to
  membership changes (v1.10), where it stops removed servers from disrupting;
  adding it now would change every earlier dataset with real elections.

## Consequences

- `RaftMessage` gains `TimeoutNow`. `RaftNode` gains a transfer target, a
  sent flag, the `transfer` timer, and refusals while transferring.
- New types: `TransferLeadership` (input), `TransferStarted`,
  `TransferAborted`, and `TransferRejected` (observations), and `Transfers`.
- `Metric` gains a group of transfer metrics; plans gain `metrics transfers`.
  `REJECTED` now counts commands refused by a transferring leader too (no
  earlier scenario transfers, so no dataset changes).
- The laboratory gains a script action and a button.
- **Limits:** one transfer at a time; the target is given, not chosen; no
  §4.2.3 rule yet; refusals while transferring use the existing reply types,
  so a client cannot tell them from a non-leader's.

## Validation

- **Server:** a caught-up target gets `TimeoutNow` at once; a lagging one only
  after its reply; exactly one `TimeoutNow`; refusals with the target as hint
  for requests, queries, and commands; the abort and resumption; rejections
  for each reason; the timer cancelled on a step-down; a recovery forgets the
  transfer.
- **Target:** `TimeoutNow` starts an election directly, with and without
  PreVote; one from an earlier term is ignored.
- **Monitor:** hand-built traces with an append during a transfer, and a
  transfer by a non-leader, which it must catch.
- **Demo:** golden masters checked by hand for `transfer` and `lost-target`;
  all three variants over seeds and configurations; other cluster sizes.
- **Laboratory:** script round trip, replay parity, controller, and the
  window under Xvfb.
- **Unchanged:** every earlier fixture and committed dataset.
- **A mutation probe and the pre-registered experiment.**

## Relationships

Extends [ADR-0009](0009-replication-recovery-partitions.md) (replication and
inputs), [ADR-0012](0012-prevote.md) (which the target skips),
[ADR-0016](0016-client-retries-and-deduplication.md) and
[ADR-0018](0018-read-only-queries.md) (client refusals),
[ADR-0010](0010-swing-laboratory.md) (the laboratory), and
[ADR-0011](0011-experiment-runner.md) (metrics). Source: Ongaro 2014, §3.10
and §4.2.3.
