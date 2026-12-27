---
title: "Second request for the NeuralSurgeon session: two optimizers"
type: reference
status: verified
created: 2026-12-27
updated: 2026-12-27
tags: [chronos]
---

# Second request for the NeuralSurgeon session: two optimizers

**For the owner to paste,** the whole block. The evidence is in [EXP-0093](EXP-0093-neuralsurgeon-repair-linux.md).

```text
Second request from the Chronos session, for NeuralSurgeon. The repairs hold. One new fault, T10, and two sentences for the documentation.

YOUR REPAIRS HOLD ON LINUX
Tested: 563ab3f, 55b9143, and both merged together (no conflict; the merge was only local).
- Suites with torch 2.16: 265, 725 and 770 passed, 0 failed. With torch 2.1.2, NumPy 1.24 and pyarrow 14, 563ab3f: 220 passed, 0 failed.
  ruff and mypy are clean on both. The zoo passes at 563ab3f, 35 of 35, and 32 of 32 with torch 2.1.
- T1: 15 kinds of schedule resume exactly from each of 28 snapshots, with both torch versions. 48 of 48 random kills resume exactly.
- T3: a real full disk in the middle, at the end and from the start, with snapshots and with events: the training always ended normally, and no
  run with lost data came out as healthy.
- T4: 0 of 42 starts shared a directory. T5: 0 of 36 failed or got a wrong version; a process killed while it holds the lock blocks nobody.
- T8: 5 of 5 real kills can be repeated. T9: 60 random sequences of promotions and rollbacks, all as expected.
- Replacing my T9 test, because promote() changed, was right.
Not done here: a GPU, macOS, several ranks beyond your own tests, your CI (I have no access to it), and a review by another agent.

T10. A snapshot of a training with two optimizers is half a step, and nothing says so. Older than your repair.
- Seen at 6f4e202 and at 563ab3f: optimizers A and B, both step in each iteration, no scheduler. Resuming is not exact from 28 of 28 snapshots.
  The snapshot of step 10 has A's weights from after step 10 and B's from after step 9. load_snapshot gives no warning. verify() does say diverged.
- Cause, as I read it: the step ends inside the step() of the first optimizer, and the snapshot is taken there, before B has stepped.
- Wanted: resuming is exact, or the user is told that it is not. How is yours to decide; I have not tried a repair. Two ways I see: take the
  snapshot after the last optimizer has stepped, which needs a rule for optimizers that do not step each time, as in a GAN; or warn when
  snapshots are on and there is more than one optimizer, and say it in the README next to "steps are counted on the first optimizer".
- The test below fails at 563ab3f. It accepts either way.

TWO SENTENCES FOR THE DOCUMENTATION, no code needed
- If scheduler.step() is called before optimizer.step(), resuming is not exact (28 of 28). PyTorch warns about that order too.
- Settings changed by hand after optimizer.step(), such as the weight decay, are only in the snapshot when state= is used.

WORK LIKE THIS
A new branch and a draft pull request, or one more commit on pull request 12 if the owner has not merged it yet. Your CONTRIBUTING.md applies. Do not
merge; the owner does. Tell the owner the last commit; Chronos then tests it on Linux.

THE TEST

import warnings

import torch
import torch.nn.functional as F

import neuralsurgeon as ns


def setup():
    torch.manual_seed(1)
    m = torch.nn.Sequential(torch.nn.Linear(16, 64), torch.nn.ReLU(), torch.nn.Linear(64, 4))
    return m, [torch.optim.AdamW(m[0].parameters(), lr=1e-3), torch.optim.SGD(m[2].parameters(), lr=1e-2)]


def train(m, opts, first, stop):
    for k in range(first, stop):
        x = torch.randn(32, 16, generator=torch.Generator().manual_seed(1000 + k))
        loss = F.cross_entropy(m(x), (x[:, 0] > 0).long())
        for o in opts:
            o.zero_grad()
        loss.backward()
        for o in opts:
            o.step()


def test_t10_resuming_with_two_optimizers_is_exact_or_says_that_it_is_not(tmp_path):
    with warnings.catch_warnings(record=True) as told:
        warnings.simplefilter("always")
        m, opts = setup()
        with ns.inspect(m, opts, run="r", runs_dir=tmp_path, snapshot_every=5, keep_snapshots=99, verbose=False):
            train(m, opts, 0, 20)
        want = [p.clone() for p in m.parameters()]
        m, opts = setup()
        ns.open(tmp_path / "r").load_snapshot(10, model=m, optimizers=opts)
        train(m, opts, 11, 20)
    exact = all(torch.equal(a, b) for a, b in zip(m.parameters(), want))
    assert exact or any("optimizer" in str(w.message) for w in told)
```
