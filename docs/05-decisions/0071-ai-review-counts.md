---
title: "ADR-0071 — An AI review counts as an independent review, in all repositories"
type: adr
status: accepted
created: 2026-12-24
updated: 2026-12-24
tags: [chronos]
---

# ADR-0071 — An AI review counts as an independent review, in all repositories

**Status: accepted** 2026-12-24 by the owner: "no human review is needed, ai review is treated equally as good", and then "yes and to all repos".

## Context

Several ADRs ask for an independent review by a person who wrote neither side. None has happened, and no such person is named. So the reviews of the ComputeMesh, CodeProof and
Sandbox campaigns stayed open.

## Decision

**An independent review may be done by an AI agent. It counts as much as one by a person, and no human review is needed besides it.** This holds for every campaign of Chronos, in
every repository it tests.

A review counts when:

1. **The reviewer wrote neither side.** It is a separate agent that starts without the author's conversation. An agent never accepts its own work.
2. **It gets the code and the evidence, not the author's conclusion.**
3. **Its record says** that an AI did it, which commit it read, what it ran, what it did not check, and what it found.
4. **Its findings are answered:** repaired, or refused with a reason. The owner settles disputes.

### What it replaces

| Where | Before | Now |
|---|---|---|
| [ADR-0052](0052-computemesh-real-system-differential.md) Q4, and the ADRs that build on it | An independent review of regression contracts, never by the author's own agent | The same, and an AI agent of its own is enough |
| [ADR-0069](0069-codeproof-log-campaign.md), question 4 | A person who wrote neither side | An AI agent that wrote neither side |
| [ADR-0070](0070-sandbox-authority-campaign.md), answer 5 | A person who wrote neither side | The same |

Older records stay as they were written. Where they say that a review by a person is outstanding, this ADR applies.

### What it does not do

- **It turns no AI review into a human one.** No record, ledger or pull request may say or suggest that a person reviewed something when an AI did.
- **It changes no file in another repository.** Some have rules of their own that name people. Each has to be changed there, on the owner's word:

| Repository | Its own rule, as read on 2026-12-24 |
|---|---|
| AegisQ | A ledger of *human* reviews by named people, for the gates P0a, P0b, G-CRYPTO and G-SEC. IntelligenceOS says that an agent must not record one |
| Sandbox | An external security review, for example of the prototypes in its ADR-074 |
| CodeProof | An LLM judge counts only as far as it agrees with human labels. This is about evidence that users bring, not about reviews of CodeProof |
| IntelligenceOS | The owner signs the pins, and an independent reviewer runs the acceptance suite |

- **It allows no merge, release or deployment,** and moves no pin.
- **It changes no kind of evidence.** A simulated result stays simulated, whoever reviews it.

## Alternatives

- **Keep the review by a person.** Stronger, because a person does not share the author's blind spots. But nobody is named, so in practice there would be no review.
- **AI reviews only for some repositories.** Decided against by the owner.

## Consequences

- The open reviews can be done now.
- **The main risk:** author and reviewer are both language models, perhaps the same one. They can miss the same thing. The conditions above lower that risk and do not remove it. It is highest for
  cryptography and for whether a sandbox can be escaped. For those, a person remains advisable, and AegisQ's own gates still ask for one.
- Anyone outside who asks "who reviewed this?" gets the true answer: an AI.

## AI assistance

Written by Claude Code from the owner's decision. The student should be able to explain why a second reader helps, and why two readers with the same training are worth less than two.
