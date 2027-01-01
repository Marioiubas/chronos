#!/bin/bash
# takeover-trials.sh CODEPROOF N together|waiting|repaired : how often do two writers damage a log when they take over one dead
# writer's lock? The program is started as it is: nothing is loaded into it and nothing is delayed.
#   together: the lock's writer is dead, then two appends start.
#   repaired: as together, and the lock file is one that 1.0.0-rc.8 or later left: it says that the system's lock counts.
#   waiting:  two appends wait for a live writer's lock, then that writer is killed.
b=$1 n=$2 how=$3; d=$(mktemp -d); echo '{"n":1}' > "$d/r.json"
export HOSTNAME=trial
ns=$(readlink /proc/self/ns/pid)
[ "$how" = repaired ] && by=" os-lock ThreadId(1)"
for ((i = 1; i <= n; i++)); do
  l=$d/$i.jsonl
  "$b" audit append "$l" --kind policy "$d/r.json" > /dev/null 2>&1 || exit 9
  sleep 100 & w=$!
  echo "$w trial 2026-01-01T00:00:00Z $ns$by" > "$l.lock"
  [ "$how" != waiting ] && { kill -9 $w; wait $w; } 2> /dev/null
  "$b" audit append "$l" --kind policy "$d/r.json" > /dev/null 2>"$d/1.err" & p=$!
  "$b" audit append "$l" --kind policy "$d/r.json" > /dev/null 2>"$d/2.err" & q=$!
  [ "$how" = waiting ] && { sleep 0.05$((RANDOM % 10)); kill -9 $w; wait $w; } 2> /dev/null
  wait $p; x=$?; wait $q; y=$?
  t=$(cat "$d/1.err" "$d/2.err" | grep -c '^taking over')
  "$b" audit verify-log "$l" > /dev/null 2>&1; echo "exits $x $y, $t took over, verify-log $?"
  rm -f "$l" "$l.lock"
done 2> /dev/null | sort | uniq -c
rm -r "${d:?}"
