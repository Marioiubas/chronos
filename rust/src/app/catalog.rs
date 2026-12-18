//! The scenarios experiments can name (ADR-0011), ported from Java's `ScenarioCatalog`: every built-in demo in each of
//! the eight configurations (neither option, PreVote, CheckQuorum, both, and each of these with the vote lease), the
//! drift demos in each configuration with a vote rule, the readers demos with read batching, the catch-up demos with
//! AppendEntries anchored at the snapshot, and the power-loss demos, all in Java's order. Each runs on the demos' own
//! cluster unless a plan names one, whose timing, latency, regions, threshold, timeout, bound, chunk, and disk then
//! apply. A plan may also name lab scripts (`script:PATH`, read relative to the plan's directory), each replayed with
//! every run's seed and conditions.

use super::{
    catch_up, client, drift, handover, membership, partition, pipeline, power_loss, raft,
    read_back, readers, replicate, sessions, stale_leader, stale_read,
};
use crate::consensus::{AfterExpiry, Mode, RaftConfig};
use crate::error::{argument, Result};
use crate::experiment::{ClusterShape, ExperimentPlan, ExperimentRunner, Scenario, ScenarioRun};
use crate::lab::{LabScript, LabSession};
use crate::network::{Mesh, NetworkConditions};
use std::collections::BTreeMap;

/// The prefix of a lab script's scenario name.
pub const SCRIPT_PREFIX: &str = "script:";
/// The sessions demos (ADR-0023), whose clients always register.
const SESSIONS_PREFIX: &str = "sessions-";
/// Every demo's smallest cluster but the partition's (5) and some handover variants'.
const MINIMUM_NODES: i32 = 3;

/// The demos' eight configurations: neither option, PreVote, CheckQuorum, and both, then each with the vote lease.
pub fn configs() -> Result<Vec<RaftConfig>> {
    let base = raft::config();
    let options = [
        base,
        RaftConfig {
            pre_vote: true,
            ..base
        },
        RaftConfig {
            check_quorum: true,
            ..base
        },
        RaftConfig {
            pre_vote: true,
            check_quorum: true,
            ..base
        },
    ];
    let mut all = Vec::new();
    for config in options.iter().chain(options.iter()).enumerate() {
        let (i, config) = config;
        let config = if i >= options.len() {
            RaftConfig {
                vote_lease: true,
                ..*config
            }
        } else {
            *config
        };
        all.push(config.checked()?);
    }
    Ok(all)
}

/// The demos' own cluster: five nodes with the demos' timing.
pub fn demo_shape() -> Result<ClusterShape> {
    ClusterShape::of(raft::NODES, &raft::config())
}

/// A scenario named `base` with `config`'s options, on the demos' cluster.
fn named(
    base: &str,
    config: &RaftConfig,
    minimum_nodes: i32,
    body: impl Fn(i32, &Mesh, RaftConfig, NetworkConditions) -> Result<ScenarioRun> + 'static,
    run_config: RaftConfig,
) -> Result<Scenario> {
    Ok(Scenario {
        name: raft::name(base, config, &Mesh::uniform(raft::LATENCY)?),
        shape: demo_shape()?,
        minimum_nodes,
        body: Box::new(move |conditions, shape| {
            body(
                shape.nodes,
                &shape.mesh_or(raft::LATENCY)?,
                shape.apply_to(&run_config)?,
                conditions,
            )
        }),
    })
}

/// Wraps a demo's run as the runner's: its cluster and events.
macro_rules! finished {
    ($run:expr) => {{
        let run = $run?;
        Ok(ScenarioRun {
            cluster: run.cluster,
            events: run.events,
        })
    }};
}

/// The built-in demos by the names plans use, in Java's order.
pub fn demos() -> Result<Vec<Scenario>> {
    let mut demos = Vec::new();
    for config in configs()? {
        let c = &config;
        demos.push(named(
            "raft",
            c,
            MINIMUM_NODES,
            |n, m, k, w| finished!(raft::run(n, m, k, w)),
            config,
        )?);
        demos.push(named(
            "replicate",
            c,
            MINIMUM_NODES,
            |n, m, k, w| finished!(replicate::run(n, m, k, w)),
            config,
        )?);
        for placement in [
            partition::Placement::MinorityLeader,
            partition::Placement::MajorityLeader,
        ] {
            demos.push(named(
                &format!("partition-{}", placement.label()),
                c,
                5,
                move |n, m, k, w| finished!(partition::run(placement, n, m, k, w)),
                config,
            )?);
        }
        demos.push(named(
            "stale-leader",
            c,
            MINIMUM_NODES,
            |n, m, k, w| finished!(stale_leader::run(n, m, k, w)),
            config,
        )?);
        for mode in Mode::ALL {
            demos.push(named(
                &format!("client-{}", mode.label()),
                c,
                MINIMUM_NODES,
                move |n, m, k, w| finished!(client::run(mode, n, m, k, w)),
                config,
            )?);
        }
        for mode in stale_read::MODES {
            demos.push(named(
                &format!("stale-read-{}", mode.label()),
                c,
                MINIMUM_NODES,
                move |n, m, k, w| finished!(stale_read::run(mode, n, m, k, w)),
                config,
            )?);
        }
        for variant in handover::Variant::ALL {
            demos.push(named(
                &format!("handover-{}", variant.label()),
                c,
                variant.minimum_nodes(),
                move |n, m, k, w| finished!(handover::run(variant, n, m, k, w)),
                config,
            )?);
        }
        demos.push(catch_up_demo(false, config)?);
        demos.push(catch_up_demo(true, config)?);
        for variant in membership::Variant::ALL {
            demos.push(named(
                &format!("membership-{}", variant.label()),
                c,
                membership::MINIMUM_NODES,
                move |n, m, k, w| finished!(membership::run(variant, n, m, k, w)),
                config,
            )?);
        }
        for fifo in [false, true] {
            for window in pipeline::WINDOWS {
                demos.push(named(
                    &format!("pipeline-{window}{}", if fifo { "-fifo" } else { "" }),
                    c,
                    MINIMUM_NODES,
                    move |n, m, k, w| finished!(pipeline::run(window, fifo, n, m, k, w)),
                    config,
                )?);
            }
        }
        for mode in readers::ALL_MODES {
            demos.push(named(
                &format!("readers-{}", mode.label()),
                c,
                MINIMUM_NODES,
                move |n, m, k, w| finished!(readers::run(mode, n, m, k, w)),
                config,
            )?);
        }
        // ADR-0036: clients that write a key and read it back, then the same with clients that track what they saw.
        for seen in [false, true] {
            for mode in read_back::MODES {
                demos.push(named(
                    &read_back::label(mode, seen),
                    c,
                    MINIMUM_NODES,
                    move |n, m, k, w| finished!(read_back::run(mode, seen, n, m, k, w)),
                    config,
                )?);
            }
        }
        for retried in [false, true] {
            for after_expiry in AfterExpiry::ALL {
                let expiring = RaftConfig {
                    session_timeout: sessions::EXPIRY,
                    ..config
                }
                .checked()?;
                demos.push(named(
                    &format!(
                        "{SESSIONS_PREFIX}{}{}",
                        after_expiry.label(),
                        if retried { "-retried" } else { "" }
                    ),
                    c,
                    MINIMUM_NODES,
                    move |n, m, k, w| finished!(sessions::run(after_expiry, retried, n, m, k, w)),
                    expiring,
                )?);
            }
        }
        if config.vote_lease || config.pre_vote {
            for (clock, rates, infix) in [
                (drift::Clock::Leader, &drift::RATES[..], ""),
                (
                    drift::Clock::Followers,
                    &drift::FOLLOWER_RATES[..],
                    "followers-",
                ),
            ] {
                for mode in drift::MODES {
                    for &rate in rates {
                        demos.push(named(
                            &format!("drift-{}-{infix}{rate}", mode.label()),
                            c,
                            MINIMUM_NODES,
                            move |n, m, k, w| finished!(drift::run(mode, clock, rate, n, m, k, w)),
                            config,
                        )?);
                    }
                }
            }
        }
        let batching = RaftConfig {
            batch_reads: true,
            ..config
        }
        .checked()?;
        for mode in readers::MODES {
            demos.push(named(
                &format!("readers-{}", mode.label()),
                &batching,
                MINIMUM_NODES,
                move |n, m, k, w| finished!(readers::run(mode, n, m, k, w)),
                batching,
            )?);
        }
        // ADR-0034: AppendEntries anchored at the snapshot for a follower one reply behind.
        let anchoring = RaftConfig {
            snapshot_anchor: true,
            ..config
        }
        .checked()?;
        demos.push(catch_up_demo(false, anchoring)?);
        demos.push(catch_up_demo(true, anchoring)?);
        // ADR-0038: every server loses power at once; the demo's own disk unless a cluster line names one.
        for variant in power_loss::Variant::ALL {
            demos.push(named(
                &format!("power-loss-{}", variant.label()),
                c,
                MINIMUM_NODES,
                move |n, m, k, w| finished!(power_loss::run(variant, n, m, k, w)),
                config,
            )?);
        }
    }
    Ok(demos)
}

/// The catch-up demo (ADR-0020), with a key per write when `wide` (ADR-0034), as `catch-up[-wide]`.
fn catch_up_demo(wide: bool, config: RaftConfig) -> Result<Scenario> {
    named(
        if wide { "catch-up-wide" } else { "catch-up" },
        &config,
        catch_up::MINIMUM_NODES,
        move |n, m, k, w| finished!(catch_up::run_wide(wide, n, m, k, w)),
        config,
    )
}

/// A lab script replayed with each run's seed and conditions instead of its own. Its own cluster is its header's
/// nodes and timing; on a plan's cluster it takes that cluster's nodes and timing, its latency and regions if it names
/// them (ADR-0017, ADR-0035), and its threshold, timeout, bound, chunk, and disk if it names them, and keeps its
/// options, actions, and end. A script whose header places its servers in regions keeps its own links.
pub fn script(name: &str, script: LabScript) -> Result<Scenario> {
    let shape = ClusterShape::of(script.setup.nodes, &script.setup.config)?;
    let minimum_nodes = script.minimum_nodes();
    let scenario = name.to_string();
    Ok(Scenario {
        name: name.to_string(),
        shape,
        minimum_nodes,
        body: Box::new(move |conditions, shape| {
            let session = LabSession::replay(&on_run(&scenario, &script, conditions, shape)?)?;
            let events = session.events();
            Ok(ScenarioRun {
                cluster: session.into_cluster(),
                events,
            })
        }),
    })
}

/// The script a run of the scenario `name` replays: its actions and end on its setup moved to `shape` and
/// `conditions`, as [`script`] describes, with Java's refusals.
pub fn on_run(
    name: &str,
    script: &LabScript,
    conditions: NetworkConditions,
    shape: &ClusterShape,
) -> Result<LabScript> {
    let setup = &script.setup;
    if (setup.clients > 0 || setup.spares > 0) && shape.nodes != setup.nodes {
        // Spares and clients are numbered after the members, so another size would rename them (ADR-0022, ADR-0026).
        return argument(format!(
            "{name} has {} and runs only on its own {} members, not {}",
            if setup.spares > 0 {
                "spares"
            } else {
                "clients"
            },
            setup.nodes,
            shape.nodes
        ));
    }
    let placed = setup.mesh()?;
    if placed.is_placed() && shape.latency.is_some() {
        // ADR-0035: a script whose servers sit in regions keeps its own links.
        return argument(format!(
            "{name} places its servers in regions and runs only on its own links, not on a cluster line that names \
             a latency"
        ));
    }
    let links = if placed.is_placed() {
        placed
    } else {
        shape.mesh_or(setup.latency)?
    };
    let on_shape = setup.on(
        shape.nodes,
        &links,
        shape.apply_to(&setup.config)?,
        conditions,
    )?;
    LabScript::new(on_shape, script.actions.clone(), script.end)
}

/// A runner for the plan: the demos, plus every `script:PATH` it names, read relative to the directory of
/// `plan_file`. Unknown names, clusters too small for a scenario, and a bound on open sessions with no client to
/// register (ADR-0030) fail here, before anything runs.
pub fn runner_for(plan: &ExperimentPlan, plan_file: &str) -> Result<ExperimentRunner> {
    Ok(runner_and_inputs(plan, plan_file)?.0)
}

/// A file a plan reads besides itself: a lab script, with the scenario that names it, its resolved path, and the text
/// the runner was built from (ADR-0042 records its digest as an input of the experiment).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    pub scenario: String,
    pub file: String,
    pub text: String,
}

/// [`runner_for`], with the scripts it read, each read once so its digest is of the text that ran.
pub fn runner_and_inputs(
    plan: &ExperimentPlan,
    plan_file: &str,
) -> Result<(ExperimentRunner, Vec<Input>)> {
    let mut scenarios = demos()?;
    let mut scripts = BTreeMap::new();
    let mut inputs = Vec::new();
    for name in &plan.scenarios {
        if let Some(path) = name.strip_prefix(SCRIPT_PREFIX) {
            let file = super::files::resolve_sibling(plan_file, path)?;
            let text = super::files::read_text("script", &file)?;
            let read = LabScript::parse(&text)?;
            scenarios.push(script(name, read.clone())?);
            scripts.insert(name.clone(), read);
            inputs.push(Input {
                scenario: name.clone(),
                file,
                text,
            });
        }
    }
    let runner = ExperimentRunner::new(scenarios)?;
    runner.require_runnable(plan)?;
    require_registering(plan, &scripts)?;
    Ok((runner, inputs))
}

/// ADR-0030: a cluster line that bounds open sessions needs a scenario whose clients register under it, and every
/// script it runs must have such clients. The sessions demos' clients always register; lab clients register only with
/// a session timeout; the other demos' clients do not. A script that bounds open sessions itself keeps its bound on a
/// cluster line without `maxsessions=`, so such a line must leave it a timeout.
fn require_registering(plan: &ExperimentPlan, scripts: &BTreeMap<String, LabScript>) -> Result<()> {
    for cluster in &plan.clusters {
        let bounds = cluster.max_sessions.unwrap_or(0) > 0;
        let mut registers = false;
        for name in &plan.scenarios {
            let Some(script) = scripts.get(name) else {
                registers |= name.starts_with(SESSIONS_PREFIX);
                continue;
            };
            let applied = cluster.apply_to(&script.setup.config)?;
            let script_registers = script.setup.clients > 0 && applied.session_timeout > 0;
            if bounds && !script_registers {
                return argument(format!(
                    "Cluster {} bounds open sessions (ADR-0030), but {name} has no clients that register under it: \
                     lab clients register only with expiry=T",
                    cluster.format()
                ));
            }
            if applied.max_sessions > 0 && !script_registers {
                return argument(format!(
                    "Cluster {} sets expiry=0, but {name} bounds open sessions with maxsessions={}, which needs \
                     expiry=T in the lab (ADR-0030)",
                    cluster.format(),
                    applied.max_sessions
                ));
            }
            registers |= script_registers;
        }
        if bounds && !registers {
            return argument(format!(
                "Cluster {} bounds open sessions (ADR-0030), but no scenario in the plan has clients that register: \
                 the sessions-* scenarios do, and scripts with clients and expiry=T",
                cluster.format()
            ));
        }
    }
    Ok(())
}
