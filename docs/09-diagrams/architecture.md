---
title: "Architecture and package dependencies"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-11-04
tags: [chronos]
---

# Architecture and package dependencies

All edges show current code (v1.0). Each arrow means "may reference"; nothing points upward.

```mermaid
flowchart TD
    App[app: ChronosApplication, scenarios, RaftReport, LabCommands, ScenarioCatalog, ExperimentCommands, Provenance] --> Raft[consensus: RaftNode, RaftCluster, RaftInvariants]
    App --> Experiment[experiment: ExperimentPlan, Scenario, Metric, RunMetrics, ExperimentRunner, ResultTable]
    App --> Chart[chart: ChartData, BarChart]
    Experiment --> Raft
    Experiment --> Network
    App --> Network[network: SimulatedNetwork, Topology, TraceEvent, faults and inputs]
    App --> Scheduler
    Raft --> Network
    Raft --> Core
    Network --> Scheduler[simulation: scheduler, SplitMix64]
    Network --> Core
    Scheduler --> Core[core: SimTime, NodeId, SimulationClock]
    App --> UI[ui: LabController, LabPanel, ClusterCanvas, TimeAxisCanvas, Inspector, LabWindow]
    App --> Lab
    UI --> Lab[visualization: LabSession, LabScript, ClusterView]
    UI --> Core
    Lab --> Raft
    Lab --> Network
```

The scheduler owns time and the network owns delivery. Nodes see only their
`NodeContext`. The UI sees only the `visualization` read model and controller
(not `consensus`, `network`, or `simulation`). Its controls apply at the current
tick and are recorded, and timer pacing cannot decide simulation ordering
([ADR-0010](../05-decisions/0010-swing-laboratory.md)).
The experiment runner declares `Scenario` and runs whatever `app` registers. The
chart package draws only its own `ChartData`, so it has no edge to any other
package ([ADR-0011](../05-decisions/0011-experiment-runner.md)).
`check-architecture` rejects edges that point upward.

[Package rules](../02-architecture/package-boundaries.md) ·
[Current UML](current-class-diagram.md)
