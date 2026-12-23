#!/bin/sh
# EXP-0070: silences each place that reports a violation, one at a time, and runs the controls. Use a scratch copy:
# apply silence.patch there first, then run this from its rust/ directory. No output line may end without a test name.
# In the copy, no_raft_check_is_without_a_control always fails: the patch rewrites the source text that test counts.
set -eu
cargo test --release --lib --no-run
lib=$(ls -t target/release/deps/chronos-* | grep -v '\.' | head -1)
{
    grep -n 'crate::mute::push(' src/consensus/invariants.rs | sed 's/:.*//; s/^/invariants.rs:/'
    for f in check service_check; do
        grep -n 'tally\.fail(' "src/computemesh/$f.rs" | sed "s/:.*//; s/^/$f.rs:/"
    done
    echo s3-restart-accounting
    echo s3b-restart-bound
    echo s3c-restart-bound
} | while read -r site; do
    echo "$site $(MUTE=$site "$lib" every_ 2>&1 | grep 'control.*FAILED$' | awk '{print $2}' | tr '\n' ' ')"
done
