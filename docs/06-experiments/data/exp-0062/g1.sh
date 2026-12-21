#!/bin/bash
# ADR-0059 G1: re-derive the earlier sessions' rc.4-rc.7 predictions and
# differentials from committed scenario files and their recorded observations.
# Usage: bash g1.sh CHRONOS_REPO OBS_ROOT OUT_DIR
set -u
REPO=$1; OBS=$2; OUT=$3
mkdir -p "$OUT"
SUM="$OUT/g1-summary.tsv"
printf 'rc\tcompare_commit\tscenario\tbinary_commit\tscenario_sha\tprediction\tdifferential_json\tdifferential_csv\n' > "$SUM"
build() {  # $1 commit -> prints binary path
  local c=$1 wt="$OUT/wt-$1"
  if [ ! -x "$wt/rust/target/release/chronos" ]; then
    git -C "$REPO" worktree add -q --detach "$wt" "$c" >/dev/null 2>&1 || true
    (cd "$wt/rust" && cargo build --release -q) >"$OUT/build-$c.txt" 2>&1
  fi
  echo "$wt/rust/target/release/chronos"
}
for pair in rc4:2b9afec rc5:606b8cb rc6:b056b64 rc7:07cab50; do
  rc=${pair%%:*}; cc=${pair##*:}; ver=1.3.0-rc.${rc#rc}
  CDIR="$OBS/$ver/_chronos-compare-$cc"
  full=$(git -C "$REPO" rev-parse --verify -q "$cc^{commit}") || { echo "missing $cc"; continue; }
  BIN=$(build "$cc")
  for sdir in "$CDIR"/*/; do
    scen=$(basename "$sdir")
    W="$OUT/$rc/$scen"; mkdir -p "$W/p" "$W/cmp"
    git -C "$REPO" show "$cc:rust/differential/$rc/$scen.json" > "$W/$scen.json" 2>/dev/null || { printf '%s\t%s\t%s\t%s\tno-scenario\t-\t-\t-\n' $rc $cc $scen $cc >> "$SUM"; continue; }
    ssha=$(shasum -a 256 "$W/$scen.json" | cut -c1-12)
    "$BIN" predict "$W/$scen.json" "$W/p" runs=20 > "$W/p/predict.log" 2>&1
    pr=$(cmp -s "$W/p/$scen-prediction.json" "$sdir/p/$scen-prediction.json" && echo same || echo DIFFERS)
    obs=$(ls "$OBS/$ver/$scen"/run-*/observation.json 2>/dev/null)
    if [ -n "$obs" ]; then
      "$BIN" compare "$sdir/p/$scen-prediction.json" $obs "$W/cmp" > "$W/cmp/compare.log" 2>&1
      dj=$(cmp -s "$W/cmp/$scen-differential.json" "$sdir/cmp/$scen-differential.json" && echo same || echo DIFFERS)
      dc=$(cmp -s "$W/cmp/$scen-differential.csv" "$sdir/cmp/$scen-differential.csv" && echo same || echo DIFFERS)
    else dj=no-observations; dc=no-observations; fi
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' $rc $cc $scen $cc $ssha $pr $dj $dc >> "$SUM"
  done
done
cut -f1,6,7,8 "$SUM" | tail -n +2 | sort | uniq -c
