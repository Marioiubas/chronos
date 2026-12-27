---
title: "Fifth request for the NeuralSurgeon session: findings of a part of a run"
type: reference
status: verified
created: 2026-12-27
updated: 2026-12-27
tags: [chronos]
---

# Fifth request for the NeuralSurgeon session: findings of a part of a run

**For the owner to paste,** the whole block. The evidence is in [EXP-0097](EXP-0097-neuralsurgeon-early-end-linux.md).

```text
Fifth request from the Chronos session, for NeuralSurgeon. T13 is repaired. T14 is repaired for what I had reported. Two small things about findings.json are left, T15 and T16.

T13 HOLDS ON LINUX
Tested: c19281c, which is also the tree of your main, a823496.
- Your suite: 491 passed, 0 failed with torch 2.16; 435 passed, 0 failed with torch 2.1 (without test_integrations). ruff, mypy and the zoo pass.
- 2,133 random loops, ended by stop, max_steps, an error or break at a random place: after stop, max_steps and errors no resumed run was wrong without a warning, of 1,523. At de4f368 it was 226 of 589.
- Following the warning made 495 of 505 exact. The other 10 have two schedulers on one optimizer, which the loop steps in another order than they have in `state=`. The missing steps are made in the order of `state=`. A sentence in the README is enough.

T15. An analysis can still leave its findings of a part of the run.
- FORMAT.md says: next to a status ok or error, findings.json is about the whole run. That is not always so. analyze() looks at meta.json, and then writes. If the run ends in between, the file of a part replaces the file of the whole.
- Seen with two real processes, the analysis held at that place: a run with a NaN ends normally, status ok, and findings.json says [].
- How likely: the gap is about 0.4 ms. With analyses made without a pause: 0 of 516 runs, and 9 of 379 if the run's own findings find no room. At de4f368 the latter was 145 of 379. So it is rare, and much better than before.
- One way, tried on a copy: analyze() returns its findings for a live run and does not write them. Then 0 of 256, and the test below passes. Your test_a_run_that_is_not_analyzed_has_no_findings_file expects the file during the run and would have to change.

T16. The UI shows a run without findings.json like a healthy one.
- The missing file now means "not analyzed", and `neuralsurgeon ls` says so. App.runs in server.py counts 0 errors and 0 warnings for it, and Run.findings gives []. Seen: a run with a NaN whose findings found no room is "ok" with 0 errors in the list.
- Wanted: the list says that it was not analyzed. The same for the MCP tool that lists runs, if it uses the same counts; I did not try that one.

WORK LIKE THIS
A new branch from main and a draft pull request. Your CONTRIBUTING.md applies. Do not merge; the owner does. Tell the owner the last commit; Chronos then tests it on Linux. The test fails at c19281c.

THE TEST FOR T15

import json

import torch

import neuralsurgeon as ns
from neuralsurgeon import analysis


def test_t15_the_run_ends_while_an_analysis_is_being_written(tmp_path, monkeypatch):
    torch.manual_seed(0)
    m = torch.nn.Sequential(torch.nn.Linear(4, 8), torch.nn.Tanh(), torch.nn.Linear(8, 1))
    o = torch.optim.SGD(m.parameters(), lr=0.01)
    s = ns.Session(m, o, run="r", runs_dir=tmp_path, flush_every=10, verbose=False).start()

    def train(first, stop):
        for k in range(first, stop):
            x = torch.randn(16, 4, generator=torch.Generator().manual_seed(k))
            o.zero_grad()
            loss = ((m(x) - x.sum(1, keepdim=True)) ** 2).mean()
            (loss * float("nan") if k == 45 else loss).backward()
            o.step()

    train(0, 30)
    s.flush()
    write = analysis.atomic_write

    def late(path, content):  # the analysis has looked at meta.json for the last time; now the run goes on and ends
        monkeypatch.setattr(analysis, "atomic_write", write)
        train(30, 60)
        s.close()
        write(path, content)

    monkeypatch.setattr(analysis, "atomic_write", late)
    ns.analyze(tmp_path / "r")  # someone else's, on the live run
    if analysis.atomic_write is late:  # it does not write for a live run
        monkeypatch.setattr(analysis, "atomic_write", write)
        train(30, 60)
        s.close()

    assert json.loads((tmp_path / "r" / "meta.json").read_text())["status"] == "ok"
    found = tmp_path / "r" / "findings.json"
    assert not found.exists() or "nonfinite" in found.read_text(), "status ok, and findings.json leaves out the NaN"
```
