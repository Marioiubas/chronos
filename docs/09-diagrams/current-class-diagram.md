---
title: "Current UML class diagram"
type: reference
status: implemented
created: 2026-10-17
updated: 2026-11-04
tags: [chronos]
---

# Current UML class diagram

All types below exist in source (v1.0), each section from the version that added
it. `ScheduledEvent`, `Node`, and `Context` are private. Only the main members are
shown.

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
`Dropped`), `TimerFired`, `Observed`, and `Input`, plus the sealed `FaultEvent` group
(`Crashed`, `Recovered`, `Partitioned`, `Healed`; v0.4). `FloodScenario`
contains the private `FloodOnce` behavior and the `Rumor` body. `NodeContext` also
offers `startTimer`, `cancelTimer`, `draw`, and `observe` since v0.3. `SimulatedNetwork`
also offers `scheduleRecover`, `schedulePartition`, `scheduleHeal`, and `scheduleInput`
since v0.4, and `NodeBehavior` gained `onRecover` and `onInput`.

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
        -TreeSet heardSinceCheck
        +state() RaftState
        +onStart(NodeContext) void
        +onMessage(NodeContext, Message) void
        +onTimer(NodeContext, String) void
    }
    class Role {
        <<enum>>
        FOLLOWER
        PRE_CANDIDATE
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
(plus `PreVote` and `PreVoteReply` since v1.1) and extends the open `MessageBody`.
`PRE_CANDIDATE` (v1.1) exists only when `RaftConfig.preVote()` is on.

`RaftConfig` is a record of three timing values and two flags:
- `preVote` ([ADR-0012](../05-decisions/0012-prevote.md));
- `checkQuorum` ([ADR-0013](../05-decisions/0013-checkquorum.md)), with which a
  leader keeps `heardSinceCheck` and a third timer, `quorum`, next to `election`
  and `heartbeat`.

## Replication, recovery, and the cluster facade (v0.4)

```mermaid
classDiagram
    class RaftNode {
        -long currentTerm
        -NodeId votedFor
        -List~LogEntry~ log
        -long commitIndex
        -long lastApplied
        -List~String~ stateMachine
        -TreeMap nextIndex
        -TreeMap matchIndex
        +log() List
        +commitIndex() long
        +appliedCommands() List
        +onRecover(NodeContext) void
        +onInput(NodeContext, MessageBody) void
    }
    class RaftCluster {
        -SimulatedNetwork network
        -TreeMap~NodeId,RaftNode~ nodes
        +network() SimulatedNetwork
        +node(NodeId) RaftNode
        +currentLeader() Optional
        +currentLeaderAmong(Collection) Optional
        +logs() TreeMap
        +violations() List
    }
    class RaftInvariants {
        +violations(List, int) List
        +logViolations(Map, List) List
        +leaders(List) TreeMap
    }
    class ClientCommand {
        <<record>>
        +String command
    }
    class EntryAppended {
        <<record>>
    }
    class EntryApplied {
        <<record>>
    }
    class CommandRejected {
        <<record>>
    }
    class RaftReport
    class ReplicationScenario
    class PartitionScenario
    class StaleLeaderScenario
    RaftCluster *-- RaftNode : one per member
    RaftCluster *-- SimulatedNetwork
    RaftCluster ..> RaftInvariants
    RaftNode ..> ClientCommand : onInput
    RaftNode ..> EntryAppended : observes
    RaftNode ..> EntryApplied : observes
    RaftNode ..> CommandRejected : observes
    RaftInvariants ..> EntryApplied : checks
    ReplicationScenario ..> RaftCluster
    PartitionScenario ..> RaftCluster
    StaleLeaderScenario ..> PartitionScenario : runToFirstLeader, send
    StaleLeaderScenario ..> RaftCluster
    RaftReport ..> RaftCluster
```

`ClientCommand` implements `MessageBody` (it arrives as scenario input, not as a
message between nodes). The three observation records implement `Observation`.
`PartitionScenario.Placement` is an enum with `label()` and `parse()`.
`StaleLeaderScenario` (v1.2) reuses `PartitionScenario`'s wait for the first
leader, which returns a `Start` record. All four Raft scenarios share
`RaftReport` for the per-node and summary lines.

## Laboratory (v0.5)

```mermaid
classDiagram
    class LabSession {
        -LabSetup setup
        -RaftCluster cluster
        -List~LabAction~ actions
        +replay(LabScript)$ LabSession
        +rewoundTo(SimTime) LabSession
        +advance(long) void
        +crash(NodeId) void
        +recover(NodeId) void
        +partition(Collection) void
        +heal() void
        +command(NodeId, String) void
        +script() LabScript
        +view() ClusterView
    }
    class LabAction {
        <<sealed interface>>
        +at() SimTime
        +line() String
    }
    class LabScript {
        <<record>>
        +format() String
        +parse(String)$ LabScript
    }
    class ClusterView {
        <<record>>
        +of(RaftCluster)$ ClusterView
        +node(NodeId) NodeView
    }
    class NodeView {
        <<record>>
        Status status
    }
    class LabController {
        -LabSession session
        -TreeSet selection
        +select(NodeId, boolean) void
        +crashSelected() void
        +canHeal() boolean
        +rewind(long) void
    }
    class LabPanel {
        -JPanel root
        -Timer timer
        +component() JComponent
        +snapshot(int, int) BufferedImage
    }
    class ClusterCanvas {
        -JComponent component
        +nodeAt(int, int) Optional
    }
    LabSession *-- RaftCluster
    LabSession ..> LabAction : records
    LabScript o-- LabAction
    LabSession ..> ClusterView : builds
    ClusterView o-- NodeView
    LabController --> LabSession
    LabPanel --> LabController
    LabPanel *-- ClusterCanvas
    LabPanel *-- Inspector
    LabWindow ..> LabPanel
    LabCommands ..> LabSession
    LabCommands ..> LabPanel : render
```

`LabAction` permits `Crash`, `Recover`, `Partition`, `Heal`, and `Command`.
`LabSession`, `LabScript`, `ClusterView`, and the view records live in
`visualization`. `LabController`, `LabPanel`, `ClusterCanvas`, `Inspector`, and
`LabWindow` live in `ui`, and `LabCommands` in `app`. The `ui` classes own their
Swing components; none extends one.

## Experiments and charts (v1.0)

```mermaid
classDiagram
    class Scenario {
        <<interface>>
        +name() String
        +shape() ClusterShape
        +minimumNodes() int
        +run(NetworkConditions, ClusterShape) ScenarioRun
    }
    class ScenarioRun {
        <<record>>
        +RaftCluster cluster
        +long events
    }
    class ExperimentPlan {
        <<record>>
        +runs() List~RunSpec~
        +format() String
        +parse(String)$ ExperimentPlan
    }
    class Metric {
        <<enum>>
        EVENTS
        FIRST_LEADER_TICK
        ACCEPTED_NOT_APPLIED
        ...
        +column() String
    }
    class RunMetrics {
        <<record>>
        +of(ScenarioRun)$ RunMetrics
        +get(Metric) OptionalLong
    }
    class ExperimentRunner {
        -TreeMap~String,Scenario~ catalog
        +run(ExperimentPlan) ResultTable
        +summarize(ExperimentPlan, ResultTable)$ ResultTable
    }
    class ResultTable {
        <<record>>
        +toCsv() String
        +summary(List, List) ResultTable
    }
    class ChartData {
        <<record>>
    }
    class BarChart {
        +render() BufferedImage
    }
    class ScenarioCatalog {
        +demos()$ List~Scenario~
        +runnerFor(ExperimentPlan, Path)$ ExperimentRunner
    }
    class Named {
        <<record>>
    }
    class ExperimentCommands
    class Provenance {
        <<record>>
        +current()$ Provenance
        +line(String, int) String
    }
    Scenario <|.. Named
    Scenario ..> ScenarioRun
    ExperimentRunner o-- Scenario
    ExperimentRunner ..> ExperimentPlan
    ExperimentRunner ..> RunMetrics
    ExperimentRunner ..> ResultTable
    RunMetrics --> Metric
    ScenarioCatalog ..> Named : builds
    ScenarioCatalog ..> ExperimentRunner
    ExperimentCommands ..> ScenarioCatalog
    ExperimentCommands ..> ChartData : from the summary
    ExperimentCommands ..> BarChart
    ExperimentCommands ..> Provenance
    BarChart --> ChartData
```

`Scenario`, `ScenarioRun`, `ExperimentPlan` (with `Variation` and `RunSpec`),
`Metric`, `RunMetrics`, `ExperimentRunner`, and `ResultTable` live in
`experiment`. `ChartData` (with `Bar`) and `BarChart` live in `chart`, which
knows no other chronos type. `ScenarioCatalog`, its `Named` record,
`ExperimentCommands`, and `Provenance` live in `app`. The interface is declared
where it is consumed, and `app` implements it, so `experiment` never depends on
`app`. (`shape()`, `minimumNodes()`, and the shape parameter of `run` came with
v1.4.)

## Timelines and line charts (v1.3)

```mermaid
classDiagram
    class Timeline {
        -long end
        -EnumMap~Series,long[]~ samples
        -EnumMap~TimeMetric,OptionalLong~ metrics
        +of(ScenarioRun)$ Timeline
        +of(List, Collection, long)$ Timeline
        +value(Series, long) long
        +metric(TimeMetric) OptionalLong
    }
    class Series {
        <<enum>>
        AVAILABLE
        LEADERS
        TERM
        APPLIED_SPREAD
    }
    class TimeMetric {
        <<enum>>
        UNAVAILABLE_TICKS
        STALE_TICKS
        SETTLED_TICK
    }
    class Results {
        <<record>>
        +ResultTable runs
        +ResultTable timelines
        +ResultTable series
    }
    class ExperimentRunner {
        +execute(ExperimentPlan) Results
    }
    class LineData {
        <<record>>
    }
    class LineChart {
        +render() BufferedImage
    }
    Timeline --> Series
    Timeline --> TimeMetric
    ExperimentRunner ..> Timeline : one per run
    ExperimentRunner ..> Results
    ExperimentCommands ..> LineData : from the series table
    ExperimentCommands ..> LineChart
    LineChart --> LineData
```

`Timeline` keeps a private, mutable `NodeState` per node while it replays a
finished run's trace. Callers see only `value` and `metric`. `ExperimentPlan`
gains an optional list of `Series` (`series` lines). `LineData` (with `Line`
and `Point`) and `LineChart` live in `chart` under the same rules as the bar
chart ([ADR-0014](../05-decisions/0014-time-series-metrics.md)).

## Clusters in plans (v1.4)

```mermaid
classDiagram
    class ClusterShape {
        <<record>>
        +int nodes
        +long timeoutMin
        +long timeoutMax
        +long heartbeat
        +OptionalLong latency
        +of(int, RaftConfig)$ ClusterShape
        +withLatency(long) ClusterShape
        +latencyOr(long) long
        +applyTo(RaftConfig) RaftConfig
        +columns() List~String~
        +cells() List~String~
        +format() String
        +tag() String
        +parse(String)$ ClusterShape
    }
    class ExperimentPlan {
        <<record>>
        +List~ClusterShape~ clusters
        +runs() List~RunSpec~
        +clusterColumns() List~String~
    }
    class RunSpec {
        <<record>>
        +Optional~ClusterShape~ cluster
    }
    class ExperimentRunner {
        +requireRunnable(ExperimentPlan)
        +runColumns(ExperimentPlan)$ List~String~
        +groupColumns(ExperimentPlan)$ List~String~
        +summarizeTimelines(ExperimentPlan, ResultTable)$ ResultTable
    }
    class ResultTable {
        <<record>>
        +rowsWhere(Map) ResultTable
    }
    class Named {
        <<record>>
        +ClusterShape shape
        +int minimumNodes
    }
    ExperimentPlan --> ClusterShape
    ExperimentPlan ..> RunSpec
    RunSpec --> ClusterShape
    ExperimentRunner ..> ClusterShape : checks minimumNodes
    Named --> ClusterShape : own cluster
    ClusterShape ..> RaftConfig : validates, applies timing
```

A run without a plan cluster uses its scenario's `shape()`. `ClusterShape`
lives in `experiment`; `Named` (in `app`) holds each demo's own cluster
(`DEMO_SHAPE`: five nodes, 20–40, 8) or a script's header cluster
([ADR-0015](../05-decisions/0015-cluster-shapes-in-plans.md)). Since v1.6 a
shape may carry a link latency (`latency`, `latencyOr`); the plan's
`clusterColumns()` and the shape's `columns()` decide the identity columns
([ADR-0017](../05-decisions/0017-latency-in-cluster-lines.md)).

## Read-only queries (v1.7)

```mermaid
classDiagram
    class RaftClient {
        +ReadMode readMode
        +operations() List~String~
        +commands() List~String~
        +onInput(NodeContext, MessageBody)
    }
    class ReadMode {
        <<enumeration>>
        LOCAL
        READ_INDEX
    }
    class ClientQuery {
        <<record>>
        +long sequence
        +String key
        +ReadMode mode
    }
    class QueryReply {
        <<record>>
        +boolean answered
        +String value
        +long index
        +NodeId leaderHint
    }
    class QueryAnswered {
        <<record>>
        +String key
        +String value
        +long index
        +long invokedAt
    }
    class Reads {
        +of(List~TraceEvent~)$ List~Outcome~
        +accept(TraceEvent) Optional~Outcome~
    }
    class RaftNode {
        -List~PendingRead~ awaitingCommit
        -List~PendingRead~ awaitingConfirmation
        -long probeRound
    }
    RaftClient ..> ClientQuery : sends
    RaftNode ..> QueryReply : answers
    RaftClient ..> QueryAnswered : observes
    Reads ..> QueryAnswered : judges
    RaftInvariants ..> Reads
    RunMetrics ..> Reads
```

`AppendEntries` and `AppendReply` carry the `probe` round; `KeyValue` reads the
applied commands as a key-value store
([ADR-0018](../05-decisions/0018-read-only-queries.md)).

## Clients on the network (v1.5)

```mermaid
classDiagram
    class NodeBehavior {
        <<interface>>
        +onStart(NodeContext)
        +onMessage(NodeContext, Message)
        +onTimer(NodeContext, String)
    }
    class RaftNode {
        -TreeMap~NodeId,TreeSet~ sessions
        +appliedIndex() long
    }
    class RaftClient {
        -List~NodeId~ servers
        -List~String~ commands
        -Mode mode
        +commands() List~String~
    }
    class Mode {
        <<enum>>
        AT_MOST_ONCE
        AT_LEAST_ONCE
        EXACTLY_ONCE
    }
    class RaftCluster {
        +withClients(Topology, RaftConfig, NetworkConditions, Map)$ RaftCluster
        +clients() TreeMap~NodeId,RaftClient~
    }
    class LogEntry {
        <<record>>
        +long term
        +String command
        +RequestId request
    }
    class RequestId {
        <<record>>
        +NodeId client
        +long sequence
    }
    class ClientRequest {
        <<record>>
    }
    class ClientReply {
        <<record>>
    }
    class EntryApplied {
        <<record>>
        +RequestId request
        +boolean duplicate
    }
    NodeBehavior <|.. RaftNode
    NodeBehavior <|.. RaftClient
    RaftClient --> Mode
    RaftCluster o-- RaftNode : members
    RaftCluster o-- RaftClient : clients
    LogEntry --> RequestId
    EntryApplied --> RequestId
    RaftClient ..> ClientRequest : sends
    RaftNode ..> ClientReply : sends
```

`ClientRequest` and `ClientReply` are `MessageBody` records without a term, so
they are not `RaftMessage`s. `CommandCompleted` and `CommandAbandoned` are the
client's observations. `ClientScenario` (in `app`) builds the `client` demo;
`Metric` gains a `CLIENTS` group, reported only with `metrics clients`
([ADR-0016](../05-decisions/0016-client-retries-and-deduplication.md)).

[Domain model](../02-architecture/domain-model.md) ·
[OOP mapping](../03-java-oop/design-decisions.md)

## Leadership transfer (v1.8)

```mermaid
classDiagram
    class TransferLeadership {
        <<record>>
        +NodeId target
    }
    class TimeoutNow {
        <<record>>
        +long term
    }
    class TransferStarted {
        <<record>>
        +long term
        +NodeId target
    }
    class TransferAborted {
        <<record>>
        +long term
        +NodeId target
    }
    class TransferRejected {
        <<record>>
        +NodeId target
        +Reason reason
    }
    class Transfers {
        +of(List~TraceEvent~)$ List~Outcome~
    }
    class RaftNode {
        -NodeId transferTarget
        -boolean timeoutNowSent
        -acceptsClients() boolean
        -hint() NodeId
    }
    class HandoverScenario {
        +render(Variant, RaftConfig, NetworkConditions)$ List~String~
    }
    RaftNode ..> TransferLeadership : takes as input
    RaftNode ..> TimeoutNow : sends
    RaftNode ..> TransferStarted : observes
    Transfers ..> TransferStarted : decides
    RunMetrics ..> Transfers
    HandoverScenario ..> Transfers
    RaftInvariants ..> TransferStarted : checks discipline
```

`TimeoutNow` is one of the sealed `RaftMessage` records; `ExperimentPlan` keeps a
set of optional `Metric.Group`s; `LabAction.Transfer` is the lab's new action
([ADR-0019](../05-decisions/0019-leadership-transfer.md)).

## Snapshots and log compaction (v1.9)

```mermaid
classDiagram
    class Snapshot {
        <<record>>
        +long index
        +long term
        +SortedMap values
        +SortedMap sessions
        +long executed
        +of(...)$ Snapshot
    }
    class InstallSnapshot {
        <<record>>
        +long term
        +Snapshot snapshot
    }
    class SnapshotTaken {
        <<record>>
        +long index
        +long term
    }
    class SnapshotInstalled {
        <<record>>
        +long index
        +long term
    }
    class SnapshotRestored {
        <<record>>
        +long index
        +long term
    }
    class RaftNode {
        -Snapshot snapshot
        -List~LogEntry~ log
        -TreeMap values
        +snapshotIndex() long
        +lastIndex() long
        +executedCount() long
        -compactIfDue(NodeContext)
    }
    class RaftConfig {
        <<record>>
        +int snapshotThreshold
    }
    class ClusterShape {
        <<record>>
        +OptionalInt snapshot
    }
    class CatchUpScenario {
        +render(RaftConfig, NetworkConditions)$ List~String~
    }
    RaftNode o-- Snapshot : durable
    RaftNode ..> InstallSnapshot : sends
    InstallSnapshot *-- Snapshot
    RaftNode ..> SnapshotTaken : observes
    RaftInvariants ..> SnapshotInstalled : checks
    RaftCluster ..> RaftNode : snapshotIndexes()
    ClusterShape ..> RaftConfig : applyTo
    CatchUpScenario ..> RaftCluster
```

`InstallSnapshot` is one of the sealed `RaftMessage` records; the log holds
only the entries after the snapshot, at absolute indexes
([ADR-0020](../05-decisions/0020-snapshots-and-log-compaction.md)).

## Membership changes (v1.10)

```mermaid
classDiagram
    class Membership {
        <<record>>
        +SortedSet members
        +EMPTY$ Membership
        +isMajority(Collection) boolean
        +with(NodeId) Membership
        +without(NodeId) Membership
        +differsByOne(Membership) boolean
    }
    class MembershipChange {
        <<sealed interface>>
        +server() NodeId
        +changes(Membership) boolean
        +applyTo(Membership) Membership
    }
    class AddServer {
        <<record>>
    }
    class RemoveServer {
        <<record>>
    }
    class LogEntry {
        <<record>>
        +Membership membership
        +configuration(long, Membership)$ LogEntry
    }
    class RaftNode {
        -Membership bootstrap
        -Membership membership
        -long membershipIndex
        -MembershipChangeStarted pendingChange
        -NodeId learner
        +membership() Membership
        -stands(NodeContext) boolean
        -catchUp(NodeContext, boolean)
        -appendConfigurationIfReady(NodeContext) boolean
    }
    class RaftConfig {
        <<record>>
        +boolean voteLease
    }
    class RaftCluster {
        +withSpares(...)$ RaftCluster
        +bootstrap() Membership
        +committedMembership() Membership
    }
    class MembershipScenario {
        +render(Variant, RaftConfig, NetworkConditions)$ List~String~
    }
    MembershipChange <|.. AddServer
    MembershipChange <|.. RemoveServer
    LogEntry o-- Membership : configuration entry
    RaftNode ..> MembershipChange : input
    RaftNode o-- Membership : latest, derived
    RaftNode ..> MembershipAdopted : observes
    RaftInvariants ..> MembershipAdopted : checks
    RaftCluster ..> RaftInvariants : committedMembership
    MembershipScenario ..> RaftCluster
```

A server's membership is derived from its log, snapshot, and bootstrap; every
majority counts members only. The observations `MembershipChangeStarted`,
`MembershipChangeCommitted`, `MembershipChangeAborted`, and
`MembershipChangeRejected` record each change
([ADR-0021](../05-decisions/0021-membership-changes.md)).

## Client features (v1.11)

```mermaid
classDiagram
    class ClientPolicy {
        <<record>>
        +Mode mode
        +ReadMode readMode
        +NodeId home
        +int window
        +long start
        +long timeout
        +of(Mode, long, long)$ ClientPolicy
        +withWindow(int) ClientPolicy
        +readingAt(NodeId) ClientPolicy
    }
    class RaftClient {
        -TreeMap~Integer,Outstanding~ slots
        -TreeSet~Long~ unanswered
        +policy() ClientPolicy
        +outcome(int) Outcome
        +answer(int) Optional~QueryAnswered~
        +requireNew(String)
    }
    class Outstanding {
        -int operation
        -int slot
        -long sequence
        -NodeId target
    }
    class RequestId {
        <<record>>
        +NodeId client
        +long sequence
        +long floor
        +identity() RequestId
    }
    class Sessions {
        -TreeMap executed
        -TreeMap floors
        +execute(RequestId) boolean
        +load(Snapshot)
        +largest() int
    }
    class ReadIndex {
        <<record>>
        +long term
        +RequestId read
    }
    class ReadIndexReply {
        <<record>>
        +long term
        +RequestId read
        +boolean granted
        +long readIndex
    }
    class RaftNode {
        -Sessions sessions
        -List~FollowerRead~ readQueue
        -List~FollowerRead~ readBatch
        -RequestId readRequest
        -List~FollowerRead~ readsToApply
    }
    class ClientView {
        <<record>>
        +NodeId id
        +ReadMode reads
        +NodeId home
        +int window
        +List~Operation~ operations
    }
    RaftClient --> ClientPolicy
    RaftClient *-- Outstanding : one per slot
    RaftNode *-- Sessions
    Sessions ..> RequestId : executes
    RaftNode ..> ReadIndex : follower sends
    RaftNode ..> ReadIndexReply : leader answers
    ClusterView o-- ClientView : clients
    LabSetup ..> ClientPolicy : policy(i)
```

`ReadMode` gains `FOLLOWER`; `ClientRequest` carries the floor; a `Snapshot`
keeps each session's floor. `PipelineScenario` and `ReadersScenario` build the
`pipeline` and `readers` demos, and `Metric` gains the `SESSIONS` and `LOAD`
groups ([ADR-0022](../05-decisions/0022-client-features.md)).

## Session expiry (v1.12)

```mermaid
classDiagram
    class Sessions {
        -TreeMap~NodeId,Numbers~ implicit
        -TreeMap~Long,Registered~ registered
        +execute(RequestId, long) Verdict
        +open(long, NodeId, long)
        +expire(long, long) SortedMap~Long,NodeId~
        +registered() SortedMap~Long,RegisteredSession~
        +live() int
    }
    class Verdict {
        <<enumeration>>
        RUNS
        DUPLICATE
        EXPIRED
    }
    class Numbers {
        -TreeSet~Long~ executed
        -long floor
        +execute(RequestId) boolean
    }
    class Registered {
        -NodeId client
        -long lastActive
    }
    class RegisteredSession {
        <<record>>
        +NodeId client
        +SortedSet~Long~ executed
        +long floor
        +long lastActive
    }
    class SessionPolicy {
        <<record>>
        +long keepAlive
        +AfterExpiry afterExpiry
    }
    class RegisterClient {
        <<record>>
        +long sequence
    }
    class RegisterReply {
        <<record>>
        +long sequence
        +long session
        +NodeId leaderHint
        +registered() boolean
    }
    class SessionExpired {
        <<record>>
        +long index
        +NodeId client
        +long session
    }
    Sessions *-- Numbers : implicit, by client
    Sessions *-- Registered : by registration index
    Registered *-- Numbers
    Sessions ..> Verdict
    Snapshot o-- RegisteredSession : registered
    ClientPolicy --> SessionPolicy : session, or none
    RaftClient ..> RegisterClient : registers
    RaftNode ..> RegisterReply : leader answers
    RaftNode ..> SessionExpired : observes
    RaftClient ..> SessionOpened : observes
    RaftClient ..> SessionLost : observes
```

`RequestId` and `ClientRequest` gain a session; `LogEntry` and `EntryApplied` a
time (and `EntryApplied` an expired flag); `ClientReply` an expired flag;
`RaftConfig` and `ClusterShape` a session timeout. `SessionsScenario` builds the
`sessions` demo, and `Metric` gains the `EXPIRY` group
([ADR-0023](../05-decisions/0023-session-expiry.md)).

## Clocks and lease reads (v1.13)

```mermaid
classDiagram
    class SimulatedNetwork {
        -TreeMap~NodeId,NodeClock~ clocks
        -TreeMap~NodeId,TreeMap~String,PendingTimer~~ timers
        +scheduleClockRate(SimTime, NodeId, int)
        +clockReading(NodeId) SimTime
        +clockRate(NodeId) int
    }
    class NodeClock {
        -long anchorTick
        -long anchorReading
        -int rate
        ~reading(long) long
        ~tickAt(long, long) long
        ~setRate(long, int)
    }
    class PendingTimer {
        <<record>>
        +long generation
        +long due
    }
    class ClockChanged {
        <<record>>
        +SimTime time
        +NodeId node
        +int rate
    }
    class RaftNode {
        -TreeMap~Long,Long~ roundStarts
        -TreeMap~NodeId,Long~ echoedRounds
        -long leaseEnd
        -boolean leaseGivenUp
        +leaseEnd() long
    }
    class RaftConfig {
        <<record>>
        +int leaseBound
        +leaseTicks() long
        +withLeaseBound(int) RaftConfig
    }
    class ReadMode {
        <<enumeration>>
        LOCAL
        READ_INDEX
        FOLLOWER
        LEASE
    }
    SimulatedNetwork *-- NodeClock : one per node
    SimulatedNetwork *-- PendingTimer : per node and name
    SimulatedNetwork ..> ClockChanged : traces the fault
    ClockChanged ..|> FaultEvent
    RaftNode --> RaftConfig : lease bound
    RaftNode ..> ReadMode : serves LEASE or falls back
    RaftNode ..> QueryReply : lease flag
```

`NodeContext.now()` returns the node's own reading. `QueryReply` and
`QueryAnswered` gain a `lease` flag, `Snapshot` its last entry's time, and
`NodeView` a clock reading, rate, and lease end. `DriftScenario` builds the
`drift` demo, `LabAction.Clock` and the `clock NODE RATE` script line change a
clock in the laboratory, and `Metric` gains the `LEASE` group
([ADR-0024](../05-decisions/0024-lease-reads.md)).

## The confirmed series (v1.14)

```mermaid
classDiagram
    class Timeline {
        -long window
        +of(ScenarioRun) Timeline
        +of(List, Collection, long, long) Timeline
        +value(Series, long) long
        +metric(TimeMetric) OptionalLong
    }
    class Series {
        <<enumeration>>
        AVAILABLE
        LEADERS
        TERM
        APPLIED_SPREAD
        CONFIRMED
    }
    class TimeMetric {
        <<enumeration>>
        UNAVAILABLE_TICKS
        STALE_TICKS
        SETTLED_TICK
        UNCONFIRMED_TICKS
        +reported(Collection~Series~) List~TimeMetric~
    }
    class RaftCluster {
        +config() RaftConfig
    }
    Timeline ..> Series : samples
    Timeline ..> TimeMetric : computes
    Timeline ..> RaftCluster : window from config()
    ExperimentRunner ..> TimeMetric : reported(plan.series())
```

The timeline keeps, per node, the last tick each server's reply or granted
vote reached it in its current term
([ADR-0025](../05-decisions/0025-confirmed-leader-under-loss.md)).

## Membership in the laboratory (v1.15)

```mermaid
classDiagram
    class LabSetup {
        +int spares
        +servers() List~NodeId~
        +spareNodes() List~NodeId~
        +withSpares(int) LabSetup
    }
    class LabAction {
        <<sealed interface>>
        +line() String
    }
    class AddServer {
        +SimTime at
        +NodeId node
        +NodeId server
    }
    class RemoveServer {
        +SimTime at
        +NodeId node
        +NodeId server
    }
    class ClusterView {
        +List~NodeId~ membership
        +outsideMembership(NodeId) boolean
    }
    class NodeView {
        +List~NodeId~ members
    }
    class LabController {
        +canAddSelected() boolean
        +canRemoveSelected() boolean
        +addSelected()
        +removeSelected()
    }
    LabAction <|.. AddServer
    LabAction <|.. RemoveServer
    LabSession ..> LabSetup : builds spares outside the membership
    LabSession ..> AddServer : hands the input to the named server
    ClusterView o-- NodeView
    LabController ..> ClusterView : asks outsideMembership
```

A script line records the server each change was handed to
([ADR-0026](../05-decisions/0026-lab-membership-controls.md)).

## One probe round for many reads (v1.16)

```mermaid
classDiagram
    class RaftConfig {
        <<record>>
        +boolean batchReads
        +withBatchReads(boolean) RaftConfig
    }
    class RaftNode {
        -List~PendingRead~ awaitingCommit
        -List~PendingRead~ awaitingConfirmation
        -List~PendingRead~ awaitingRound
        -long probeRound
        -serve(NodeContext, List~PendingRead~)
        -probeOrQueue(NodeContext, List~PendingRead~)
        -startProbe(NodeContext, List~PendingRead~)
        -confirmReads(NodeContext, NodeId, long)
    }
    class Metric {
        <<enumeration>>
        PROBE_ROUNDS
    }
    RaftNode --> RaftConfig : batchReads
    ClusterShape ..> RaftConfig : applyTo keeps the flag
    RunMetrics ..> Metric : counts distinct leader, term, round
```

No new class: a third list of waiting reads in `RaftNode`, a flag in
`RaftConfig` that every copy keeps, `Metric.Group.ROUNDS` with
`PROBE_ROUNDS`, and `LabSetup.withBatchReads`
([ADR-0027](../05-decisions/0027-one-probe-round-for-many-reads.md)).

## FIFO client order (v1.17)

```mermaid
classDiagram
    class ClientPolicy {
        <<record>>
        +boolean fifo
        +withFifo(boolean) ClientPolicy
    }
    class ClientRequest {
        <<record>>
        +long sequence
        +String command
        +long floor
        +long session
        +long after
    }
    class RequestId {
        <<record>>
        +long after
        +identity() RequestId
        +predecessor() Optional~RequestId~
    }
    class RequestHeld {
        <<record>>
        +RequestId request
    }
    class HeldWrite {
        <<record>>
        -RequestId request
        -String command
    }
    class RaftNode {
        -TreeMap~RequestId,HeldWrite~ heldWrites
        -holds(RequestId) boolean
        -refuseHeldWrites(NodeContext, NodeId)
    }
    class Sessions {
        ~done(RequestId) boolean
    }
    class RaftClient {
        -predecessorOf(Outstanding) long
    }
    class LabSetup {
        +boolean fifo
        +withFifo(boolean) LabSetup
    }
    RaftClient --> ClientPolicy
    RaftClient ..> ClientRequest : names the write before
    RaftNode *-- HeldWrite : keyed by the predecessor's identity
    RaftNode ..> RequestHeld : observes
    RaftNode ..> Sessions : done(predecessor)
    HeldWrite --> RequestId
    RequestHeld --> RequestId
    LabSetup ..> ClientPolicy : withFifo
```

`RequestId.withoutFloor()` became `identity()`, which drops the floor and the
predecessor. `Metric` gains the `FIFO` group with `held_writes`, and
`PipelineScenario` a FIFO client and the catalog's `pipeline-W-fifo`
([ADR-0028](../05-decisions/0028-fifo-client-order.md)).

## Clocks, continued (v1.18)

```mermaid
classDiagram
    class NetworkConditions {
        <<record>>
        +long seed
        +long maxJitterTicks
        +int lossPerMille
        +int maxDriftPerMille
        +MAX_DRIFT$ int
    }
    class SimulatedNetwork {
        ~CLOCK_DOMAIN$ long
        -TreeMap~NodeId,SplitMix64~ clockStreams
        -boolean drifted
        +driftClocks(Collection~NodeId~)
    }
    class RaftCluster {
        drifts its servers, never its clients
    }
    class Variation {
        <<record>>
        +long jitter
        +int loss
        +OptionalInt drift
        +format() String
    }
    class DriftScenario {
        +FOLLOWER_RATES$ List~Integer~
        ~requireRate(int, int)$
    }
    class Clock {
        <<enumeration>>
        LEADER
        FOLLOWERS
    }
    class RunMetrics {
        -clocks(RaftCluster, EnumMap)$
    }
    RaftCluster ..> SimulatedNetwork : driftClocks(servers)
    SimulatedNetwork --> NetworkConditions
    Variation ..> NetworkConditions : withSeed
    DriftScenario +-- Clock
    RunMetrics ..> Metric : LEASE_OVERLAPS, CLOCK_SPREAD, FIRST_LEADER_RANK
```

`Metric` gains the `CLOCKS` group. The drift demo's fault scales the clock it
finds, and with `Clock.FOLLOWERS` changes every server's but the cut-off
leader's ([ADR-0029](../05-decisions/0029-clocks-continued.md)). Before
ADR-0029, `RaftNode` refuses a `RequestVote` under any vote rule while a lease
bound is set, and a recovered server counts its restart as leader contact
(ADR-0024, corrected).

## Sessions, continued (v1.19)

```mermaid
classDiagram
    class Sessions {
        +execute(RequestId, long, long) Verdict
        +register(long, RequestId, long, int) Registration
        +open(long, RequestId, long)
    }
    class Registration {
        <<record>>
        +long session
        +SortedMap~Long,NodeId~ evicted
    }
    class Registered {
        -NodeId client
        -long registration
        -long lastActive
        -long lastIndex
        -touch(long, long)
    }
    class RegisteredSession {
        <<record>>
        +NodeId client
        +long registration
        +SortedSet~Long~ executed
        +long floor
        +long lastActive
        +long lastIndex
    }
    class SessionExpired {
        <<record>>
        +long index
        +NodeId client
        +long session
        +boolean evicted
    }
    class SessionPolicy {
        <<record>>
        +long keepAlive
        +AfterExpiry afterExpiry
        +boolean retried
        +withRetries(boolean) SessionPolicy
    }
    class RaftConfig {
        <<record>>
        +int maxSessions
        +withMaxSessions(int) RaftConfig
    }
    class RaftNode {
        -int peakSessions
        +peakSessions() int
    }
    class RaftClient {
        +KEEPALIVE_RETRY_TIMER$ String
        -sendKeepAlive(NodeContext)
    }
    class ClusterShape {
        <<record>>
        +OptionalInt maxSessions
        +withMaxSessions(int) ClusterShape
    }
    Sessions ..> Registration : returns
    Sessions *-- Registered : by registration index
    Registered ..> RegisteredSession : as a snapshot keeps it
    RaftNode ..> Sessions : register(index, request, time, maxSessions)
    RaftNode ..> SessionExpired : observes, evicted or not
    RaftNode --> RaftConfig
    RaftClient --> SessionPolicy : retried
    ClusterShape ..> RaftConfig : applyTo
```

`RaftInvariants` keeps each node's open sessions by the registration that
opened them and their latest index (a private `Open` record), and checks
registrations, evictions, and the kind of each removal. `Metric` gains the
`RETENTION` group; `SessionsScenario` takes `retried`, the catalog adds
`sessions-stop-retried` and `sessions-reregister-retried`, and `LabSetup`
gains `withMaxSessions`, refused without clients or a timeout
([ADR-0030](../05-decisions/0030-sessions-continued.md)).

## Commands that commit (v1.20)

```mermaid
classDiagram
    class Timeline {
        -long window
        -committedWithin(NodeState, long, long)$ boolean
        -isClientCommand(EntryApplied)$ boolean
        +value(Series, long) long
        +metric(TimeMetric) OptionalLong
    }
    class NodeState {
        -long term
        -Role role
        -TreeMap~NodeId,Long~ heard
        -long committed
    }
    class Series {
        <<enumeration>>
        AVAILABLE
        LEADERS
        TERM
        APPLIED_SPREAD
        CONFIRMED
        COMMITTING
    }
    class TimeMetric {
        <<enumeration>>
        UNAVAILABLE_TICKS
        STALE_TICKS
        SETTLED_TICK
        UNCONFIRMED_TICKS
        STALLED_TICKS
        LONGEST_STALL
        +reported(Collection~Series~) List~TimeMetric~
    }
    class EntryApplied {
        <<record>>
        +long index
        +long term
        +String command
    }
    class RaftNode {
        +serverMade(String)$ boolean
        +KEEPALIVE$ String
    }
    Timeline *-- NodeState : one per server, private
    Timeline ..> Series : samples
    Timeline ..> TimeMetric : computes
    Timeline ..> EntryApplied : replays
    Timeline ..> RaftNode : which commands count
```

`NodeState.committed` is the last tick the node applied a client command of
its current term, -1 for none; it is cleared on a new term and on a crash,
as `heard` is. `committing` reads it only for the available leader. The load
is eight lab scripts in `docs/06-experiments/data`, not new classes
([ADR-0031](../05-decisions/0031-commands-that-commit.md)).

## Joint consensus and catching up ahead (v1.21)

```mermaid
classDiagram
    class Membership {
        <<record>>
        +SortedSet~NodeId~ incoming
        +SortedSet~NodeId~ outgoing
        +members() SortedSet~NodeId~
        +isJoint() boolean
        +contains(NodeId) boolean
        +isMajority(Collection~NodeId~) boolean
        +jointWith(Membership) Membership
        +leaving() Membership
        +mayChangeTo(Membership) boolean
    }
    class MembershipChange {
        <<sealed interface>>
        +changes(Membership) boolean
        +applyTo(Membership) Membership
    }
    class AddServer {
        <<record>>
        +NodeId server
    }
    class RemoveServer {
        <<record>>
        +NodeId server
    }
    class JointChange {
        <<record>>
        +Membership target
    }
    class CatchUp {
        <<record>>
        +NodeId server
    }
    class CatchUpStarted {
        <<record>>
        +long term
        +NodeId server
    }
    class CatchUpRejected {
        <<record>>
        +NodeId server
        +Reason reason
    }
    class RaftNode {
        -TreeSet~NodeId~ learners
        -TreeSet~NodeId~ catchingUp
        -startCatchUp(NodeContext, NodeId)
        -leaveJointConfiguration(NodeContext)
        -ownConfigurationUncommitted() boolean
        -slowestLearner() long
    }
    MembershipChange <|.. AddServer
    MembershipChange <|.. RemoveServer
    MembershipChange <|.. JointChange
    JointChange --> Membership : target, simple
    RaftNode --> Membership : latest configuration
    RaftNode ..> CatchUp : input
    RaftNode ..> CatchUpStarted : observes
    RaftNode ..> CatchUpRejected : observes
```

A simple membership has no `outgoing` members. C_old,new has C_old as
`outgoing` and C_new as `incoming`, prints as `n1,n2,n3->n1,n4,n5`, and its
`isMajority` needs a majority of each half; every majority in `RaftNode` goes
through it. `MembershipChange` no longer has `server()`: a joint change names
a membership. `learners` holds the servers the change in progress catches up
(one for an addition, several for a joint change); `catchingUp` holds the
servers caught up ahead, cleared on a step-down and a recovery
([ADR-0032](../05-decisions/0032-joint-consensus-and-catch-up-ahead.md)).

## Automatic transfer targets (v1.22)

```mermaid
classDiagram
    class AutoTransfer {
        <<record>>
    }
    class AutoTransferRejected {
        <<record>>
        +Reason reason
    }
    class TransferLeadership {
        <<record>>
        +NodeId target
    }
    class TransferStarted {
        <<record>>
        +long term
        +NodeId target
    }
    class RaftNode {
        -SimTime leaderSince
        -TreeMap~NodeId, SimTime~ lastReply
        -startAutoTransfer(NodeContext)
        -mostCaughtUpMember(NodeContext) Optional~NodeId~
        -heardFromLately(NodeContext, NodeId) boolean
        -transferBusy() boolean
        -startTransfer(NodeContext, NodeId)
    }
    class LabAction {
        <<sealed interface>>
        +line() String
    }
    class LabAction_AutoTransfer {
        <<record>>
        +SimTime at
        +NodeId node
    }
    RaftNode ..> AutoTransfer : input
    RaftNode ..> TransferLeadership : input
    RaftNode ..> TransferStarted : observes, names the choice
    RaftNode ..> AutoTransferRejected : observes
    LabAction <|.. LabAction_AutoTransfer
    LabAction_AutoTransfer ..> AutoTransfer : handed to its node
```

`AutoTransfer` has no fields: the leader chooses the target. `AutoTransferRejected`'s
`Reason` is `NOT_LEADER`, `BUSY`, or `NO_TARGET`. `startAutoTransfer` refuses
under `transferBusy()`, the clause `startTransfer` uses too, chooses with
`mostCaughtUpMember` (the highest `matchIndex` among the members other than
itself for which `heardFromLately` holds, in the membership's order from the
member after the leader), and then calls `startTransfer` with the choice.
`leaderSince` and `lastReply` are reset by `becomeLeader`, `lastReply` is written
by `onAppendReply`, and both are read only while leading. `LabAction_AutoTransfer` stands for the nested record
`LabAction.AutoTransfer`, whose script line is `transfer NODE auto`
([ADR-0033](../05-decisions/0033-automatic-transfer-target.md)).

## Message sizes and chunked snapshots (v1.23)

```mermaid
classDiagram
    class MessageBody {
        <<interface>>
        +payload() long
    }
    class NetworkConditions {
        <<record>>
        +int bandwidth
        +withBandwidth(int) NetworkConditions
        +transmissionTicks(long) long
    }
    class AppendEntries {
        <<record>>
        +payload() long
    }
    class InstallSnapshot {
        <<record>>
        +long term
        +Snapshot snapshot
        +long offset
        +boolean done
        +payload() long
    }
    class SnapshotReply {
        <<record>>
        +long term
        +long index
        +long received
    }
    class Snapshot {
        <<record>>
        +records() int
        +slice(int, int) Snapshot
        +append(Snapshot) Snapshot
    }
    class ChunkedTransfer {
        <<private record>>
        +Snapshot snapshot
        +long offset
    }
    class AppliedState {
        <<record>>
        +SortedMap values
        +SortedMap sessions
        +SortedMap floors
        +SortedMap registered
        +long executed
    }
    class RaftNode {
        -TreeMap~NodeId, Long~ sentIndex
        -TreeMap~NodeId, ChunkedTransfer~ chunkedTransfers
        -TreeMap~NodeId, Long~ heldRecords
        -Snapshot partialSnapshot
        +appliedState() AppliedState
        -sendSnapshot(NodeContext, NodeId)
        -anchorsAtSnapshot(NodeContext, NodeId) boolean
        -receive(InstallSnapshot) Snapshot
        -onSnapshotReply(NodeContext, NodeId, SnapshotReply)
    }
    MessageBody <|.. AppendEntries
    MessageBody <|.. InstallSnapshot
    MessageBody <|.. SnapshotReply
    InstallSnapshot *-- Snapshot : a whole snapshot or a slice
    RaftNode *-- ChunkedTransfer : one per peer, as leader
    RaftNode ..> SnapshotReply : follower sends, leader reads
    RaftNode ..> AppliedState : for the final-state check
    NetworkConditions ..> MessageBody : transmissionTicks(payload)
```

`payload()` is a default method of `network`'s `MessageBody` that answers 0;
`AppendEntries` (its entries) and `InstallSnapshot` (its snapshot's or chunk's
records) override it, so `network` still names no `consensus` type.
`AppendEntries`, `InstallSnapshot`, and `SnapshotReply` are records of the sealed
`RaftMessage`. A whole snapshot is an `InstallSnapshot` with offset 0 and `done`.
`ChunkedTransfer` is a private record of `RaftNode`; `sentIndex`,
`chunkedTransfers`, and `heldRecords` are a leader's, cleared by `becomeLeader`;
`partialSnapshot` is a follower's, cleared by `onRecover`
([ADR-0034](../05-decisions/0034-message-sizes-and-chunked-snapshots.md)).

## Servers in regions and serializable reads (v1.24)

```mermaid
classDiagram
    class Mesh {
        <<record>>
        +long latency
        +String regions
        +long far
        +uniform(long)$ Mesh
        +placed(long, String, long)$ Mesh
        +isPlaced() boolean
        +regionOf(int, int) char
        +latency(int, int, int) long
        +topology(int, int) Topology
    }
    class ReadMode {
        <<enumeration>>
        LOCAL
        READ_INDEX
        FOLLOWER
        LEASE
        SERIALIZABLE
        +linearizable() boolean
        +readsAtHome() boolean
    }
    class ClusterShape {
        <<record>>
        +Optional~String~ regions
        +OptionalLong far
        +withRegions(String, long) ClusterShape
        +meshOr(long) Mesh
    }
    class LabSetup {
        <<record>>
        +String regions
        +long far
        +mesh() Mesh
        +withRegions(String, long) LabSetup
    }
    class RaftScenario {
        +topology(Mesh, int, int)$ Topology
    }
    Mesh ..> Topology : fullMesh without regions
    Mesh ..> Link : one per ordered pair
    ClusterShape ..> Mesh : meshOr
    LabSetup ..> Mesh : mesh, topology
    RaftScenario ..> Mesh : every scenario's links
    ClientPolicy ..> ReadMode : readsAtHome, a home
    RaftInvariants ..> ReadMode : linearizable
```

`Mesh` is a `network` value built from `core`'s `NodeId` and `network`'s own
`Link` and `Topology`. Without regions `topology` returns `Topology.fullMesh`
itself. `RaftNode` answers a `SERIALIZABLE` query in one branch at the top of
its query handler; `RunMetrics` counts `far_messages` from the trace and the
topology and names the `first_leader`
([ADR-0035](../05-decisions/0035-servers-in-regions.md)).

## Reads that follow what a client has seen (v1.25)

```mermaid
classDiagram
    class ClientPolicy {
        <<record>>
        +boolean seen
        +withSeen(boolean) ClientPolicy
    }
    class ClientQuery {
        <<record>>
        +OptionalLong seen
        +seenIndex() long
    }
    class ClientRequest {
        <<record>>
        +OptionalLong seen
    }
    class RequestId {
        <<record>>
        +OptionalLong seen
        +identity() RequestId
    }
    class ClientReply {
        <<record>>
        +long index
        +success(long, NodeId, long)$ ClientReply
    }
    class QueryHeld {
        <<record>>
        +NodeId client
        +long sequence
        +ReadMode mode
        +long seen
        +long applied
    }
    class Before {
        <<record>>
        +long ownWrite
        +long answered
        +boolean tracked
    }
    class RaftClient {
        -long seen
        +seen() long
        -seenToSend() OptionalLong
    }
    class ReadBackScenario {
        +run(ReadMode, boolean, int, Mesh, RaftConfig, NetworkConditions)$ Run
        +render(ReadMode, boolean, Mesh, RaftConfig, NetworkConditions)$ List~String~
    }
    RaftClient --> ClientPolicy : seen
    RaftClient ..> ClientQuery : sends seen
    RaftClient ..> ClientRequest : sends seen
    RaftNode ..> RequestId : keeps the copy's seen
    RaftNode ..> ClientReply : a success names its index
    RaftNode ..> QueryHeld : observes
    Reads *-- Before : one per query sent
    RaftInvariants ..> Before : tracked reads
    ReadBackScenario ..> ClientPolicy : withSeen
    LabSetup ..> ClientPolicy : withSeen
```

`QueryHeld` implements `Observation`; `Before` is a record nested in `Reads`,
whose `Outcome` carries the `Before` of the query that was answered. A held
serializable query waits in `RaftNode`'s `readsToApply`, the list of granted
follower reads, and is answered by the same `answerAppliedReads`; a local or
lease query below `seen` joins the ReadIndex path. `RunMetrics` counts
`missed_own_writes` and `backward_reads` from the outcomes and `held_reads` from
`QueryHeld` ([ADR-0036](../05-decisions/0036-reads-that-follow-what-a-client-has-seen.md)).

## A time axis in the laboratory (v1.26)

```mermaid
classDiagram
    class TimeAxis {
        <<record>>
        +long end
        +List~Lane~ lanes
        +List~Cut~ cuts
        +List~LabAction~ actions
        +List~Mark~ marks
        +of(LabSession)$ TimeAxis
        +of(LabSetup, List, List, long)$ TimeAxis
        +status(NodeId, long) Status
        +term(NodeId, long) long
        +leader(long) Optional
        +side(long) List
        +describe(long) String
        +format() String
    }
    class Span {
        <<record>>
        +long from
        +long to
        +Status status
        +long term
    }
    class Mark {
        <<record>>
        +long tick
        +NodeId node
        +Kind kind
        +String text
    }
    class LabSession {
        +follow(LabScript, SimTime) void
    }
    class LabController {
        -LabSession ahead
        +goTo(long) void
        +axis() TimeAxis
        +aheadTo() OptionalLong
    }
    class TimeAxisCanvas {
        -JComponent component
        -long span
        +show(TimeAxis, long) void
        +zoomIn() void
        +zoomOut() void
        +tickAt(int) long
    }
    class AxisCheck {
        +check(LabScript)$ long[]
        +measure(LabScript, Stepped, LabSession)$ long[]
        +returnMismatches(LabSession, Map, String, ClusterView, TimeAxis)$ long
    }
    TimeAxis *-- Lane
    Lane *-- Span
    TimeAxis *-- Cut
    TimeAxis *-- Mark
    TimeAxis ..> LabSession : reads its trace
    LabController --> LabSession : session and ahead
    LabController ..> TimeAxis : builds
    LabPanel *-- TimeAxisCanvas
    TimeAxisCanvas --> TimeAxis : draws
    AxisCheck ..> LabController : clicks
    AxisCheck ..> TimeAxis : compares
    LabCommands ..> TimeAxis : axis FILE
```

`TimeAxis` and its nested records live in `visualization`; `Kind` is an enum of
the eight mark kinds. `TimeAxisCanvas` lives in `ui` and owns an anonymous
component, as `ClusterCanvas` does; `LabPanel` puts it in a scroll pane that asks
for at most ten lanes. `AxisCheck` (with its `Shown` and `Stepped` records) and
`ScenarioCatalog.onRun` live in `app`
([ADR-0037](../05-decisions/0037-time-axis-in-the-laboratory.md)).
