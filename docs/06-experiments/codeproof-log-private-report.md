---
title: "Private report to CodeProof's maintainer: the transparency log (never sent)"
type: reference
status: superseded
created: 2026-12-23
updated: 2026-12-23
tags: [chronos]
---

# Private report to CodeProof's maintainer: the transparency log (never sent)

**Never sent.** On 2026-12-23 the owner, who also owns CodeProof, dropped this step and asked for a public draft pull request with the
harness instead: [codeproof#63](https://github.com/Marioiubas/codeproof/pull/63). It says what this report says. The text below is kept as it was.

**Before that:** The owner sends it, through GitHub's private security advisory form on the CodeProof repository, as CodeProof's
`docs/SECURITY_REVIEW.md` asks. **CodeProof is public: do not paste it into an issue or a pull request.** The text to
send starts below the line.

---

**Subject: the transparency log can become invalid or unreadable after an append that reported success**

Three ordinary events damage a log written with `codeproof audit append` or `gate --log`. After each one, every later
append is refused until somebody edits the log by hand. Version: `main` at `17f32201b9972f4e4c2ec7331f5786f0f3831b12` (1.0.0-rc.5), built
with `cargo build --release --locked`, Linux x86_64.

**Impact.** The audit trail is lost and gates that use `--log` are blocked. I saw no gate accept something it
should have refused, and no signature or hash was broken. By your severity list this looks medium at most. It needs no attacker.

| | Event | What happens | Seen |
|---|---|---|---|
| 1 | The clock reads earlier than at the last entry, by one second or more, and somebody appends | The append exits 0. `verify-log` then says `INVALID`, and every append exits 2 | 7 of 7 with 60 s, 1 of 1 with 1 s |
| 2 | A writer is killed after writing its entry and before the newline | `verify-log` still exits 0. The next append exits 0 but writes on the same line. The log can then no longer be read | 7 of 7 |
| 3 | Two writers take over the same dead writer's lock, and one is delayed before removing it | It removes the other's live lock. Both exit 0 as entry 1. The log is `INVALID` | 7 of 7 with a delay |

Number 3 is the residual that your threat model lists as not reproduced in 300 trials. The delays below make it happen
every time. I do not know how likely it is without them.

A related case: half an entry at the end of the file, made by cutting the file, also stops every append. I found no command that repairs a log.

**Reproduce** (a scratch directory; needs `gcc` and `strace`):

```sh
cat > clk.c <<'C'
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdlib.h>
#include <time.h>
int clock_gettime(clockid_t c, struct timespec *t) {
  static int (*r)(clockid_t, struct timespec *);
  if (!r) r = dlsym(RTLD_NEXT, "clock_gettime");
  int x = r(c, t);
  char *o = getenv("CLK_OFF");
  if (c == CLOCK_REALTIME && o) t->tv_sec += atoi(o);
  return x;
}
C
gcc -shared -fPIC -o clk.so clk.c -ldl
echo '{"n":1}' > r.json
add() { codeproof audit append "$1" --kind policy r.json; echo "exit $?"; }

# 1. The clock goes back 60 s.
add 1.jsonl
CLK_OFF=-60 LD_PRELOAD=$PWD/clk.so codeproof audit append 1.jsonl --kind policy r.json   # exit 0
codeproof audit verify-log 1.jsonl                                                       # exit 1, INVALID
add 1.jsonl                                                                              # exit 2

# 2. Killed at the second write to the log, which is the newline.
add 2.jsonl
strace -f -o /dev/null -P 2.jsonl -e trace=write \
  -e inject=write:error=EIO:signal=SIGKILL:when=2 codeproof audit append 2.jsonl --kind policy r.json
codeproof audit verify-log 2.jsonl                                                       # exit 0
add 2.jsonl                                                                              # exit 0
codeproof audit verify-log 2.jsonl                                                       # exit 2

# 3. A dead writer's lock, then two takeovers. B waits 1.5 s before it removes the lock.
add 3.jsonl
strace -f -o /dev/null -P 3.jsonl -e trace=write \
  -e inject=write:error=EIO:signal=SIGKILL:when=1 codeproof audit append 3.jsonl --kind policy r.json
strace -f -o /dev/null -e trace=unlink -e inject=unlink:delay_enter=1500000:when=1 \
  codeproof audit append 3.jsonl --kind policy r.json &
sleep 0.6
strace -f -o /dev/null -P 3.jsonl -e trace=write -e inject=write:delay_enter=3000000:when=1 \
  codeproof audit append 3.jsonl --kind policy r.json
wait
codeproof audit verify-log 3.jsonl                                                       # exit 1, INVALID
```

**Read in the source, not run.** After number 2 the next writer may be a gate. It would then exit 0 although its
decision cannot be read back. And an append checks revoked keys again under the lock, but not layer serials, so two gates at once
might log an older policy layer after a newer one.

**Questions.**

1. Should an append refuse when its clock is behind the last entry, or should the log accept equal or earlier times?
2. Should an append check that the file ends with a newline before it writes?
3. Is a log that needs a repair by hand after a crash the intended behaviour?
4. May a regression test for these three be proposed as a draft pull request, and when may they be discussed in public?

These were found with an AI assistant (Claude) while designing a test campaign, and nobody else has reviewed them.
