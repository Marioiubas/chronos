---
title: "Sixth request for the NeuralSurgeon session: the end of a run, a late error, and the command line"
type: reference
status: verified
created: 2026-12-28
updated: 2026-12-28
tags: [chronos]
---

# Sixth request for the NeuralSurgeon session: the end of a run, a late error, and the command line

**Repaired at `afa2700`, and the repairs hold on Linux** ([EXP-0101](EXP-0101-neuralsurgeon-last-steps-linux.md)). The text below is as it was sent.

**For the owner to paste,** the whole block. It is small and not urgent. The evidence is in [EXP-0099](EXP-0099-neuralsurgeon-settled-model.md) and in the [correction of EXP-0098](EXP-0098-neuralsurgeon-findings-file-linux.md#correction). T18 and T19 were found by an [AI review](ai-review-neuralsurgeon-settled-model.md).

```text
Sixth request from the Chronos session, for NeuralSurgeon. T15 and T16 are repaired. Three small things are left, T17 to T19. None is urgent. T19 is the one that matters most: it lets a check pass a run with a NaN.

T15 AND T16 HOLD ON LINUX
Tested: 1c74c4f, your main.
- Your suite: 501 passed, 0 failed with torch 2.16; 445 passed, 0 failed with torch 2.1 (without test_integrations). ruff, mypy and the zoo pass.
- Every order in which the end of a run and an analysis can take their steps, 12,514 of them: no finished run ends with findings of a part. Two real processes: 0 of 569; before it was 9 of 379.

T17. A run removes its heartbeat before it is finished.
- Session.close() calls surgeon.close(), which removes control/live.json, and writes the last meta.json later. An analysis that looks in between sees `running` and no heartbeat, takes the run for a dead one, and saves findings of a part.
- The run removes that file, but only after its last meta.json. For a moment the status is ok beside findings of a part. If one of the two is killed in that moment, it stays so. FORMAT.md says that next to ok or error, findings.json is about the whole run.
- How likely: 1.3 ms without a heartbeat before the last meta.json, and 0.02 ms from there to the end of close() (medians of 150 small runs). I have seen it only when the steps were let go one at a time, never with two real processes.
- One way: surgeon.close() leaves live.json, and Session.close() removes it after the last meta.json and findings.json.
- What that does not change: a run whose last step was more than 15 seconds ago has no fresh heartbeat. There the moment stays. A sentence in FORMAT.md is enough for that.

T18. An error within the first two iterations can resume with the wrong learning rate, and nothing says so.
- It happens if the error comes after optimizer.step() and after another forward pass, and before scheduler.step(): a prediction in training mode, say. _went_on is then set, so the error counts as one of the next iteration. With fewer than two complete iterations nothing tells, and nothing is said. After three steps it warns.
- Seen: last step 0 or 1, cosine, warm-up and StepLR: 6 of 6 resumed wrongly without a warning. The README says this of `break`, and not of an error.
- One way: in _unfinished, an exception with nothing to tell is `unknown` also when fewer than two iterations were complete (t.seen < 2). Not at any length: your tests for loops that step once per epoch or only in a warm-up rightly want silence.
- For the README only: it says that an error after optimizer.step() gets the missing step made. After such a late error of three steps or more you only warn, which is the careful choice, because the loop may have stopped calling its scheduler. Then the README should say so. It should also say that one or two steps are too few after stop, max_steps and an error too; now it says "at least twice" only of `break`.
- For the README only: Ctrl-C inside scheduler.step(), when it has counted and not yet set the rate, is silent at any length. The moment is so short that a sentence is enough.

T19. `neuralsurgeon analyze` can pass a run that has a NaN.
- If the run ends between analyze() and the look at the heartbeat in _cmd_analyze, the command prints "no problems found" about a part, exits 0 even with --fail-on, and does not say that it is a part. findings.json is right, and the same command a moment later exits 1.
- A run without a heartbeat for 15 seconds (killed or busy) is analyzed without a word that the findings are about its steps so far.
- One way: _cmd_analyze reads the status before and after. If the run ended in between, it analyzes again; if it still says `running`, it says so.
- The same for analyze(Run) with a Run opened while it was going on: it returns findings about the part. That may be right, as you decided it for T15; then the docstring should say it.

TRIED ON A COPY
All three ways together: the tests below pass, and your suite has 501 passed, 3 skipped with torch 2.16. ruff is clean. The change to cli.py is only a sketch.

WORK LIKE THIS
A new branch from main and a draft pull request. Your CONTRIBUTING.md applies. Do not merge; the owner does. Tell the owner the last commit; Chronos then tests it on Linux. The tests fail at 1c74c4f, except T18 with last = 5.

THE TEST FOR T17

import json

import torch

import neuralsurgeon as ns


def test_t17_an_analysis_during_the_end_of_a_run_leaves_nothing_beside_ok(tmp_path, monkeypatch):
    torch.manual_seed(0)
    m = torch.nn.Sequential(torch.nn.Linear(4, 8), torch.nn.Tanh(), torch.nn.Linear(8, 1))
    o = torch.optim.SGD(m.parameters(), lr=0.01)
    s = ns.Session(m, o, run="r", runs_dir=tmp_path, flush_every=10, verbose=False).start()
    path, seen = tmp_path / "r", []
    write_json = s._writer.write_json

    def write(name, data):
        last = name == "meta.json" and data["status"] == "ok"
        if last:
            ns.analyze(path)  # by someone else, just before the last meta.json
        write_json(name, data)
        if last:  # what a reader finds now, and for good if the run is killed here
            seen.append((json.loads((path / "meta.json").read_text())["status"], (path / "findings.json").exists()))

    monkeypatch.setattr(s._writer, "write_json", write)
    for k in range(30):
        x = torch.randn(16, 4, generator=torch.Generator().manual_seed(k))
        o.zero_grad()
        ((m(x) - x.sum(1, keepdim=True)) ** 2).mean().backward()
        o.step()
    s.close()
    assert seen == [("ok", False)]

THE TESTS FOR T18 AND T19

import json
import warnings

import pytest
import torch

import neuralsurgeon as ns
from neuralsurgeon import cli


def make():
    torch.manual_seed(0)
    m = torch.nn.Sequential(torch.nn.Linear(4, 8), torch.nn.Tanh(), torch.nn.Linear(8, 1))
    return m, torch.optim.SGD(m.parameters(), lr=0.1)


def step(m, o, k, bad=False):
    x = torch.randn(16, 4, generator=torch.Generator().manual_seed(k))
    o.zero_grad()
    loss = ((m(x) - x.sum(1, keepdim=True)) ** 2).mean()
    (loss * float("nan") if bad else loss).backward()
    o.step()


@pytest.mark.parametrize("last", [0, 1, 5])
def test_t18_an_error_after_another_forward_pass_is_exact_or_warns(tmp_path, last):
    m, o = make()
    s = torch.optim.lr_scheduler.CosineAnnealingLR(o, 30)
    with pytest.raises(RuntimeError), ns.inspect(
        m, o, run="r", runs_dir=tmp_path, snapshot_every=1, verbose=False, state={"s": s}
    ):
        for k in range(10):
            step(m, o, k)
            if k == last:
                m(torch.zeros(1, 4))  # a prediction, say, in which the user's own code fails
                raise RuntimeError
            s.step()
    m, o = make()
    s = torch.optim.lr_scheduler.CosineAnnealingLR(o, 30)
    with warnings.catch_warnings(record=True) as said:
        warnings.simplefilter("always")
        ns.open(tmp_path / "r").load_snapshot(model=m, optimizers=o, state={"s": s})
    assert s.last_epoch == last + 1 or said


def test_t19_the_command_line_does_not_pass_a_run_that_ended_meanwhile(tmp_path, monkeypatch, capsys):
    m, o = make()
    s = ns.Session(m, o, run="r", runs_dir=tmp_path, flush_every=10, verbose=False).start()
    for k in range(20):
        step(m, o, k)
    analyze = cli.analyze

    def and_then_it_ends(path, *a, **kw):
        findings = analyze(path, *a, **kw)
        if not s._closed:
            step(m, o, 20, bad=True)
            s.close()
        return findings

    monkeypatch.setattr(cli, "analyze", and_then_it_ends)
    code = cli.main(["analyze", str(tmp_path / "r"), "--fail-on", "error"])
    assert json.loads((tmp_path / "r" / "meta.json").read_text())["status"] == "ok"
    assert code == 1 and "no problems found" not in capsys.readouterr().out
```
