---
title: "Rehearsal checklist"
type: reference
status: accepted
created: 2026-10-20
updated: 2026-11-17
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
- [ ] Write slide 18 (AI assistance and your role) yourself.
- [ ] For every number on a slide, open its source (experiment record, dataset,
      or `verify` output) and confirm it.
- [ ] Work through the [core study path](../03-java-oop/core-study-path.md):
      explain each item aloud, then check it against its test.
- [ ] Answer every [defense question](defense-questions.md) aloud, without notes,
      pointing at the code or test that supports the answer. Mark the ones you
      could not answer, and study those first
      ([study plan](../03-java-oop/study-plan.md)).
- [ ] Be ready to say what is **not** shown (slide 17): every option is opt-in
      and measured only in its own scenarios; ticks are not seconds and records
      are not bytes; replay is promised only on the build that wrote the
      file; the window has run
      only under Xvfb; finite seeded runs are evidence, not proof.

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
- [ ] Practice one sentence for "what would you do next?" (for example, a
      server that rejoins safely after losing its disk, or replay across builds
      as a regression check).

[Deck outline](presentation-outline.md) · [Live demo](live-demo.md) ·
[Figures](figures.md)
