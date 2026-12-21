#!/bin/sh
# s7diag.sh : one replica_stale_report run on macOS, with every `sleep 300` process logged every 2 s
# (pid, ppid, pgid, state, elapsed time), to tell a real surviving check child from a harness artifact.
OUT=/Users/mariosxenos/computemesh/e5-out/s7diag
mkdir -p $OUT/obs
cd /Users/mariosxenos/computemesh/e5-macos || exit 1
CHRONOS_RUNS=1 CHRONOS_KEEP_LOGS=1 CHRONOS_OBSERVATION_DIR=$OUT/obs \
  cargo test --release --locked --test differential -- --ignored --test-threads 1 --exact replica_stale_report \
  > $OUT/test-output.txt 2>&1 &
T=$!
while kill -0 $T 2>/dev/null; do
  echo "== $(date -u +%T)" >> $OUT/ps.log
  ps -A -ww -o pid=,ppid=,pgid=,stat=,etime=,command= | grep 'sleep 300$' | grep -v grep >> $OUT/ps.log
  sleep 2
done
wait $T
echo "exit $?" >> $OUT/test-output.txt
