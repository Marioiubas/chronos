//! The scenarios experiments can name (ADR-0011), ported from Java's `ScenarioCatalog`: every built-in demo in each of
//! the eight configurations (neither option, PreVote, CheckQuorum, both, and each of these with the vote lease), the
//! drift demos in each configuration with a vote rule, the readers demos with read batching, the catch-up demos with
//! AppendEntries anchored at the snapshot, and the power-loss demos, all in Java's order. Each runs on the demos' own
//! cluster unless a plan names one, whose timing, latency, regions, threshold, timeout, bound, chunk, and disk then
//! apply. Lab scripts (`script:PATH`) come with the laboratory (ADR-0041); a plan that names one is not run here.

use super::{
    catch_up, client, drift, handover, membership, partition, pipeline, power_loss, raft,
    read_back, readers, replicate, sessions, stale_leader, stale_read,
};
use crate::consensus::{AfterExpiry, Mode, RaftConfig};
use crate::error::{argument, Result};
use crate::experiment::{ClusterShape, ExperimentPlan, ExperimentRunner, Scenario, ScenarioRun};
use crate::network::{Mesh, NetworkConditions};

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

/// True when the plan names a lab script, which the port does not run yet (ADR-0041).
pub fn names_script(plan: &ExperimentPlan) -> bool {
    plan.scenarios
        .iter()
        .any(|name| name.starts_with(SCRIPT_PREFIX))
}

/// A runner for a plan without lab scripts. Unknown names, clusters too small for a scenario, and a bound on open
/// sessions with no client to register (ADR-0030) fail here, before anything runs.
pub fn runner_for(plan: &ExperimentPlan) -> Result<ExperimentRunner> {
    let runner = ExperimentRunner::new(demos()?)?;
    runner.require_runnable(plan)?;
    require_registering(plan)?;
    Ok(runner)
}

/// ADR-0030: a cluster line that bounds open sessions needs a scenario whose clients register under it. The sessions
/// demos' clients always register; the other demos' clients do not (lab scripts come with the laboratory).
fn require_registering(plan: &ExperimentPlan) -> Result<()> {
    for cluster in &plan.clusters {
        let bounds = cluster.max_sessions.unwrap_or(0) > 0;
        let registers = plan
            .scenarios
            .iter()
            .any(|name| name.starts_with(SESSIONS_PREFIX));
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
