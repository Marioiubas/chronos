//! The laboratory drawn as a picture (ADR-0044), the port of what Java's `LabPanel.snapshot` paints for
//! `render FILE PNG`: the toolbar with its clock, the cluster canvas, the inspector, the time axis with its readout,
//! the newest events, and the message line, all from a [`LabController`].
//!
//! The layout, colors, and texts follow Java's `LabPanel`, `ClusterCanvas`, `Inspector`, and `TimeAxisCanvas`; the
//! pixels are this port's own. Java paints with Swing's look and feel and anti-aliased host fonts, which no standard
//! library can reproduce, so (as ADR-0042 decided for the charts) only what the picture says must match, not its
//! bytes. Drawing is exact: integer geometry on [`Canvas`], the embedded bitmap font, and the only floating-point
//! values computed with IEEE-754 basic operations and a square root (no host `sin` or `cos`), so one build paints the
//! same bytes on every platform and a picture's digest can be a test's golden value.
//!
//! This module may use `lab`, `chart`, `core`, and `error`; nothing in the engine uses it.

#[cfg(test)]
mod tests;

use crate::chart::font::{self, Style};
use crate::chart::palette::{Rgb, BLACK, DARK_GRAY, WHITE};
use crate::chart::raster::Canvas;
use crate::core::NodeId;
use crate::error::Result;
use crate::lab::axis::{Kind, Lane, TimeAxis};
use crate::lab::view::{ClientView, ClusterView, NodeView, OperationStatus, Status};
use crate::lab::LabController;
use std::collections::BTreeSet;

/// Java's `LabCommands.RENDER_WIDTH` and `RENDER_HEIGHT`: the size `render` draws.
pub const WIDTH: u32 = 1280;
pub const HEIGHT: u32 = 800;

/// Rows of the event log, as Java's `LabPanel.EVENT_ROWS`.
pub const EVENT_ROWS: usize = 6;
/// The time axis shows at most this many lanes, as Java's `LabPanel.AXIS_LANES`; the window scrolls beyond them.
pub const AXIS_LANES: usize = 10;

// The cluster canvas's colors, as Java's `ClusterCanvas`.
pub const LEADER: Rgb = Rgb(0xE0, 0xA1, 0x00);
pub const CANDIDATE: Rgb = Rgb(0xE0, 0x5A, 0x2B);
pub const PRE_CANDIDATE: Rgb = Rgb(0x9C, 0x6A, 0xDE);
pub const FOLLOWER: Rgb = Rgb(0x3C, 0x7D, 0xD9);
pub const DOWN: Rgb = Rgb(0x9A, 0x9A, 0x9A);
pub const CANVAS: Rgb = Rgb(0xFA, 0xFA, 0xF7);
pub const LINK: Rgb = Rgb(0xD8, 0xD8, 0xD8);
pub const CUT: Rgb = Rgb(0xC6, 0x28, 0x28);
pub const VOTE: Rgb = Rgb(0x7B, 0x1F, 0xA2);
pub const APPEND: Rgb = Rgb(0x2E, 0x7D, 0x32);
pub const REPLY: Rgb = Rgb(0x00, 0x83, 0x8F);
pub const INPUT_OTHER: Rgb = Rgb(0x60, 0x60, 0x60);
pub const CLIENT: Rgb = Rgb(0x4E, 0x63, 0x70);
pub const READ: Rgb = Rgb(0xC2, 0x18, 0x5B);
// The time axis's, as Java's `TimeAxisCanvas`.
pub const ACTION: Rgb = Rgb(0x37, 0x47, 0x4F);
pub const CLIENT_LANE: Rgb = Rgb(0xEC, 0xEF, 0xF1);
pub const AXIS_GRID: Rgb = Rgb(0xE0, 0xE0, 0xE0);
// The panel around them: Swing's default panel gray, buttons, and text fields.
pub const PANEL: Rgb = Rgb(0xEE, 0xEE, 0xEE);
const BUTTON: Rgb = Rgb(0xE3, 0xE3, 0xE3);
const BORDER: Rgb = Rgb(0x9A, 0x9A, 0x9A);
const DISABLED: Rgb = Rgb(0xB0, 0xB0, 0xB0);
const HEADER: Rgb = Rgb(0xDD, 0xDD, 0xDD);

/// A server's radius, half a client's side, and the band under the ring that holds the clients.
const RADIUS: i32 = 34;
const CLIENT_HALF: i32 = 22;
pub const CLIENT_BAND: i32 = 90;
/// The time axis's lane-name column, right margin, ruler, and row height.
const LABELS: i32 = 56;
const RIGHT: i32 = 10;
const RULER: i32 = 18;
const ROW: i32 = 16;
/// The whole run shows at least this many ticks.
const MIN_WHOLE: i64 = 100;
/// The inspector's width, and the height of a line of text in the panel's lists.
const INSPECTOR: i32 = 320;
const LINE: i32 = 14;

/// The color of a status, as Java's `ClusterCanvas.colorOf`.
pub fn color_of(status: Status) -> Rgb {
    match status {
        Status::Leader => LEADER,
        Status::Candidate => CANDIDATE,
        Status::PreCandidate => PRE_CANDIDATE,
        Status::Follower => FOLLOWER,
        Status::Down => DOWN,
    }
}

/// Java's `NodeView.Status.name()` in lower case: `leader`, `pre_candidate`, and so on.
pub fn status_name(status: Status) -> &'static str {
    match status {
        Status::Leader => "leader",
        Status::Candidate => "candidate",
        Status::PreCandidate => "pre_candidate",
        Status::Follower => "follower",
        Status::Down => "down",
    }
}

/// The legend's name for a status, for example `pre-candidate`.
pub fn legend_label(status: Status) -> String {
    status_name(status).replace('_', "-")
}

/// An operation's status in lower case, as the inspector and the client line show it.
pub fn operation_name(status: OperationStatus) -> &'static str {
    match status {
        OperationStatus::Waiting => "waiting",
        OperationStatus::Outstanding => "outstanding",
        OperationStatus::Done => "done",
        OperationStatus::Abandoned => "abandoned",
    }
}

/// Message dots by kind, as Java's `ClusterCanvas.messageColor`.
pub fn message_color(kind: &str) -> Rgb {
    if kind.starts_with("AppendEntries") {
        return APPEND;
    }
    match kind {
        "RequestVote" | "VoteReply" | "PreVote" | "PreVoteReply" => VOTE,
        "AppendReply" => REPLY,
        "ClientQuery" | "QueryReply" | "ReadIndex" | "ReadIndexReply" => READ,
        _ => INPUT_OTHER,
    }
}

/// True when a partition separates the two nodes: exactly one of them is on its side.
pub fn is_cut(side: &[NodeId], first: NodeId, second: NodeId) -> bool {
    !side.is_empty() && side.contains(&first) != side.contains(&second)
}

/// How many of a client's operations ended, completed or abandoned (Java's `ClientView.finished`).
pub fn finished(client: &ClientView) -> usize {
    client
        .operations
        .iter()
        .filter(|op| {
            matches!(
                op.status,
                OperationStatus::Done | OperationStatus::Abandoned
            )
        })
        .count()
}

/// Under a client: its latest operation and what became of it, for example `?x = 1`, or `session expired`.
pub fn client_line(client: &ClientView) -> String {
    if client.stopped {
        return "session expired".into();
    }
    match client.operations.last() {
        None => format!(
            "{}{}",
            client.reads.label(),
            client
                .home
                .map_or(String::new(), |home| format!(" at {home}"))
        ),
        Some(last) => match &last.answer {
            Some(answer) => format!("{} = {answer}", last.text),
            None => format!("{} {}", last.text, operation_name(last.status)),
        },
    }
}

/// A server's own membership, for example `n1,n2,n3`; `-` for a spare.
pub fn members_text(node: &NodeView) -> String {
    if node.members.is_empty() {
        return "-".into();
    }
    node.members
        .iter()
        .map(NodeId::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// A leader's lease in its own clock's ticks: until when it holds, when it ended, or none.
pub fn lease_text(node: &NodeView) -> String {
    if node.lease_end == 0 {
        "-".into()
    } else if node.lease_end > node.clock {
        format!("until {}", node.lease_end)
    } else {
        format!("ended at {}", node.lease_end)
    }
}

/// Whether the legend explains the dashed ring: only while some server is outside the membership.
pub fn legend_shows_outside(view: &ClusterView) -> Result<bool> {
    for node in &view.nodes {
        if view.outside_membership(node.id)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The inspector's heading, field names and values, table columns, and table rows, as Java's `Inspector.show`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inspection {
    pub heading: String,
    pub fields: Vec<(String, String)>,
    pub columns: [&'static str; 4],
    pub rows: Vec<[String; 4]>,
}

const FIELDS: [&str; 10] = [
    "status",
    "term",
    "voted for",
    "leader",
    "commit",
    "applied",
    "snapshot",
    "members",
    "clock",
    "lease",
];
const CLIENT_FIELDS: [&str; 8] = [
    "reads",
    "home",
    "window",
    "done",
    "outstanding",
    "waiting",
    "abandoned",
    "session",
];
const LOG_COLUMNS: [&str; 4] = ["#", "term", "command", "committed"];
const OPERATION_COLUMNS: [&str; 4] = ["#", "operation", "status", "answer"];

/// What the inspector shows for a view and a selection.
pub fn inspect(view: &ClusterView, selection: &BTreeSet<NodeId>) -> Result<Inspection> {
    let blank = |heading: String| Inspection {
        heading,
        fields: FIELDS
            .iter()
            .map(|f| (f.to_string(), String::new()))
            .collect(),
        columns: LOG_COLUMNS,
        rows: Vec::new(),
    };
    if selection.len() != 1 {
        return Ok(blank(if selection.is_empty() {
            "Select a node".into()
        } else {
            format!("{} nodes selected", selection.len())
        }));
    }
    let selected = *selection.iter().next().expect("one node is selected");
    if !view.is_server(selected) {
        let client = view.client(selected)?;
        let count = |status| {
            client
                .operations
                .iter()
                .filter(|op| op.status == status)
                .count()
        };
        let done = count(OperationStatus::Done);
        let texts = [
            client.reads.label().to_string(),
            client.home.map_or("-".into(), |home| home.to_string()),
            client.window.to_string(),
            done.to_string(),
            count(OperationStatus::Outstanding).to_string(),
            count(OperationStatus::Waiting).to_string(),
            (finished(client) - done).to_string(),
            client.session_text(),
        ];
        return Ok(Inspection {
            heading: format!("Client {selected}"),
            fields: CLIENT_FIELDS
                .iter()
                .zip(texts)
                .map(|(f, v)| (f.to_string(), v))
                .collect(),
            columns: OPERATION_COLUMNS,
            rows: client
                .operations
                .iter()
                .enumerate()
                .map(|(i, op)| {
                    [
                        (i + 1).to_string(),
                        op.text.clone(),
                        operation_name(op.status).into(),
                        op.answer.clone().unwrap_or_default(),
                    ]
                })
                .collect(),
        });
    }
    let node = view.node(selected)?;
    let dash = |id: Option<NodeId>| id.map_or("-".into(), |id| id.to_string());
    let texts = [
        status_name(node.status).to_string(),
        node.term.to_string(),
        dash(node.voted_for),
        dash(node.leader),
        node.commit_index.to_string(),
        node.applied.to_string(),
        if node.snapshot_index == 0 {
            "-".into()
        } else {
            node.snapshot_index.to_string()
        },
        members_text(node),
        format!("{} at {}/1000", node.clock, node.rate),
        lease_text(node),
    ];
    Ok(Inspection {
        heading: format!("Node {selected}"),
        fields: FIELDS
            .iter()
            .zip(texts)
            .map(|(f, v)| (f.to_string(), v))
            .collect(),
        columns: LOG_COLUMNS,
        rows: node
            .log
            .iter()
            .map(|entry| {
                [
                    entry.index.to_string(),
                    entry.term.to_string(),
                    entry.command.clone(),
                    if entry.committed { "yes" } else { "no" }.into(),
                ]
            })
            .collect(),
    })
}

/// The clock above the toolbar's buttons, for example `t=120   leader n1`.
pub fn clock_text(view: &ClusterView) -> String {
    format!(
        "t={}   leader {}",
        view.now.ticks(),
        view.leader
            .map_or("none".into(), |leader| leader.to_string())
    )
}

/// The message line: the controller's message, after a warning when the run failed.
pub fn message_text(view: &ClusterView, message: &str) -> String {
    if view.failed {
        format!("The run failed: rewind or reset. {message}")
    } else {
        message.to_string()
    }
}

/// One of the panel's controls: its label and whether it is enabled now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Control {
    pub label: &'static str,
    pub enabled: bool,
}

/// The toolbar's buttons in Java's order, `None` for a separator; the command label and field sit between the
/// faults and the two sends.
pub fn toolbar(controller: &LabController) -> Vec<Option<Control>> {
    let view = controller.view();
    let running = !view.failed;
    let control = |label, enabled| Some(Control { label, enabled });
    vec![
        control("Step", running),
        control("+10", running),
        control("Play", running),
        control("Rewind 10", true),
        control("Reset", true),
        None,
        control("Crash", controller.can_crash()),
        control("Recover", controller.can_recover()),
        control("Partition", controller.can_partition()),
        control("Heal", controller.can_heal()),
        control("Transfer here", controller.can_transfer_to_selected()),
        None,
        control("Send to leader", running && view.leader.is_some()),
        control("Send to selected", controller.can_send_to_selected()),
    ]
}

/// The inspector's control rows, in Java's order: the clock, membership, the automatic transfer, and Save run.
pub fn inspector_controls(controller: &LabController) -> Vec<Vec<Control>> {
    vec![
        vec![Control {
            label: "Set clock",
            enabled: controller.can_set_clock(),
        }],
        vec![
            Control {
                label: "Add to cluster",
                enabled: controller.can_add_selected(),
            },
            Control {
                label: "Remove from cluster",
                enabled: controller.can_remove_selected(),
            },
        ],
        vec![Control {
            label: "Transfer (auto)",
            enabled: controller.can_transfer_auto(),
        }],
        vec![Control {
            label: "Save run",
            enabled: controller.can_save(),
        }],
    ]
}

/// The picture of the laboratory at `width` by `height` pixels: Java's `LabPanel.snapshot`.
pub fn snapshot(controller: &LabController, width: u32, height: u32) -> Result<Canvas> {
    let mut canvas = Canvas::new(width, height, PANEL)?;
    let (w, h) = (width as i32, height as i32);
    let view = controller.view();
    let axis = controller.axis()?;
    // Toolbar at the top, as many rows as its controls need.
    let toolbar_bottom = draw_toolbar(&mut canvas, controller, w)?;
    // At the bottom, upwards: the message, the events, the axis's readout, and the axis.
    let message_top = h - 22;
    let events_top = message_top - (EVENT_ROWS as i32 * LINE + 8) - 22;
    let readout_top = events_top - 26;
    let axis_lanes = axis.lanes.len().min(AXIS_LANES) as i32;
    let axis_top = readout_top - axis_height(axis_lanes);
    let center_bottom = axis_top.max(toolbar_bottom + 1);
    // The cluster canvas in the middle, the inspector to its right.
    let canvas_width = (w - INSPECTOR).max(1);
    let mut cluster = Canvas::new(
        canvas_width as u32,
        (center_bottom - toolbar_bottom).max(1) as u32,
        CANVAS,
    )?;
    draw_cluster(&mut cluster, view, controller.selection())?;
    blit(&mut canvas, &cluster, 0, toolbar_bottom);
    draw_inspector(
        &mut canvas,
        controller,
        canvas_width,
        toolbar_bottom,
        w - canvas_width,
        center_bottom - toolbar_bottom,
    )?;
    let mut plot = Canvas::new(w as u32, axis_height(axis.lanes.len() as i32) as u32, WHITE)?;
    draw_axis(&mut plot, &axis, view.now.ticks() as i64)?;
    blit(&mut canvas, &plot, 0, axis_top);
    // The readout describes the current tick (the picture has no pointer), and the zoom buttons sit at its right.
    canvas.text(
        8,
        readout_top + 17,
        &font::fit(
            &axis.describe(view.now.ticks() as i64)?,
            w - 190,
            Style::PLAIN,
        ),
        Style::PLAIN,
        BLACK,
    );
    let zoom_out_x = w - 4 - button_width("Zoom out");
    button(&mut canvas, zoom_out_x, readout_top + 2, "Zoom out", true);
    let zoom_in_x = zoom_out_x - 4 - button_width("Zoom in");
    button(&mut canvas, zoom_in_x, readout_top + 2, "Zoom in", true);
    draw_events(&mut canvas, view, events_top, w, message_top - events_top);
    let message = message_text(view, controller.message());
    canvas.text(
        8,
        message_top + 15,
        &font::fit(&message, w - 16, Style::PLAIN),
        Style::PLAIN,
        BLACK,
    );
    Ok(canvas)
}

/// The height of the time axis with `lanes` lanes: the ruler, the actions and network rows, and the lanes.
pub fn axis_height(lanes: i32) -> i32 {
    RULER + ROW * (lanes + 2) + 4
}

fn button_width(label: &str) -> i32 {
    Style::PLAIN.width(label) + 20
}

/// A button, 24 pixels high, its label dark when enabled and pale when not.
fn button(canvas: &mut Canvas, x: i32, y: i32, label: &str, enabled: bool) -> i32 {
    let width = button_width(label);
    canvas.fill_rect(x, y, width, 24, BORDER);
    canvas.fill_rect(x + 1, y + 1, width - 2, 22, BUTTON);
    canvas.text(
        x + 10,
        y + 16,
        label,
        Style::PLAIN,
        if enabled { BLACK } else { DISABLED },
    );
    width
}

/// A text field holding `text`, 24 pixels high.
fn field(canvas: &mut Canvas, x: i32, y: i32, width: i32, text: &str) -> i32 {
    canvas.fill_rect(x, y, width, 24, BORDER);
    canvas.fill_rect(x + 1, y + 1, width - 2, 22, WHITE);
    canvas.text(x + 5, y + 16, text, Style::PLAIN, BLACK);
    width
}

/// The toolbar, wrapping onto more rows when the width runs out; returns its bottom.
fn draw_toolbar(canvas: &mut Canvas, controller: &LabController, width: i32) -> Result<i32> {
    enum Item {
        Clock(String),
        Button(Control),
        Separator,
        Label(&'static str),
        Field(&'static str, i32),
    }
    let mut items = vec![Item::Clock(clock_text(controller.view()))];
    for (i, control) in toolbar(controller).into_iter().enumerate() {
        if i == 12 {
            items.push(Item::Label("command"));
            items.push(Item::Field("x=1", 62));
        }
        items.push(match control {
            Some(control) => Item::Button(control),
            None => Item::Separator,
        });
    }
    let item_width = |item: &Item| match item {
        Item::Clock(text) => Style::BOLD.width(text) + 8,
        Item::Button(control) => button_width(control.label),
        Item::Separator => 2,
        Item::Label(text) => Style::PLAIN.width(text),
        Item::Field(_, width) => *width,
    };
    let (mut x, mut y) = (6, 4);
    for item in &items {
        let wide = item_width(item);
        if x > 6 && x + wide > width - 6 {
            x = 6;
            y += 28;
        }
        match item {
            Item::Clock(text) => canvas.text(x, y + 17, text, Style::BOLD, BLACK),
            Item::Button(control) => {
                button(canvas, x, y, control.label, control.enabled);
            }
            Item::Separator => canvas.fill_rect(x, y + 1, 2, 22, BORDER),
            Item::Label(text) => canvas.text(x, y + 16, text, Style::PLAIN, BLACK),
            Item::Field(text, wide) => {
                field(canvas, x, y, *wide, text);
            }
        }
        x += wide + 6;
    }
    Ok(y + 28)
}

/// The inspector in its column: heading, fields, controls, and the log or operations table.
fn draw_inspector(
    canvas: &mut Canvas,
    controller: &LabController,
    left: i32,
    top: i32,
    width: i32,
    height: i32,
) -> Result<()> {
    let inspection = inspect(controller.view(), controller.selection())?;
    let x = left + 10;
    let inner = width - 20;
    let mut y = top + 10;
    canvas.text(
        x,
        y + 14,
        &font::fit(&inspection.heading, inner, Style::TITLE),
        Style::TITLE,
        BLACK,
    );
    y += 24;
    let column = (inner - 8) / 2;
    for row in 0..FIELDS.len() {
        if let Some((name, value)) = inspection.fields.get(row) {
            canvas.text(x, y + 11, name, Style::PLAIN, DARK_GRAY);
            canvas.text(
                x + column + 8,
                y + 11,
                &font::fit(value, column, Style::PLAIN),
                Style::PLAIN,
                BLACK,
            );
        }
        y += 16;
    }
    y += 6;
    for (i, row) in inspector_controls(controller).iter().enumerate() {
        let mut at = x;
        if i == 0 {
            canvas.text(at, y + 16, "rate /1000", Style::PLAIN, BLACK);
            at += Style::PLAIN.width("rate /1000") + 4;
            at += field(canvas, at, y, 40, "500") + 4;
        }
        for control in row {
            at += button(canvas, at, y, control.label, control.enabled) + 4;
        }
        y += 28;
    }
    y += 4;
    let bottom = top + height - 10;
    if y + 16 >= bottom {
        return Ok(());
    }
    canvas.fill_rect(x, y, inner, bottom - y, BORDER);
    canvas.fill_rect(x + 1, y + 1, inner - 2, bottom - y - 2, WHITE);
    let cell = (inner - 2) / 4;
    canvas.fill_rect(x + 1, y + 1, inner - 2, 16, HEADER);
    for (i, name) in inspection.columns.iter().enumerate() {
        canvas.text(x + 4 + i as i32 * cell, y + 13, name, Style::PLAIN, BLACK);
    }
    let mut row_top = y + 17;
    for row in &inspection.rows {
        if row_top + 16 > bottom - 1 {
            break;
        }
        for (i, text) in row.iter().enumerate() {
            canvas.text(
                x + 4 + i as i32 * cell,
                row_top + 12,
                &font::fit(text, cell - 6, Style::PLAIN),
                Style::PLAIN,
                BLACK,
            );
        }
        row_top += 16;
        canvas.fill_rect(x + 1, row_top - 1, inner - 2, 1, AXIS_GRID);
    }
    Ok(())
}

/// The Events tab, selected, with the newest events; the Script tab beside it.
fn draw_events(canvas: &mut Canvas, view: &ClusterView, top: i32, width: i32, height: i32) {
    let tab = |canvas: &mut Canvas, x: i32, label: &str, selected: bool| {
        let wide = Style::PLAIN.width(label) + 20;
        canvas.fill_rect(x, top + 2, wide, 20, BORDER);
        canvas.fill_rect(
            x + 1,
            top + 3,
            wide - 2,
            19,
            if selected { WHITE } else { BUTTON },
        );
        canvas.text(x + 10, top + 16, label, Style::PLAIN, BLACK);
        wide
    };
    let events_tab = tab(canvas, 6, "Events", true);
    tab(canvas, 6 + events_tab, "Script", false);
    let area = top + 22;
    canvas.fill_rect(4, area, width - 8, height - 22, BORDER);
    canvas.fill_rect(5, area + 1, width - 10, height - 24, WHITE);
    let shown = &view.recent_events[view.recent_events.len().saturating_sub(EVENT_ROWS)..];
    for (i, event) in shown.iter().enumerate() {
        canvas.text(
            9,
            area + 4 + (i as i32 + 1) * LINE - 3,
            &font::fit(event, width - 18, Style::PLAIN),
            Style::PLAIN,
            BLACK,
        );
    }
}

/// Copies `source` onto `target` with its top left corner at (`x`, `y`), clipped to the target.
fn blit(target: &mut Canvas, source: &Canvas, x: i32, y: i32) {
    for sy in 0..source.height() as i32 {
        for sx in 0..source.width() as i32 {
            if let Some(color) = source.get(sx, sy) {
                target.set(x + sx, y + sy, color);
            }
        }
    }
}

/// Java's `Math.round`: the nearest integer, halves up.
fn round(value: f64) -> i32 {
    (value + 0.5).floor() as i32
}

/// The sine and cosine of `turns` whole turns, by a Taylor series after reduction to half a turn either way: basic
/// operations only, so every platform computes the same values.
fn sin_cos(turns: f64) -> (f64, f64) {
    let reduced = turns - (turns + 0.5).floor();
    let x = reduced * 2.0 * std::f64::consts::PI;
    let (mut sin, mut cos) = (0.0, 0.0);
    let (mut sin_term, mut cos_term) = (x, 1.0);
    for n in 0..30 {
        sin += sin_term;
        cos += cos_term;
        let k = (2 * n + 2) as f64;
        sin_term = -sin_term * x * x / (k * (k + 1.0));
        cos_term = -cos_term * x * x / ((k - 1.0) * k);
    }
    (sin, cos)
}

/// A circle's outline as a closed polyline, `width` pixels wide, dashed by `pattern` (empty for solid).
fn ring(
    canvas: &mut Canvas,
    center: (i32, i32),
    radius: i32,
    width: i32,
    color: Rgb,
    pattern: &[u32],
) {
    let steps = 96;
    let points: Vec<(i32, i32)> = (0..=steps)
        .map(|i| {
            let (sin, cos) = sin_cos(i as f64 / steps as f64);
            (
                center.0 + round(radius as f64 * cos),
                center.1 + round(radius as f64 * sin),
            )
        })
        .collect();
    canvas.polyline(&points, width, color, pattern);
}

/// A rectangle's outline, `width` pixels wide, dashed by `pattern`.
fn outline(
    canvas: &mut Canvas,
    (x, y, w, h): (i32, i32, i32, i32),
    width: i32,
    color: Rgb,
    pattern: &[u32],
) {
    let points = [(x, y), (x + w, y), (x + w, y + h), (x, y + h), (x, y)];
    canvas.polyline(&points, width, color, pattern);
}

/// Text centered on `x`, its middle at `y`, as Java's `ClusterCanvas.centered`.
fn centered(canvas: &mut Canvas, text: &str, x: i32, y: i32, style: Style, color: Rgb) {
    canvas.text(
        x - style.width(text) / 2,
        y + style.ascent() / 2,
        text,
        style,
        color,
    );
}

/// Server centers on a circle, n1 at the top, clockwise; client centers in a row under it, in order.
pub fn layout(view: &ClusterView, width: i32, height: i32) -> Vec<(NodeId, (i32, i32))> {
    let band = if view.clients.is_empty() {
        0
    } else {
        CLIENT_BAND
    };
    let width = width.max(2 * RADIUS + 20);
    let height = height.max(2 * RADIUS + 60 + band);
    let cx = width as f64 / 2.0;
    let cy = (height - 30 - band) as f64 / 2.0 + 10.0;
    let ring = (width.min(height - 30 - band) as f64 / 2.0 - RADIUS as f64 - 24.0).max(10.0);
    let mut centers = Vec::new();
    let count = view.nodes.len();
    for (i, node) in view.nodes.iter().enumerate() {
        // From the top (a quarter turn back), clockwise.
        let (sin, cos) = sin_cos(i as f64 / count as f64 - 0.25);
        centers.push((node.id, (round(cx + ring * cos), round(cy + ring * sin))));
    }
    let clients = view.clients.len();
    for (i, client) in view.clients.iter().enumerate() {
        let x = round(width as f64 * (i as f64 + 1.0) / (clients as f64 + 1.0));
        centers.push((client.id, (x, height - 30 - band / 2)));
    }
    centers
}

/// The cluster canvas: links, messages, servers, clients, and the legend.
fn draw_cluster(
    canvas: &mut Canvas,
    view: &ClusterView,
    selection: &BTreeSet<NodeId>,
) -> Result<()> {
    let (width, height) = (canvas.width() as i32, canvas.height() as i32);
    let centers = layout(view, width, height);
    let center = |id: NodeId| {
        centers
            .iter()
            .find(|(node, _)| *node == id)
            .map(|(_, at)| *at)
    };
    // Links between servers only; a cut link is dashed red.
    let servers: Vec<(NodeId, (i32, i32))> = centers
        .iter()
        .filter(|(id, _)| view.is_server(*id))
        .copied()
        .collect();
    for (i, (from, a)) in servers.iter().enumerate() {
        for (to, b) in &servers[i + 1..] {
            if is_cut(&view.partition_side, *from, *to) {
                canvas.polyline(&[*a, *b], 2, CUT, &[6, 5]);
            } else {
                canvas.line(*a, *b, 1, LINK);
            }
        }
    }
    for message in &view.in_flight {
        let (Some(from), Some(to)) = (center(message.source), center(message.destination)) else {
            continue;
        };
        let (dx, dy) = ((to.0 - from.0) as f64, (to.1 - from.1) as f64);
        let length = (dx * dx + dy * dy).sqrt().max(1.0);
        let edge = |id| if view.is_server(id) { RADIUS } else { CLIENT_HALF } as f64 / length;
        let (start, end) = (edge(message.source), edge(message.destination));
        let t = start + (1.0 - start - end) * message.progress;
        let at = (round(from.0 as f64 + dx * t), round(from.1 as f64 + dy * t));
        let size = if message.kind.starts_with("AppendEntries+") {
            6
        } else {
            4
        };
        canvas.fill_disc(at, size, message_color(&message.kind));
    }
    for node in &view.nodes {
        let at = center(node.id).expect("every server has a place");
        canvas.fill_disc(at, RADIUS, color_of(node.status));
        if selection.contains(&node.id) {
            ring(canvas, at, RADIUS + 4, 4, BLACK, &[]);
        }
        if view.outside_membership(node.id)? {
            ring(canvas, at, RADIUS + 9, 2, DARK_GRAY, &[6, 4]);
        }
        let ink = if node.status == Status::Leader {
            BLACK
        } else {
            WHITE
        };
        centered(
            canvas,
            &node.id.to_string(),
            at.0,
            at.1 - 6,
            Style::TITLE,
            ink,
        );
        let detail = if node.status == Status::Down {
            "down".to_string()
        } else {
            format!("term {}", node.term)
        };
        centered(canvas, &detail, at.0, at.1 + 12, Style::PLAIN, ink);
        let log = format!(
            "{}{}",
            if node.snapshot_index == 0 {
                String::new()
            } else {
                format!("{}+", node.snapshot_index)
            },
            node.log.len()
        );
        centered(
            canvas,
            &format!("log {log} · commit {}", node.commit_index),
            at.0,
            at.1 + RADIUS + 14,
            Style::PLAIN,
            DARK_GRAY,
        );
    }
    for client in &view.clients {
        let at = center(client.id).expect("every client has a place");
        canvas.fill_rect(
            at.0 - CLIENT_HALF,
            at.1 - CLIENT_HALF,
            2 * CLIENT_HALF,
            2 * CLIENT_HALF,
            CLIENT,
        );
        if selection.contains(&client.id) {
            let side = 2 * CLIENT_HALF + 8;
            outline(
                canvas,
                (at.0 - CLIENT_HALF - 4, at.1 - CLIENT_HALF - 4, side, side),
                4,
                BLACK,
                &[],
            );
        }
        if view.partition_side.contains(&client.id) {
            let side = 2 * CLIENT_HALF + 14;
            outline(
                canvas,
                (at.0 - CLIENT_HALF - 7, at.1 - CLIENT_HALF - 7, side, side),
                2,
                CUT,
                &[6, 5],
            );
        }
        centered(
            canvas,
            &client.id.to_string(),
            at.0,
            at.1 - 6,
            Style::BOLD,
            WHITE,
        );
        centered(
            canvas,
            &format!("{}/{}", finished(client), client.operations.len()),
            at.0,
            at.1 + 10,
            Style::PLAIN,
            WHITE,
        );
        centered(
            canvas,
            &client_line(client),
            at.0,
            at.1 + CLIENT_HALF + 12,
            Style::PLAIN,
            DARK_GRAY,
        );
    }
    draw_legend(canvas, view, height)?;
    canvas.text(
        10,
        20,
        &format!("t={}", view.now.ticks() as i64),
        Style::BOLD,
        DARK_GRAY,
    );
    Ok(())
}

fn draw_legend(canvas: &mut Canvas, view: &ClusterView, height: i32) -> Result<()> {
    let mut x = 10;
    let y = height - 12;
    for status in [
        Status::Leader,
        Status::Candidate,
        Status::PreCandidate,
        Status::Follower,
        Status::Down,
    ] {
        canvas.fill_disc((x + 5, y - 4), 5, color_of(status));
        let label = legend_label(status);
        canvas.text(x + 14, y, &label, Style::PLAIN, DARK_GRAY);
        x += 24 + Style::PLAIN.width(&label);
    }
    if legend_shows_outside(view)? {
        ring(canvas, (x + 5, y - 4), 5, 1, DARK_GRAY, &[3, 2]);
        canvas.text(x + 14, y, "outside", Style::PLAIN, DARK_GRAY);
        x += 24 + Style::PLAIN.width("outside");
    }
    if !view.clients.is_empty() {
        canvas.fill_rect(x, y - 9, 10, 10, CLIENT);
        canvas.text(x + 14, y, "client", Style::PLAIN, DARK_GRAY);
        x += 24 + Style::PLAIN.width("client");
    }
    let kinds: &[(&str, Rgb)] = if view.clients.is_empty() {
        &[("vote", VOTE), ("append", APPEND), ("reply", REPLY)]
    } else {
        &[
            ("vote", VOTE),
            ("append", APPEND),
            ("reply", REPLY),
            ("read", READ),
        ]
    };
    for (kind, color) in kinds {
        canvas.fill_disc((x + 3, y - 4), 3, *color);
        canvas.text(x + 11, y, kind, Style::PLAIN, DARK_GRAY);
        x += 22 + Style::PLAIN.width(kind);
    }
    Ok(())
}

/// Drawing order on the axis: followers first and candidates last, so a brief election stays visible.
pub fn priority(status: Status) -> i32 {
    match status {
        Status::Follower => 0,
        Status::Down => 1,
        Status::Leader => 2,
        Status::PreCandidate => 3,
        Status::Candidate => 4,
    }
}

/// A color washed three fifths toward white, for ticks recorded ahead of the current one.
pub fn faded(color: Rgb) -> Rgb {
    let wash = |c: u8| (c as i32 + (255 - c as i32) * 3 / 5) as u8;
    Rgb(wash(color.0), wash(color.1), wash(color.2))
}

/// The color of a mark of each kind.
pub fn mark_color(kind: Kind) -> Rgb {
    match kind {
        Kind::Transfer => Rgb(0x7B, 0x1F, 0xA2),
        Kind::Membership => BLACK,
        Kind::Snapshot => Rgb(0x00, 0x83, 0x8F),
        Kind::Held => Rgb(0xC2, 0x18, 0x5B),
        Kind::Refused => Rgb(0xC6, 0x28, 0x28),
        Kind::Done => Rgb(0x2E, 0x7D, 0x32),
        Kind::Abandoned => Rgb(0xE6, 0x51, 0x00),
        Kind::Session => Rgb(0x45, 0x5A, 0x64),
        Kind::Disk => Rgb(0xB7, 0x1C, 0x1C),
    }
}

/// The time axis over the whole run (the picture is not zoomed), as Java's `TimeAxisCanvas`.
struct Plot<'a> {
    axis: &'a TimeAxis,
    now: i64,
    width: i32,
    last: i64,
}

impl Plot<'_> {
    fn plot_width(&self) -> i32 {
        (self.width - LABELS - RIGHT).max(1)
    }

    /// The left edge of `tick`'s column of pixels.
    fn x(&self, tick: i64) -> f64 {
        LABELS as f64 + tick as f64 * self.plot_width() as f64 / (self.last + 1) as f64
    }

    fn row_y(row: i32) -> i32 {
        RULER + ROW * row
    }

    fn lane_row(&self, lane: usize) -> i32 {
        if self.axis.lanes[lane].server {
            lane as i32 + 1
        } else {
            lane as i32 + 2
        }
    }

    fn network_row(&self) -> i32 {
        self.axis.lanes.iter().filter(|lane| lane.server).count() as i32 + 1
    }

    fn rows(&self) -> i32 {
        self.axis.lanes.len() as i32 + 2
    }

    /// Ticks `from` to `to` of a row, filled from `top` for `height` pixels.
    fn fill(
        &self,
        canvas: &mut Canvas,
        from: i64,
        to: i64,
        row: i32,
        (top, height): (i32, i32),
        color: Rgb,
    ) {
        let left = self.x(from).floor() as i32;
        let right = (left + 1).max(self.x(to + 1).floor() as i32);
        canvas.fill_rect(left, Self::row_y(row) + top, right - left, height, color);
    }

    /// Ticks `from` to `to` of a row, in `color` up to the current tick and faded after it.
    fn part(
        &self,
        canvas: &mut Canvas,
        from: i64,
        to: i64,
        row: i32,
        color: Rgb,
        band: (i32, i32),
    ) {
        let first = from.max(0);
        let last = to.min(self.last);
        if first > last {
            return;
        }
        if first <= self.now {
            self.fill(canvas, first, last.min(self.now), row, band, color);
        }
        if last > self.now {
            self.fill(
                canvas,
                first.max(self.now + 1),
                last,
                row,
                band,
                faded(color),
            );
        }
    }

    fn middle(&self, tick: i64) -> i32 {
        round((self.x(tick) + self.x(tick + 1)) / 2.0)
    }

    fn spans(&self, canvas: &mut Canvas, lane: &Lane, row: i32) {
        let mut ordered: Vec<_> = lane.spans.iter().collect();
        ordered.sort_by_key(|span| priority(span.status));
        for span in ordered {
            self.part(
                canvas,
                span.from,
                span.to,
                row,
                color_of(span.status),
                (2, ROW - 4),
            );
        }
        // A term change within one status gets a white line, so both spans show.
        for pair in lane.spans.windows(2) {
            let span = &pair[1];
            if span.status == pair[0].status && span.from > 0 && span.from <= self.last {
                let at = self.x(span.from).floor() as i32;
                canvas.fill_rect(at, Self::row_y(row) + 2, 1, ROW - 4, WHITE);
            }
        }
        // A leader's term, where its span is wide enough to hold it.
        for span in &lane.spans {
            let (from, to) = (span.from.max(0), span.to.min(self.last));
            if span.status == Status::Leader && from <= to && self.x(to + 1) - self.x(from) >= 22.0
            {
                canvas.text(
                    round(self.x(from)) + 3,
                    Self::row_y(row) + ROW - 5,
                    &format!("t{}", span.term),
                    Style::BOLD,
                    BLACK,
                );
            }
        }
    }

    fn ruler(&self, canvas: &mut Canvas) {
        let per_tick = self.plot_width() as f64 / (self.last + 1) as f64;
        let mut step = 1i64;
        let mut base = 1i64;
        'outer: while (step as f64) * per_tick < 50.0 {
            for factor in [1, 2, 5] {
                step = base * factor;
                if step as f64 * per_tick >= 50.0 {
                    break 'outer;
                }
            }
            base *= 10;
        }
        let bottom = Self::row_y(self.rows());
        let mut tick = 0;
        while tick <= self.last {
            let at = round(self.x(tick));
            canvas.fill_rect(at, RULER - 3, 1, bottom - RULER + 3, AXIS_GRID);
            let text = tick.to_string();
            let wide = Style::PLAIN.width(&text);
            let left = if at + 2 + wide < self.width {
                at + 2
            } else {
                at - wide - 2
            };
            canvas.text(left, RULER - 6, &text, Style::PLAIN, DARK_GRAY);
            tick += step;
        }
    }
}

/// Draws the axis on a canvas of its own width and full height.
fn draw_axis(canvas: &mut Canvas, axis: &TimeAxis, now: i64) -> Result<()> {
    let plot = Plot {
        axis,
        now,
        width: canvas.width() as i32,
        last: axis.end.max(MIN_WHOLE - 1),
    };
    plot.ruler(canvas);
    let label = |canvas: &mut Canvas, text: &str, row: i32| {
        canvas.text(4, Plot::row_y(row) + ROW - 4, text, Style::PLAIN, DARK_GRAY);
    };
    label(canvas, "actions", 0);
    for (i, lane) in axis.lanes.iter().enumerate() {
        let row = plot.lane_row(i);
        label(canvas, &lane.label(), row);
        if lane.server {
            plot.spans(canvas, lane, row);
        } else {
            plot.fill(canvas, 0, plot.last, row, (2, ROW - 4), CLIENT_LANE);
        }
    }
    label(canvas, "network", plot.network_row());
    for cut in &axis.cuts {
        plot.part(
            canvas,
            cut.from,
            cut.to,
            plot.network_row(),
            CUT,
            (4, ROW - 8),
        );
    }
    for action in &axis.actions {
        let tick = action.at().ticks() as i64;
        if tick > plot.last {
            continue;
        }
        let middle = plot.middle(tick);
        let color = if tick <= now { ACTION } else { faded(ACTION) };
        let top = Plot::row_y(0) + 3;
        let tall = ROW - 6;
        for k in 0..=tall {
            let half = 5 * (tall - k) / tall;
            canvas.fill_rect(middle - half, top + k, 2 * half + 1, 1, color);
        }
    }
    for mark in &axis.marks {
        if mark.tick > plot.last {
            continue;
        }
        let lane = axis
            .lanes
            .iter()
            .position(|lane| lane.node == mark.node)
            .expect("a mark is on a lane");
        let color = mark_color(mark.kind);
        canvas.fill_rect(
            plot.middle(mark.tick) - 1,
            Plot::row_y(plot.lane_row(lane)),
            3,
            ROW,
            if mark.tick <= now {
                color
            } else {
                faded(color)
            },
        );
    }
    // The current tick: a line at the right edge of its column.
    let at = round(plot.x(now + 1)) - 1;
    canvas.fill_rect(
        at - 1,
        RULER - 4,
        2,
        Plot::row_y(plot.rows()) - RULER + 4,
        BLACK,
    );
    Ok(())
}
