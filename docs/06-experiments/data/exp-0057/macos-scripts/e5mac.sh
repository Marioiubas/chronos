#!/bin/sh
# e5mac.sh WAVE : one wave of ADR-0053 E5's macOS campaign (harness ab4f82b, ComputeMesh 1.3.0-rc.3).
# Each job is "NAME:RUNS:PART"; a job's observations go to e5-out/obs/NAME-PART/. Jobs in one chain run in order;
# chains run in parallel. Every wave ends within the 30-minute limit of one background command.
OUT=/Users/mariosxenos/computemesh/e5-out
cd /Users/mariosxenos/computemesh/e5-macos || exit 1
job() {
  name=${1%%:*}; rest=${1#*:}; runs=${rest%%:*}; part=${rest#*:}
  dir=$OUT/obs/$name-$part; mkdir -p $dir
  echo "$(date -u +%FT%TZ) start $name $part runs $runs" >> $OUT/$WAVE.log
  CHRONOS_RUNS=$runs CHRONOS_KEEP_LOGS=1 CHRONOS_OBSERVATION_DIR=$dir \
    cargo test --release --locked --test differential -- --ignored --test-threads 1 --exact $name \
    > $dir/test-output.txt 2>&1
  echo "$(date -u +%FT%TZ) end $name $part status $?" >> $OUT/$WAVE.log
}
chain() { for j in "$@"; do job $j; done; }
WAVE=$1
case $WAVE in
  a)
    chain replica_stale_report:5:a cancel_running:10:all &
    chain replica_stale_report:5:b worker_stop:10:all &
    chain replica_crash:5:a cancel_then_worker_kill:10:all &
    chain replica_crash:5:b stale_partition:10:all &
    chain replica_crash_loop:5:a worker_kill:10:all &
    chain replica_crash_loop:5:b publish_restart:10:all &
    chain worker_loss_bound:5:a &
    ;;
  b)
    chain replica_coordinator_restart:5:a &
    chain replica_coordinator_restart:5:b &
    chain replica_worker_kill:5:a &
    chain replica_worker_kill:5:b &
    chain worker_loss_bound:5:b &
    chain replica_unhealthy:10:all &
    chain service_stop:10:all &
    ;;
  *) echo "usage: e5mac.sh a|b"; exit 2 ;;
esac
wait
echo "$(date -u +%FT%TZ) done" >> $OUT/$WAVE.log
