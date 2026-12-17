//! FIFO client order (R15, ADR-0028): a client with writes in flight keeps the order it issued them when it asks for
//! FIFO order, under jitter and loss, while leaders hold writes that arrive before the one they name.

use super::client_metrics;
use super::pipeline;
use super::raft;
use crate::consensus::{ClientPolicy, Mode, RaftConfig};
use crate::network::{Mesh, NetworkConditions};

fn run(
    window: i32,
    fifo: bool,
    config: RaftConfig,
    conditions: NetworkConditions,
) -> pipeline::Run {
    let mesh = Mesh::uniform(raft::LATENCY).unwrap();
    pipeline::run(window, fifo, raft::NODES, &mesh, config, conditions).unwrap()
}

#[test]
fn fifo_order_needs_exactly_once_retries() {
    for mode in [Mode::AtLeastOnce, Mode::AtMostOnce] {
        let error = ClientPolicy::of(mode, 1, 1)
            .unwrap()
            .with_fifo(true)
            .unwrap_err();
        assert!(error
            .to_string()
            .contains("FIFO order needs retries that keep their numbers"));
    }
    assert!(ClientPolicy::of(Mode::ExactlyOnce, 1, 1)
        .unwrap()
        .with_fifo(true)
        .unwrap()
        .fifo());
}

#[test]
fn fifo_clients_never_reorder_their_writes() {
    let core = raft::config();
    let configs = [
        core,
        RaftConfig {
            pre_vote: true,
            check_quorum: true,
            ..core
        },
        RaftConfig {
            snapshot_threshold: 4,
            ..core
        },
    ];
    let mut held = 0;
    for config in configs {
        for window in [2, 4, 8] {
            for (jitter, loss) in [(2, 0), (3, 100), (5, 300)] {
                for seed in 1..=6 {
                    let conditions = NetworkConditions::seeded(seed, jitter, loss).unwrap();
                    let run = run(window, true, config, conditions);
                    let cluster = &run.cluster;
                    assert_eq!(
                        client_metrics::reordered(cluster),
                        0,
                        "w{window} s{seed} j{jitter} l{loss}"
                    );
                    assert_eq!(cluster.violations().unwrap(), Vec::<String>::new());
                    held += pipeline::held(cluster);
                }
            }
        }
    }
    assert!(held > 0, "some write arrived before the one it names");
}

#[test]
fn without_jitter_fifo_order_changes_nothing_but_the_name() {
    let plain = run(4, false, raft::config(), NetworkConditions::FIXED);
    let fifo = run(4, true, raft::config(), NetworkConditions::FIXED);
    assert_eq!(pipeline::held(&fifo.cluster), 0);
    assert_eq!(
        client_metrics::finish(&plain.cluster),
        client_metrics::finish(&fifo.cluster)
    );
}
