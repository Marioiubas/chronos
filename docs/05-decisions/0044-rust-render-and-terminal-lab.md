---
title: "ADR-0044 — The laboratory without Swing: render and a terminal lab (Rust port R28)"
type: adr
status: accepted
created: 2026-12-19
updated: 2026-12-19
tags: [chronos]
---

# ADR-0044 — The laboratory without Swing: render and a terminal lab (Rust port R28)

## Context

Two commands were left in Java alone after R27, both built on Swing
([ADR-0010](0010-swing-laboratory.md), [ADR-0037](0037-time-axis-in-the-laboratory.md),
[ADR-0039](0039-replayable-runs-from-files.md)):

- `render FILE PNG` replays a lab script and paints the window's `LabPanel` into
  a 1280×800 PNG, without a display.
- `lab` opens the window. It takes the Raft demos' options and the lab's own
  (`clients=N`, `reads=`, `window=`, `fifo=`, `seen=`, `spares=`, `regions=`,
  `maxsessions=`), or `FILE.run`, and `out=FILE` for Save run. Without a
  display it refuses: "No display is available for the lab window; use 'script
  FILE' or 'render FILE PNG' instead".

The window's logic is not in Swing. `LabController` holds the selection, decides
which controls apply (`canCrash`, `canPartition`, …), turns each control into a
lab action, and words every message ("Crashed n2", "No leader now to transfer
from", "Back at t=45; the run to t=60 is kept ahead"). R25 and R27 had ported
the session, the read model, the time axis, the run ahead, and saving; the
selection and the controls were left.

[ADR-0041](0041-rust-port.md) allows only the Rust standard library. It has no
window toolkit, no font rasterizer, and no image encoder beyond what the port
wrote itself in R26 ([ADR-0042](0042-rust-charts-and-provenance.md)).
CLAUDE.md forbids real sockets, which rules out serving the laboratory as a web
page.

## Decision

1. **`LabController` is ported whole.**
   - Selection (`select`, a click or an extending click that toggles), every
     `can_*` check, and every control, with Java's messages, in Java's order of
     checks.
   - Save run takes a saver closure, as Java's takes a function: no saver gives
     "Start the laboratory with out=FILE to save its runs", and a saver's
     argument or state error becomes the message.
   - Java's ten `LabControllerTest` cases and `RunLabTest`'s two controller
     cases are ported as Rust tests.
2. **`render FILE PNG` draws the window with the port's own pixels.**
   - The command line, its refusal ("The render command needs a script file and
     a .png file"), and the line it prints (`# wrote PNG (1280x800) at t=T after
     N actions`) are Java's. As in Java, the leader is selected so that the
     picture shows a log.
   - A new module, `picture`, draws what `LabPanel.snapshot` paints:
     - the toolbar, with the clock and each button enabled or not;
     - the cluster canvas: the ring from n1 at the top, clockwise; links, cut
       links dashed red, messages in flight, servers by status, the dashed ring
       of a server outside the membership, clients in a band, the legend;
     - the inspector: heading, fields, controls, the log or operations table;
     - the time axis over the whole run, with its readout and zoom buttons;
     - the six newest events and the message line.
   - It uses Java's sizes, colors, and texts. The pixels are its own: Swing's
     look and feel and anti-aliased host fonts cannot be reproduced with the
     standard library. As for the charts (ADR-0042), what the picture says
     must match; its bytes need not.
   - Drawing is exact: integer geometry on R26's `Canvas`, the embedded
     bitmap font, and floating point limited to IEEE-754 basic operations and a
     square root. The ring's sine and cosine come from a Taylor series, not
     the host's `sin` and `cos`, so one build paints the same bytes on every
     platform, and a test can hold the picture's SHA-256.
   - The font gains one glyph, `·` (U+00B7), for the nodes' "log 5 · commit 5"
     line. No chart uses it, so no chart's pixels change.
   - `picture` may use `lab`, `chart`, `core`, and `error`; nothing in the
     engine uses it.
3. **`lab` is a terminal laboratory.**
   - It parses Java's options in Java's order, so the same mistake gives the
     same message and status 2 (`labOptions`, `labSetup`, and `labStart`
     ported), and builds the same setup.
   - Each typed command is one button or click, given to the ported
     controller:
     - `step [N]`, `+10`, `rewind [N]`, `reset`;
     - `goto TICK` (a click on the time axis);
     - `select NODE...` and `select +NODE` (a click, an extending click);
     - `clear`, `crash`, `recover`, `partition`, `heal`;
     - `transfer`, `transfer auto`;
     - `send CMD`, `send-selected CMD`, `clock RATE`;
     - `add`, `remove`, `save`.
   - After each command it prints the view as text: the clock, each server and
     client, the partition, the axis's line for the tick, the run ahead, the
     controls that apply, and the message.
   - `inspect`, `events`, and `script` print the inspector, the newest events,
     and the Script tab. `png FILE.png` draws the window as `render` does.
     `state` prints one line (tick, leader, run ahead, selection, controls
     that apply, message) for comparisons by script. `help` lists the commands
     and `quit` ends the laboratory.
   - A typing mistake (an unknown command, a node that does not exist, a
     negative tick) is shown as `! message` and the laboratory goes on, as the
     window shows a refusal and stays open.
   - `lab FILE.run` opens a run the laboratory wrote at tick 0 with the rest
     ahead, after Java's check that its script replays to the recorded trace.
     `out=FILE` saves the run as Java's Save run does: "Saved the run to t=T in
     FILE", with Rust's provenance (ADR-0043).
4. **The Rust `lab` runs without a display. This is a deliberate difference.**
   - Java's `lab` refuses headless. The Rust one has no window to open, so it
     needs no display: it reads commands from standard input, a terminal or a
     pipe, and prompts with `lab> ` only on a terminal.
   - Every other refusal is Java's.

## Consequences

- No command of the Java program is left unported. `lab` keeps Java's options
  and messages, and its interface is typed commands instead of a window.
- The controller can be checked against Java's directly: a driver over Java's
  public `LabController` takes the same commands, and seeded random sequences of
  clicks over several setups compare every `state` line and the final script.
  The R28 journal records the runs.
- `render` writes a picture that Java's `ImageIO` decodes, with the same
  layout as Java's. A reader who compares the two images sees two toolkits
  drawing the same panel.
- The picture's golden SHA-256 fixes its bytes. Any change to the drawing
  changes it, on purpose, in the same commit.
- The terminal lab is not a window: there is no Play timer (step N runs N
  ticks at once), no hover readout, and no zoom. `png` shows the whole window
  when a picture is wanted.

## Alternatives considered

- **A web page served from the Rust build.** Rejected: it needs a socket, which
  CLAUDE.md forbids, and an HTTP server written for the purpose.
- **Refuse `lab` in Rust, as Java does without a display.** Rejected: it would
  leave the controller unported and the laboratory unusable from the Rust build.
- **Reproduce Swing's pixels.** Rejected: impossible without the host's fonts
  and Swing's look and feel, and not required. The data is what must match.
- **Host `sin`/`cos` for the ring.** Rejected: their last bit may differ
  between platforms, and a picture's digest would then differ too.

## Related

- [ADR-0010](0010-swing-laboratory.md)
- [ADR-0037](0037-time-axis-in-the-laboratory.md)
- [ADR-0039](0039-replayable-runs-from-files.md)
- [ADR-0041](0041-rust-port.md)
- [ADR-0042](0042-rust-charts-and-provenance.md)
- [ADR-0043](0043-rust-run-files.md)
- [Rust parity report](../06-experiments/rust-parity-report.md)
