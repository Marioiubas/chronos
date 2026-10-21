---
title: "Rehearsal checklist"
type: reference
status: accepted
created: 2026-10-20
updated: 2026-10-21
tags: [chronos]
---

# Rehearsal checklist

For the student, before the presentation. Tick items in a copy; this file stays a
template.

## Content (a week before)

- [ ] Check the course's rules: length, required sections, AI-assistance
      disclosure, and whether a live demo is allowed.
- [ ] Rewrite each slide of the [deck outline](presentation-outline.md) in your
      own words; cut what you cannot explain.
- [ ] Write slide 15 (AI assistance and your role) yourself.
- [ ] For every number on a slide, open its source (experiment record, dataset,
      or `verify` output) and confirm it.
- [ ] Answer every [defense question](defense-questions.md) aloud, without notes,
      pointing at the code or test that supports the answer. Mark the ones you
      could not answer, and study those first
      ([study plan](../03-java-oop/study-plan.md)).
- [ ] Be ready to say what is **not** shown: PreVote is opt-in and there is no
      CheckQuorum; no membership changes or snapshots; ticks are not seconds;
      finite seeded runs are evidence, not proof.

## Machine (the day before, and again on the day)

- [ ] `java -version` reports 25 or newer, and `javac` exists (full JDK).
- [ ] `java tools/Chronos.java verify` ends with
      `PASS: complete JDK-only verification`.
- [ ] Regenerate the [figures](figures.md), check that the CSV rows still equal
      the committed datasets, and open every PNG once.
- [ ] Open the laboratory on the projector or at its resolution, and check the
      font size (try `-Dsun.java2d.uiScale=2`).
- [ ] Run the [live demo](live-demo.md) start to finish twice; time it (target:
      under four minutes).
- [ ] Copy the figures and slides to a second place (a USB stick or another
      laptop). Nothing needs the network.
- [ ] Turn off notifications, close unrelated windows, and enlarge the
      terminal font.

## Delivery (a full run-through)

- [ ] Time the whole talk; target about 20 minutes, leaving room for questions.
- [ ] Practice the fallback: present slides 8–9 from the PNGs and the terminal
      replay alone.
- [ ] Practice one sentence for "what would you do next?" (for example,
      CheckQuorum, tested on the cut-off leader that still accepts commands).

[Deck outline](presentation-outline.md) · [Live demo](live-demo.md) ·
[Figures](figures.md)
