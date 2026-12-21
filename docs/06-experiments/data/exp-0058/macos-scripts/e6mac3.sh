#!/bin/sh
# e6mac.sh : ADR-0053 E6 on macOS, harness 4dee6b2 (ComputeMesh 1.3.0-rc.3 src). The two macOS-only E5 results
# (replica_stale_report s7, service_stop end timing) rerun under the E5 waves' parallel load: 7 chains at once.
# A job is "NAME:RUNS:PART"; its observations go to e6-out/obs/NAME-PART/.
OUT=/Users/mariosxenos/computemesh/e6-out3
mkdir -p $OUT/obs
cd /Users/mariosxenos/computemesh/e5-macos || exit 1
git rev-parse HEAD > $OUT/harness.txt
job() {
  name=${1%%:*}; rest=${1#*:}; runs=${rest%%:*}; part=${rest#*:}
  dir=$OUT/obs/$name-$part; mkdir -p $dir
  echo "$(date -u +%FT%TZ) start $name $part runs $runs" >> $OUT/wave.log
  CHRONOS_RUNS=$runs CHRONOS_KEEP_LOGS=1 CHRONOS_OBSERVATION_DIR=$dir \
    cargo test --release --locked --test differential -- --ignored --test-threads 1 --exact $name \
    > $dir/test-output.txt 2>&1
  echo "$(date -u +%FT%TZ) end $name $part status $?" >> $OUT/wave.log
}
chain() { for j in "$@"; do job $j; done; }
chain replica_stale_report:5:a &
chain replica_stale_report:5:b &
chain service_stop:10:all &
chain replica_crash:5:a &
chain replica_crash:5:b &
chain replica_crash_loop:5:a &
chain replica_unhealthy:5:a &
sh /Users/mariosxenos/computemesh/e5-out/ct-run.sh &
wait
echo "$(date -u +%FT%TZ) done" >> $OUT/wave.log
