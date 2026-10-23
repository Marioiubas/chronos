---
title: "ADR-0026 — Membership controls in the laboratory (v1.15)"
type: adr
status: accepted
created: 2026-10-23
updated: 2026-10-23
tags: [chronos]
---

# ADR-0026 — Membership controls in the laboratory (v1.15)

## Context

The fourth of the six milestones the owner chose after v1.11 ("okay go ahead
1-6 in order"): membership controls in the laboratory, left over from v1.10.

Since v1.10 a scenario can hand a leader `AddServer(node)` or
`RemoveServer(node)` ([ADR-0021](0021-membership-changes.md)): one server at a
time, a learner caught up in rounds, spares built outside the initial
membership (`RaftCluster.withSpares`), and a removed server left running. The
`membership` demo and EXP-0025 exercise them. The laboratory cannot: it has no
spares, no control, and no script line for a change, and its inspector does
not show a server's membership. The status note lists it among what is not
claimed.

The laboratory's existing conventions
([ADR-0010](0010-swing-laboratory.md), [ADR-0019](0019-leadership-transfer.md)):
- every control is an action at the current tick, recorded in the script and
  replayed headlessly to the same view (parity);
- `transfer NODE TARGET` records the server the input was handed to, and the
  window hands it to the current leader;
- the header carries the setup (`nodes=`, `leasevote=on`, `clients=`, …), and
  a field left out means what it meant before.

## Decision

### Spares in the setup

1. **`LabSetup.spares`** (0 by default): servers after the members, numbered
   n{nodes+1} to n{nodes+spares}, built with an empty membership and log as in
   `RaftCluster.withSpares`; clients come after them. The header and the
   command line take `spares=N`. A script without it means what it meant
   before, and every script, fixture, and dataset is unchanged.

### Two actions

2. **`add NODE SERVER`** and **`remove NODE SERVER`** (`LabAction.AddServer`,
   `LabAction.RemoveServer`): hand `AddServer(SERVER)` or
   `RemoveServer(SERVER)` to NODE at the action's tick. Like `transfer`, the
   line records the server the input was handed to, so a replay hands the same
   input to the same server whatever happens; a server that does not lead
   refuses it visibly (`MembershipChangeRejected`, ADR-0021). The session
   refuses, before recording, a client as either node and an unknown node.

### The window

3. **Two controls** beside Transfer here: **Add to cluster**, enabled when a
   single server outside the leader's membership is selected, and **Remove
   from cluster**, enabled when a single member is selected. Both hand the
   change to the current leader; with no leader a message says so, as for a
   transfer.
4. **What the window shows:** the inspector's **members** row lists the
   selected server's own membership (the latest configuration in its log,
   committed or not); the canvas draws a server outside the leader's
   membership (or the committed one when no server leads) with a dashed
   outline, and the legend says so.
5. **The read model:** `NodeView` gains the server's membership, and
   `ClusterView` the membership the canvas compares against; the old
   constructors stay.

### The experiment

6. **EXP-0030, pre-registered:** a lab script recorded by hand, with a spare
   added and a member removed, run as a `script:` scenario over held-out
   seeds with and without loss and with and without the vote lease, measuring
   `metrics membership`. The question it answers: how often does a change
   recorded in one run still apply when the script is replayed with other
   seeds, where the recorded recipient may no longer lead?

## Alternatives

- **Hand the change to whoever leads at replay time** (`add SERVER`). More
  robust across seeds, but a script would no longer say what was done, and a
  tick with no leader would need a rule of its own. Recording the recipient
  keeps scripts literal, as `transfer` does; the experiment measures the cost.
- **Spares as a count of members to leave out of the bootstrap** (the last N
  of `nodes=`). Same servers, but it changes what `nodes=` means.
- **Drag-and-drop into the ring.** Pleasant, harder to drive from the
  walkthrough and from tests than two buttons.
- **A dialog asking which server to add.** The selection already names it.

## Consequences

- `visualization`: `LabSetup.spares`, the two actions, script lines and the
  header field, `NodeView`'s membership and `ClusterView`'s.
- `ui`: two buttons, the inspector's members row, the dashed outline and its
  legend entry; the controller's `canAddSelected`, `canRemoveSelected`, and
  their actions.
- `app`: `spares=N` for `lab`; the walkthrough takes it.
- **Limits:** one change at a time, as in ADR-0021; spares exist from the
  start, so a server cannot be created in the window; a removed server stays
  in the ring, drawn as outside the membership.

## Validation

- Script round trips and replays with both lines; a header without `spares=`
  unchanged; refusals before recording.
- Controller and panel tests: which control is enabled for a member, a spare,
  a removed server, a client, and with no leader; the inspector's row and the
  canvas's outline.
- A lab script with a spare added and a member removed as a packaged run in
  `verify`.
- The window walkthrough with `spares=1` under Xvfb, with parity.
- A mutation probe and the pre-registered experiment.

## Relationships

Extends [ADR-0021](0021-membership-changes.md) (membership changes, spares)
and [ADR-0010](0010-swing-laboratory.md) (the laboratory), following
[ADR-0019](0019-leadership-transfer.md)'s `transfer` line.
