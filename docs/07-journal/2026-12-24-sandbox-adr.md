---
title: "2026-12-24 — An ADR for Sandbox and AegisQ"
type: journal
status: verified
created: 2026-12-24
updated: 2026-12-24
tags: [chronos]
---

# 2026-12-24 — An ADR for Sandbox and AegisQ

The owner asked for the second campaign's ADR of Phase 3.

- **Drafted.** [ADR-0070](../05-decisions/0070-sandbox-authority-campaign.md), proposed. Nothing is built.
- **AegisQ waits.** What the directive names there exists only as designs, and its own rules forbid gateway or vault code before two named people have reviewed them.
- **Sandbox does not.** I built it at `b5bd38c` and ran it by hand. A failed write or a killed daemon can leave its log saying "revoked" while the attempt runs
  on and succeeds. A renewal that reports an error can still extend the lease. An attempt can succeed without its last log row.
- **My first runs were wrong.** The sandbox hides `/tmp`, where I had put the broker, and later a path was too long for a socket. Twelve runs started nothing, and none of them counts.
- **Not published.** Sandbox is public, so how these results reach its maintainer is a question to the owner.
- **To explain.** Why "log first, then act" still has a gap between the two.

AI assistance: Claude read the sources, ran the trials and wrote the ADR and this page.
