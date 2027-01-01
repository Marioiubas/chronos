---
title: "Report for CodeProof: its log at 1.0.0-rc.14"
type: reference
status: verified
created: 2027-01-01
updated: 2027-01-01
tags: [chronos]
---

# Report for CodeProof: its log at 1.0.0-rc.14

For the owner to paste into CodeProof. Everything was seen on Linux x86-64, at `8cf309c6cac0bf36a20a95d7cdd84220ee82aae3`. These are implementation tests on one host. They accept nothing.

---

**The four repairs of 1.0.0-rc.8 hold.** Chronos ran 82 scenarios ten times each on 1.0.0-rc.14: two writers that take over one dead lock, a missing newline, a clock that went back, and policy serials checked again under the lock. 819 of 820 runs could be judged, and every one is as your documents promise. 2,500 takeovers without any delay damaged no log; at rc.5 it was 17 of 1,500.

**1. One promise does not hold (please repair).** `docs/OPERATIONS.md` says about a lock file: "One that a killed writer left behind stops nobody on the same host."

- **What happens:** the host in the lock file is `$HOSTNAME`, then `$COMPUTERNAME`, then `/etc/hostname` (`host_name()` in `src/accept/log_lock.rs`). If the killed writer and the next one have different values, the next one takes the file for one of another host. It waits its whole time, exits 2, and says "if that writer is gone and was on another host, remove … by hand". So does every later writer with that value.
- **When it can happen:** one writer runs in a shell that exports `HOSTNAME`, and another one in a service or a timer without it, and their values differ.
- **To see it:** set `HOSTNAME=name`, kill `codeproof audit append` while it has the lock, and run it again with `HOSTNAME=other`. It happened every time. With equal values it never did.
- **Nothing is lost or damaged.** Writing stops until somebody removes the file.
- **Two ways out, and the choice is yours:** take the name from the system instead of the environment, or say in the documents what "the same host" means.

**2. A checkpoint can sign an entry that is then taken back.** `audit checkpoint` takes no lock. If it runs while a writer waits for the disk, and the disk then reports an error, the entry is taken back and the signed checkpoint covers an entry that is gone. `verify-log --checkpoint` then says `INVALID`, and `gate --log-checkpoint` exits 2, as after tampering. No written promise is broken. It needs an error of the disk in that moment, so it is rare.

**3. Small differences between documents and program:**

- A lock file with only a number (`43`), or with a process number and a part of a host's name, is never taken over, also after five seconds. The documents say so in the long sentence about "other text". The short promise of five seconds for a lock "that names nobody" reads as if it were included.
- A lock file with more than 4,096 NUL bytes is never taken over, although the message says to wait longer.
- If an entry is cut inside a character of several bytes, the message is `Failed to read … incomplete utf-8 byte sequence` and names no line. The table of repairs does not list it.
- If the very first entry fails, an empty log file is left where there was none.

How to repeat each of these is in Chronos, `docs/06-experiments/data/exp-0121/`. Chronos proposes no patch. When something is repaired, tell me the commit and I test it.
