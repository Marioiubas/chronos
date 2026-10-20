---
title: "Current UML class diagram"
type: reference
status: implemented
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Current UML class diagram

All types below exist in source as of v0.2. `ScheduledEvent`, `Node`, and `Context`
are private. Consensus and UI classes are intentionally absent.

## Scheduler core (v0.1)

```mermaid
classDiagram
    class SimTime {
        <<record>>
        +long ticks
        +plus(long) SimTime
        +compareTo(SimTime) int
    }
    class SimulationClock {
        <<interface>>
        +now() SimTime
    }
    class SimulationAction {
        <<interface>>
        +execute(SimulationClock) void
    }
    class DeterministicScheduler {
        -PriorityQueue events
        -SimTime now
        -long nextSequence
        -boolean advancing
        -boolean failed
        +scheduleAt(SimTime, SimulationAction) void
        +step() boolean
        +runUntilIdle(long) long
        +pendingEvents() int
        +failed() boolean
    }
    class ScheduledEvent {
        <<private record>>
        SimTime time
        long sequence
        SimulationAction action
    }
    SimulationClock <|.. DeterministicScheduler
    DeterministicScheduler *-- ScheduledEvent
    ScheduledEvent --> SimTime
    ScheduledEvent --> SimulationAction
    SimulationAction ..> SimulationClock
```

## Virtual network (v0.2)

```mermaid
classDiagram
    class NodeId {
        <<record>>
        +int number
    }
    class MessageBody {
        <<interface>>
    }
    class Message {
        <<record>>
        +long id
        +NodeId source
        +NodeId destination
        +SimTime sentAt
        +MessageBody body
    }
    class Link {
        <<record>>
        +NodeId from
        +NodeId to
        +long latencyTicks
    }
    class Topology {
        <<final>>
        +of(Collection, Collection) Topology
        +fullMesh(int, long) Topology
        +nodes() List
        +neighbors(NodeId) List
        +latency(NodeId, NodeId) OptionalLong
    }
    class NodeBehavior {
        <<interface>>
        +onStart(NodeContext) void
        +onMessage(NodeContext, Message) void
    }
    class NodeContext {
        <<interface>>
        +self() NodeId
        +now() SimTime
        +neighbors() List
        +send(NodeId, MessageBody) void
    }
    class SimulatedNetwork {
        -DeterministicScheduler scheduler
        -List trace
        -NodeId activeNode
        +start() void
        +runUntilIdle(long) long
        +trace() List
    }
    class TraceEvent {
        <<sealed interface>>
        +time() SimTime
        +message() Message
    }
    class NetworkConditions {
        <<record>>
        +long seed
        +long maxJitterTicks
        +int lossPerMille
        +isFixed() boolean
    }
    class SplitMix64 {
        -long state
        -long draws
        +stream(long, long...) SplitMix64
        +nextLong() long
        +nextLong(long) long
    }
    class DropReason {
        <<enum>>
        NO_LINK
        LOST
    }
    class TraceFormat {
        +line(TraceEvent) String
    }
    class FloodScenario {
        +topology() Topology
        +render() List
    }
    Message --> MessageBody
    Message --> NodeId
    Topology o-- Link
    SimulatedNetwork *-- DeterministicScheduler
    SimulatedNetwork --> Topology
    SimulatedNetwork o-- NodeBehavior : one per node
    SimulatedNetwork ..> NodeContext : private Context per node
    SimulatedNetwork *-- TraceEvent
    NodeBehavior ..> NodeContext
    NodeBehavior ..> Message
    TraceEvent --> Message
    TraceEvent ..> DropReason : Dropped
    SimulatedNetwork --> NetworkConditions
    SimulatedNetwork *-- SplitMix64 : one per link
    TraceFormat ..> TraceEvent
    FloodScenario ..> SimulatedNetwork
    FloodScenario ..> TraceFormat
```

`TraceEvent` contains the sealed `MessageEvent` group (`Sent`, `Delivered`,
`Dropped`) plus `TimerFired`, `Observed`, and `Crashed` (v0.3). `FloodScenario`
contains the private `FloodOnce` behavior and the `Rumor` body. `NodeContext` also
offers `startTimer`, `cancelTimer`, `draw`, and `observe` since v0.3.

## Raft elections (v0.3)

```mermaid
classDiagram
    class NodeBehavior {
        <<interface>>
    }
    class RaftNode {
        -RaftConfig config
        -List members
        -long currentTerm
        -NodeId votedFor
        -List log
        -Role role
        -TreeSet votesReceived
        -NodeId leader
        +state() RaftState
        +onStart(NodeContext) void
        +onMessage(NodeContext, Message) void
        +onTimer(NodeContext, String) void
    }
    class Role {
        <<enum>>
        FOLLOWER
        CANDIDATE
        LEADER
    }
    class RaftMessage {
        <<sealed interface>>
        +term() long
    }
    class RaftState {
        <<record>>
        +long term
        +Role role
        +NodeId votedFor
        +NodeId leader
    }
    class LogPosition {
        <<record>>
        +isAtLeastAsUpToDateAs(LogPosition) boolean
    }
    class RaftInvariants {
        +violations(List, int) List
        +leaders(List) TreeMap
    }
    NodeBehavior <|.. RaftNode
    RaftNode --> Role
    RaftNode ..> RaftMessage : sends and switches over
    RaftNode ..> RaftState : observes
    RaftNode ..> LogPosition
    RaftInvariants ..> RaftState : checks
```

`RaftMessage` permits `RequestVote`, `VoteReply`, `AppendEntries`, and `AppendReply`
and extends the open `MessageBody`.

[Domain model](../02-architecture/domain-model.md) ·
[OOP mapping](../03-java-oop/design-decisions.md)
