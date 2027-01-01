#!/bin/bash
# host-name-trials.sh CODEPROOF N : does a dead writer's lock stop another writer on the same machine when HOSTNAME differs?
# The program is started as it is. An append is killed (SIGKILL) as soon as its lock file holds its whole name. Then a
# second append starts, with the same HOSTNAME, with another one, or with none. Each writer waits 7 s at most.
b=$1 n=$2; d=$(mktemp -d); echo '{"n":1}' > "$d/r.json"; export CODEPROOF_LOG_LOCK_WAIT_SECS=7
with() { local h=$1; shift; if [ "$h" = - ]; then exec env -u HOSTNAME "$@"; else HOSTNAME=$h exec "$@"; fi; }
for pair in "name name" "- -" "name -" "- name" "name other"; do
  set -- $pair
  for ((i = 1; i <= n; i++)); do
    l=$d/log.jsonl; rm -f "$l" "$l.lock"
    (with "$1" "$b" audit append "$l" --kind policy "$d/r.json") > /dev/null 2>&1 || exit 9
    for ((k = 0; k < 3000; k++)); do
      with "$1" "$b" audit append "$l" --kind policy "$d/r.json" > /dev/null 2>&1 & p=$!
      while kill -0 $p 2> /dev/null && ! grep -qs os-lock "$l.lock"; do :; done
      kill -9 $p; wait $p
      grep -qs os-lock "$l.lock" && break
    done 2> /dev/null
    [ -e "$l.lock" ] || { echo "no lock was left"; continue; }
    (with "$2" "$b" audit append "$l" --kind policy "$d/r.json") > /dev/null 2> "$d/err"; x=$?
    "$b" audit verify-log "$l" > /dev/null 2>&1; v=$?
    echo "killed writer HOSTNAME=$1, next writer HOSTNAME=$2: exit $x, verify-log $v"
  done
done | sort | uniq -c
sed "s|$d/||g" "$d/err"
rm -r "${d:?}"
