---
title: "The Rust charts' bitmap font"
type: reference
status: accepted
created: 2026-12-18
updated: 2026-12-18
tags: [chronos]
---

# The Rust charts' bitmap font

The Rust port draws its charts' text with `chronos-bitmap-5x9/1`
([ADR-0042](../05-decisions/0042-rust-charts-and-provenance.md)), a bitmap font
in `rust/src/chart/font.rs`. The Java charts are unaffected: they use the
JDK's logical fonts through AWT.

## Origin and license

- **Origin.** The glyphs were drawn for Chronos, by the AI assistant during R26,
  as text grids of `#` (ink) and `.` (paper) in the source file. They were not
  traced, converted, or copied from any existing font, and no font file was
  read in making them.
- **License.** The font is original project material. It falls under the
  project's [LICENSE](../../LICENSE) notice, like the rest of the source: no
  open-source license is selected yet, and the owner may choose one. There is
  no third-party license to track, so
  [THIRD_PARTY_NOTICES.md](../../THIRD_PARTY_NOTICES.md) is unchanged.
- **Host fonts.** None are read at run time. The same program draws the same
  pixels on any machine, which the golden digests in
  `rust/src/chart/golden_tests.rs` check.

## Design

| Property | Value |
|---|---|
| Cell | 5 columns × 9 rows (`‰` is 9 columns); 7 rows above the baseline, 2 below for descenders |
| Spacing | 1 blank column after each glyph |
| Coverage | printable ASCII (U+0020–U+007E), `·` (U+00B7, added for the laboratory picture, ADR-0044), `…` (U+2026), `‰` (U+2030) |
| Missing characters | a hollow box, never nothing |
| Styles | plain; bold (a second strike one pixel to the right); title (twice the size, bold) |
| Fitting | `fit` shortens a text to a width, ending it with `…` |

The text is limited to the characters Chronos writes into charts: plan names,
scenario names, metric and series names, numbers, `jitter`, `loss`, and
`drift` with `‰`. A new character in a chart's text shows as a box until a
glyph is drawn for it. A new glyph changes pixels, so it needs a new font and
engine version (`chronos-chart/N`), since manifests record both.

## Limits

- Small sizes are legible but plain. There is no antialiasing, kerning, or
  Unicode beyond the set above.
- At this size `‰` reads close to `%`. The tables, not the charts, are the
  record of every value.
