//! `chronos-trace-json/1` (ADR-0046): a run's trace as JSON lines. The first line is a header; each later line is
//! one trace event with typed fields, its body or note as text with its kind, and its exact `chronos-trace/4` line, so
//! a reader can check the JSON against the format the golden fixtures pin. Every value is text, an integer, a list of node names, or (for an input) whether it was
//! delivered.

use super::{kind_of, EVIDENCE_CLASS};
use crate::evidence::Json;
use crate::network::{trace_format, Message, Protocol, TraceEvent};

pub const SCHEMA: &str = "chronos-trace-json/1";

/// The header line's values.
pub struct Header<'a> {
    pub name: &'a str,
    pub model: &'a str,
    pub seed: i64,
    /// The SHA-256 of the run's `chronos-trace/4` text, header and footer lines included (the run file's digest).
    pub trace_sha256: &'a str,
    pub trace_lines: usize,
}

/// The whole document: the header and one line per event, each line ending with a line break.
pub fn lines<P: Protocol>(header: &Header, trace: &[TraceEvent<P>]) -> String {
    let mut out = Json::object([
        ("schema", Json::str(SCHEMA)),
        ("trace_schema", Json::str(trace_format::SCHEMA)),
        ("evidence_class", Json::str(EVIDENCE_CLASS)),
        ("name", Json::str(header.name)),
        ("model", Json::str(header.model)),
        ("seed", Json::int(header.seed)),
        ("events", Json::int(trace.len() as u64)),
        ("trace_lines", Json::int(header.trace_lines as u64)),
        ("trace_sha256", Json::str(header.trace_sha256)),
    ])
    .compact();
    out.push('\n');
    for (seq, event) in trace.iter().enumerate() {
        out.push_str(&event_json(seq, event).compact());
        out.push('\n');
    }
    out
}

/// One event as a JSON object.
pub fn event_json<P: Protocol>(seq: usize, event: &TraceEvent<P>) -> Json {
    let mut fields: Vec<(String, Json)> = Vec::new();
    let mut put = |key: &str, value: Json| fields.push((key.to_string(), value));
    put("seq", Json::int(seq as u64));
    match event {
        TraceEvent::Sent(time, message) => {
            put("tick", Json::int(time.ticks()));
            put("event", Json::str("SENT"));
            message_fields(&mut put, message);
        }
        TraceEvent::Delivered(time, message) => {
            put("tick", Json::int(time.ticks()));
            put("event", Json::str("DELIVERED"));
            message_fields(&mut put, message);
        }
        TraceEvent::Dropped(time, message, reason) => {
            put("tick", Json::int(time.ticks()));
            put("event", Json::str("DROPPED"));
            message_fields(&mut put, message);
            put("reason", Json::str(reason.label()));
        }
        TraceEvent::TimerFired(time, node, timer) => {
            put("tick", Json::int(time.ticks()));
            put("event", Json::str("TIMER"));
            put("node", Json::str(node.to_string()));
            put("timer", Json::str(timer));
        }
        TraceEvent::Observed(time, node, note) => {
            let text = note.to_string();
            put("tick", Json::int(time.ticks()));
            put("event", Json::str("NOTE"));
            put("node", Json::str(node.to_string()));
            put("kind", Json::str(kind_of(&text)));
            put("note", Json::str(text));
        }
        TraceEvent::Crashed(time, node) => {
            put("tick", Json::int(time.ticks()));
            put("event", Json::str("CRASH"));
            put("node", Json::str(node.to_string()));
        }
        TraceEvent::Recovered(time, node) => {
            put("tick", Json::int(time.ticks()));
            put("event", Json::str("RECOVER"));
            put("node", Json::str(node.to_string()));
        }
        TraceEvent::Partitioned(time, side, rest) => {
            put("tick", Json::int(time.ticks()));
            put("event", Json::str("PARTITION"));
            put("side", names(side));
            put("rest", names(rest));
        }
        TraceEvent::Healed(time) => {
            put("tick", Json::int(time.ticks()));
            put("event", Json::str("HEAL"));
        }
        TraceEvent::ClockChanged(time, node, rate) => {
            put("tick", Json::int(time.ticks()));
            put("event", Json::str("CLOCK"));
            put("node", Json::str(node.to_string()));
            put("rate", Json::int(*rate));
        }
        TraceEvent::Input(time, node, input, delivered) => {
            let text = input.to_string();
            put("tick", Json::int(time.ticks()));
            put("event", Json::str("INPUT"));
            put("node", Json::str(node.to_string()));
            put("kind", Json::str(kind_of(&text)));
            put("body", Json::str(text));
            put("delivered", Json::Bool(*delivered));
        }
    }
    put("line", Json::str(trace_format::line(event)));
    Json::Object(fields)
}

fn message_fields<B: std::fmt::Display>(put: &mut impl FnMut(&str, Json), message: &Message<B>) {
    let body = message.body().to_string();
    put("message", Json::int(message.id()));
    put("from", Json::str(message.source().to_string()));
    put("to", Json::str(message.destination().to_string()));
    put("kind", Json::str(kind_of(&body)));
    put("body", Json::str(body));
}

fn names(nodes: &[crate::core::NodeId]) -> Json {
    Json::Array(
        nodes
            .iter()
            .map(|node| Json::str(node.to_string()))
            .collect(),
    )
}
