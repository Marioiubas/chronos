---
title: "2026-12-20 — The owner's answers to Q4 and Q5, and the harness's CI artifacts"
type: journal
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# 2026-12-20 — The owner's answers to Q4 and Q5, and the harness's CI artifacts

## Intent

The owner answered ADR-0052's last two questions.

- **Q4.** Regression contracts need independent review. A draft pull request
  may carry a failing test under a test-first workflow.
- **Q5.** The harness's CI keeps observation files as artifacts, on success
  and on failure, in a bundle with the contents the owner listed.

## Changes and rationale

- **ADR-0052.** The answers are recorded as given, and both questions are
  marked answered. The Q4 roles amend §7:
  - Chronos owns the scenario, the reproduction, the invariant and the
    minimisation;
  - the maintainer reviews intended behaviour;
  - CodeProof verifies independently;
  - the owner resolves disputed semantics.
- **Q5 implementation.** On the draft pull request Marioiubas/computemesh#16,
  commit `cfa120d`:
  - **The workflow.** `.github/workflows/differential.yml` is a separate
    workflow, so the main CI stays as it was. It runs on pull requests that
    touch the harness or the code, and on demand. It checks out the pull
    request's own head commit, not the merge commit, so the recorded harness
    revision is a real commit. It uses full history, so the pinned-revision
    check works.
  - **The bundle.** `tests/differential/ci-bundle.sh` completes it after the
    harness. The bundle is uploaded with `if: always()` for 90 days.
  - **Honest gaps.** The bundle's README says what does not apply to a real
    run: there is no seed, and no regression contract exists yet. Verdicts come
    from Chronos.
- **No ComputeMesh source change.** Only the harness directory and a new
  workflow file changed.

## Verification

- **Locally.** The whole bundle flow ran with one run per scenario: 5 tests
  passed in 188.31 s, and `sha256sum -c SHA256SUMS` passed.
- **The failure path.** It was checked with a simulated exit status of 101
  and no observations. The bundle was still complete, and its checksums
  verified.
- **The workflow** parses as YAML.
- **CI on the pull request, at `cfa120d`.** All six checks passed, including
  the new `differential` job (11:05–11:12 UTC, workflow run 50617014354).
- **The artifact.** `differential-50617014354-1` was uploaded, 25,479 bytes,
  and expires on 2027-03-20. I downloaded it and checked it:
  - `sha256sum -c SHA256SUMS` passed;
  - `environment.json` names harness `cfa120d` and system `4108eea`, so the
    pinned-revision check worked with the full checkout;
  - it holds five observation files and the logs.
- **A second host, as a check only (not committed data).** I compared the
  artifact's five observations with Chronos predictions in scratch. The
  runner's kernel is `7.0.0-1024-azure`.
  - Every scenario agreed: 55 agree, 1 reproduced (H4), 0 discrepancies.
  - This is one run each on a second host. It supports, but does not extend,
    EXP-0051.

## AI assistance

Claude (an AI assistant) recorded the answers and wrote the workflow and the
bundle script. Their review and the pull request's merge stay with the owner.
