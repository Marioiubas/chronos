//! The cluster a run uses (ADR-0015), ported from Java's `ClusterShape`: how many Raft members, on a full mesh, and
//! their timing, and optionally the latency of every link (ADR-0017), the servers' regions (ADR-0035), a snapshot
//! threshold (ADR-0020), a session timeout (ADR-0023), a bound on open sessions (ADR-0030), every link's bandwidth and
//! a snapshot chunk (ADR-0034), and a disk (ADR-0038). Without a field, a scenario keeps its own.

use crate::app::options::number;
use crate::consensus::RaftConfig;
use crate::error::{argument, Result};
use crate::network::{Mesh, NetworkConditions};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterShape {
    pub nodes: i32,
    pub timeout_min: i64,
    pub timeout_max: i64,
    pub heartbeat: i64,
    pub latency: Option<i64>,
    pub snapshot: Option<i32>,
    pub expiry: Option<i64>,
    pub max_sessions: Option<i32>,
    pub bandwidth: Option<i32>,
    pub chunk: Option<i32>,
    pub regions: Option<String>,
    pub far: Option<i64>,
    pub disk: Option<i32>,
    pub persist_later: bool,
    pub torn: bool,
}

/// ADR-0035: regions without the latency between two, or the reverse.
const TOGETHER: &str = "A cluster names its regions and the latency between them together";

/// The optional fields of a cluster line, in the order they must appear.
const OPTIONAL_FIELDS: [&str; 11] = [
    "latency",
    "regions",
    "far",
    "bandwidth",
    "snapshot",
    "chunk",
    "expiry",
    "maxsessions",
    "disk",
    "persist",
    "torn",
];

impl ClusterShape {
    /// A shape of `nodes` with this timing alone: each scenario keeps its own latency, threshold, and the rest.
    pub fn timed(
        nodes: i32,
        timeout_min: i64,
        timeout_max: i64,
        heartbeat: i64,
    ) -> Result<ClusterShape> {
        ClusterShape {
            nodes,
            timeout_min,
            timeout_max,
            heartbeat,
            latency: None,
            snapshot: None,
            expiry: None,
            max_sessions: None,
            bandwidth: None,
            chunk: None,
            regions: None,
            far: None,
            disk: None,
            persist_later: false,
            torn: false,
        }
        .checked()
    }

    /// `nodes` members with the timing of `config`.
    pub fn of(nodes: i32, config: &RaftConfig) -> Result<ClusterShape> {
        ClusterShape::timed(
            nodes,
            config.election_timeout_min,
            config.election_timeout_max,
            config.heartbeat_interval,
        )
    }

    /// Java's compact constructor: the same checks in the same order.
    pub fn checked(self) -> Result<ClusterShape> {
        if self.nodes < 1 {
            return argument("A cluster needs at least one node");
        }
        if self.latency.is_some_and(|ticks| ticks < 1) {
            return argument("A cluster's latency is at least 1 tick");
        }
        if self.regions.is_some() != self.far.is_some() {
            return argument(TOGETHER);
        }
        if let (Some(letters), Some(far)) = (&self.regions, self.far) {
            let Some(latency) = self.latency else {
                return argument("A cluster with regions names its latency within a region too");
            };
            if letters.chars().count() != self.nodes as usize {
                return argument(format!(
                    "regions={letters} places {} servers, not {}",
                    letters.chars().count(),
                    self.nodes
                ));
            }
            Mesh::placed(latency, letters, far)?;
        }
        // The timing, the threshold, the timeout, the bound, the chunk, and the disk through the type that will use
        // them, applied in Java's order of withers.
        let mut config = RaftConfig::new(self.timeout_min, self.timeout_max, self.heartbeat);
        if let Ok(base) = &config {
            config = RaftConfig {
                snapshot_threshold: self.snapshot.unwrap_or(0),
                session_timeout: self.expiry.unwrap_or(0),
                ..*base
            }
            .checked();
        }
        let config = config?;
        let config = RaftConfig {
            max_sessions: self.max_sessions.unwrap_or(0),
            ..config
        }
        .checked()?;
        let config = RaftConfig {
            snapshot_chunk: self.chunk.unwrap_or(0),
            ..config
        }
        .checked()?;
        let config = RaftConfig {
            disk_delay: self.disk.unwrap_or(0),
            ..config
        }
        .checked()?;
        let config = RaftConfig {
            persist_later: self.persist_later,
            ..config
        }
        .checked()?;
        RaftConfig {
            torn_writes: self.torn,
            ..config
        }
        .checked()?;
        if self.disk == Some(0) {
            return argument(
                "A cluster's disk takes at least 1 tick to sync; leave disk= out for none",
            );
        }
        NetworkConditions::FIXED.with_bandwidth(self.bandwidth.unwrap_or(0))?;
        Ok(self)
    }

    /// `conditions` with this shape's bandwidth when it names one (ADR-0034); unchanged otherwise.
    pub fn apply_to_conditions(&self, conditions: NetworkConditions) -> Result<NetworkConditions> {
        match self.bandwidth {
            Some(records) => conditions.with_bandwidth(records),
            None => Ok(conditions),
        }
    }

    /// The links a scenario builds on this shape (ADR-0035): its regions, with its latency within one and its far
    /// latency between two; else one latency for every link, its own or `own`, the scenario's.
    pub fn mesh_or(&self, own: i64) -> Result<Mesh> {
        match (&self.regions, self.latency, self.far) {
            (Some(letters), Some(latency), Some(far)) => Mesh::placed(latency, letters, far),
            _ => Mesh::uniform(self.latency.unwrap_or(own)),
        }
    }

    /// `config` with this shape's timing, and its threshold, timeout, bound, and chunk when it names them; every
    /// other setting stays. A disk named here replaces the scenario's, with this shape's rule and tears (ADR-0038).
    pub fn apply_to(&self, config: &RaftConfig) -> Result<RaftConfig> {
        let applied = RaftConfig {
            election_timeout_min: self.timeout_min,
            election_timeout_max: self.timeout_max,
            heartbeat_interval: self.heartbeat,
            snapshot_threshold: self.snapshot.unwrap_or(config.snapshot_threshold),
            session_timeout: self.expiry.unwrap_or(config.session_timeout),
            max_sessions: self.max_sessions.unwrap_or(config.max_sessions),
            snapshot_chunk: self.chunk.unwrap_or(config.snapshot_chunk),
            ..*config
        }
        .checked()?;
        match self.disk {
            Some(ticks) => {
                let with_delay = RaftConfig {
                    disk_delay: ticks,
                    ..applied
                }
                .checked()?;
                let with_rule = RaftConfig {
                    persist_later: self.persist_later,
                    ..with_delay
                }
                .checked()?;
                RaftConfig {
                    torn_writes: self.torn,
                    ..with_rule
                }
                .checked()
            }
            None => Ok(applied),
        }
    }

    /// The identity columns this shape adds after `scenario`, in Java's order.
    pub fn columns(&self) -> Vec<String> {
        let mut columns: Vec<&str> = vec!["nodes", "timeout_min", "timeout_max", "heartbeat"];
        if self.latency.is_some() {
            columns.push("latency");
        }
        if self.regions.is_some() {
            columns.extend(["regions", "far"]);
        }
        if self.bandwidth.is_some() {
            columns.push("bandwidth");
        }
        if self.snapshot.is_some() {
            columns.push("snapshot");
        }
        if self.chunk.is_some() {
            columns.push("chunk");
        }
        if self.expiry.is_some() {
            columns.push("expiry");
        }
        if self.max_sessions.is_some() {
            columns.push("max_sessions");
        }
        if self.disk.is_some() {
            columns.extend(["disk", "persist", "torn"]);
        }
        columns.into_iter().map(String::from).collect()
    }

    /// The cells of [`ClusterShape::columns`], in that order.
    pub fn cells(&self) -> Vec<String> {
        let mut cells = vec![
            self.nodes.to_string(),
            self.timeout_min.to_string(),
            self.timeout_max.to_string(),
            self.heartbeat.to_string(),
        ];
        if let Some(ticks) = self.latency {
            cells.push(ticks.to_string());
        }
        if let (Some(letters), Some(far)) = (&self.regions, self.far) {
            cells.push(letters.clone());
            cells.push(far.to_string());
        }
        for value in [self.bandwidth, self.snapshot, self.chunk]
            .into_iter()
            .flatten()
        {
            cells.push(value.to_string());
        }
        if let Some(ticks) = self.expiry {
            cells.push(ticks.to_string());
        }
        if let Some(sessions) = self.max_sessions {
            cells.push(sessions.to_string());
        }
        if let Some(ticks) = self.disk {
            cells.push(ticks.to_string());
            cells.push(if self.persist_later { "later" } else { "first" }.into());
            cells.push(if self.torn { "on" } else { "off" }.into());
        }
        cells
    }

    /// The plan text after `cluster`, for example `nodes=5 timeout=20-40 heartbeat=8 latency=2`.
    pub fn format(&self) -> String {
        let mut text = format!(
            "nodes={} timeout={}-{} heartbeat={}",
            self.nodes, self.timeout_min, self.timeout_max, self.heartbeat
        );
        if let Some(ticks) = self.latency {
            text += &format!(" latency={ticks}");
        }
        if let (Some(letters), Some(far)) = (&self.regions, self.far) {
            text += &format!(" regions={letters} far={far}");
        }
        if let Some(records) = self.bandwidth {
            text += &format!(" bandwidth={records}");
        }
        if let Some(entries) = self.snapshot {
            text += &format!(" snapshot={entries}");
        }
        if let Some(records) = self.chunk {
            text += &format!(" chunk={records}");
        }
        if let Some(ticks) = self.expiry {
            text += &format!(" expiry={ticks}");
        }
        if let Some(sessions) = self.max_sessions {
            text += &format!(" maxsessions={sessions}");
        }
        if let Some(ticks) = self.disk {
            text += &format!(" disk={ticks}");
            if self.persist_later {
                text += " persist=later";
            }
            if self.torn {
                text += " torn=on";
            }
        }
        text
    }

    /// A short name for files, for example `n5-t20-40-h8-lat2`.
    pub fn tag(&self) -> String {
        let mut text = format!(
            "n{}-t{}-{}-h{}",
            self.nodes, self.timeout_min, self.timeout_max, self.heartbeat
        );
        if let Some(ticks) = self.latency {
            text += &format!("-lat{ticks}");
        }
        if let (Some(letters), Some(far)) = (&self.regions, self.far) {
            text += &format!("-regions-{letters}-far{far}");
        }
        if let Some(records) = self.bandwidth {
            text += &format!("-bw{records}");
        }
        if let Some(entries) = self.snapshot {
            text += &format!("-snap{entries}");
        }
        if let Some(records) = self.chunk {
            text += &format!("-chunk{records}");
        }
        if let Some(ticks) = self.expiry {
            text += &format!("-exp{ticks}");
        }
        if let Some(sessions) = self.max_sessions {
            text += &format!("-max{sessions}");
        }
        if let Some(ticks) = self.disk {
            text += &format!("-disk{ticks}");
            if self.persist_later {
                text += "-later";
            }
            if self.torn {
                text += "-torn";
            }
        }
        text
    }

    /// Reads the text [`ClusterShape::format`] writes, with the fields in that order; `regions=` and `far=` come
    /// together, right after the latency (ADR-0035).
    pub fn parse(text: &str) -> Result<ClusterShape> {
        let fields: Vec<&str> = text.split(' ').collect();
        if fields.len() < 3
            || !fields[0].starts_with("nodes=")
            || !fields[1].starts_with("timeout=")
            || !fields[2].starts_with("heartbeat=")
        {
            return syntax();
        }
        let timeout: Vec<&str> = fields[1]["timeout=".len()..].split('-').collect();
        if timeout.len() != 2 {
            return argument(format!("Expected timeout=MIN-MAX but got {}", fields[1]));
        }
        let mut shape = ClusterShape::timed(
            number(&fields[0]["nodes=".len()..])?,
            number(timeout[0])?,
            number(timeout[1])?,
            number(&fields[2]["heartbeat=".len()..])?,
        )?;
        let mut field = 3;
        let mut letters: Option<String> = None;
        let mut disk: Option<i32> = None;
        let mut later = false;
        let mut torn = false;
        for key in OPTIONAL_FIELDS {
            let Some(value) = fields
                .get(field)
                .and_then(|text| text.strip_prefix(key))
                .and_then(|rest| rest.strip_prefix('='))
            else {
                continue;
            };
            match key {
                "latency" => shape.latency = Some(number(value)?),
                "regions" => letters = Some(value.to_string()),
                "far" => {
                    let Some(letters) = &letters else {
                        return argument(TOGETHER);
                    };
                    shape.regions = Some(letters.clone());
                    shape.far = Some(number(value)?);
                }
                "bandwidth" => shape.bandwidth = Some(number(value)?),
                "snapshot" => shape.snapshot = Some(number(value)?),
                "chunk" => shape.chunk = Some(number(value)?),
                "expiry" => shape.expiry = Some(number(value)?),
                "maxsessions" => shape.max_sessions = Some(number(value)?),
                "disk" => disk = Some(number(value)?),
                "persist" => {
                    later = match value {
                        "first" => false,
                        "later" => true,
                        _ => return argument("Expected persist=first or persist=later"),
                    }
                }
                _ => {
                    torn = match value {
                        "on" => true,
                        "off" => false,
                        _ => return argument("Expected torn=on or torn=off"),
                    }
                }
            }
            // Each wither in Java checks the shape it makes.
            if key != "regions" && key != "disk" && key != "persist" && key != "torn" {
                shape = shape.checked()?;
            }
            field += 1;
        }
        if field != fields.len() {
            return syntax();
        }
        if letters.is_some() && shape.regions.is_none() {
            return argument(TOGETHER);
        }
        if disk.is_none()
            && (later || torn || text.contains(" persist=") || text.contains(" torn="))
        {
            return argument("persist= and torn= follow disk=TICKS (ADR-0038)");
        }
        match disk {
            None => Ok(shape),
            Some(ticks) => ClusterShape {
                disk: Some(ticks),
                persist_later: later,
                torn,
                ..shape
            }
            .checked(),
        }
    }
}

fn syntax<T>() -> Result<T> {
    argument(
        "Expected cluster nodes=N timeout=MIN-MAX heartbeat=TICKS [latency=TICKS] [regions=LETTERS far=TICKS] \
         [bandwidth=RECORDS] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [maxsessions=N] \
         [disk=TICKS [persist=first|later] [torn=on|off]]",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(nodes: i32, min: i64, max: i64, heartbeat: i64) -> ClusterShape {
        ClusterShape::timed(nodes, min, max, heartbeat).unwrap()
    }

    #[test]
    fn validates_nodes_and_timing() {
        assert_eq!(1, shape(1, 2, 2, 1).nodes);
        assert!(ClusterShape::timed(0, 20, 40, 8).is_err());
        assert!(ClusterShape::timed(-3, 20, 40, 8).is_err());
        assert!(ClusterShape::timed(5, 20, 40, 20).is_err());
        assert!(ClusterShape::timed(5, 20, 40, 0).is_err());
        assert!(ClusterShape::timed(5, 40, 20, 8).is_err());
        assert_eq!(19, shape(5, 20, 20, 19).heartbeat);
    }

    #[test]
    fn formats_parses_and_names_itself() {
        let s = shape(7, 30, 60, 12);
        assert_eq!("nodes=7 timeout=30-60 heartbeat=12", s.format());
        assert_eq!(s, ClusterShape::parse(&s.format()).unwrap());
        assert_eq!("n7-t30-60-h12", s.tag());
        assert_eq!(vec!["7", "30", "60", "12"], s.cells());
        assert_eq!(
            vec!["nodes", "timeout_min", "timeout_max", "heartbeat"],
            s.columns()
        );
        for bad in [
            "",
            "nodes=7",
            "nodes=7 timeout=30-60",
            "nodes=7 timeout=30-60 heartbeat=12 ",
            " nodes=7 timeout=30-60 heartbeat=12",
            "timeout=30-60 nodes=7 heartbeat=12",
            "nodes=7 timeout=30-60 beat=12",
            "nodes=7 timeout=30 heartbeat=12",
            "nodes=7 timeout=30-40-60 heartbeat=12",
            "nodes=7 timeout=-30-60 heartbeat=12",
            "nodes=seven timeout=30-60 heartbeat=12",
            "nodes=7 timeout=30-60 heartbeat=",
            "nodes=7  timeout=30-60 heartbeat=12",
            "nodes=5 timeout=20-40 heartbeat=8 latency=0",
            "nodes=5 timeout=20-40 heartbeat=8 latency=2 latency=2",
            "nodes=5 timeout=20-40 heartbeat=8 snapshot=8 latency=2",
            "nodes=5 timeout=20-40 heartbeat=8 snapshot=-1",
            "nodes=5 timeout=20-40 heartbeat=8 regions=ab",
            "nodes=5 timeout=20-40 heartbeat=8 far=8",
        ] {
            assert!(ClusterShape::parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn optional_fields_come_in_order_in_text_tags_and_cells() {
        for (text, tag, last) in [
            (
                "nodes=5 timeout=20-40 heartbeat=8 latency=4",
                "n5-t20-40-h8-lat4",
                "4",
            ),
            (
                "nodes=5 timeout=20-40 heartbeat=8 snapshot=8",
                "n5-t20-40-h8-snap8",
                "8",
            ),
            (
                "nodes=5 timeout=20-40 heartbeat=8 latency=2 snapshot=16",
                "n5-t20-40-h8-lat2-snap16",
                "16",
            ),
            (
                "nodes=5 timeout=20-40 heartbeat=8 expiry=60",
                "n5-t20-40-h8-exp60",
                "60",
            ),
        ] {
            let parsed = ClusterShape::parse(text).unwrap();
            assert_eq!(text, parsed.format());
            assert_eq!(tag, parsed.tag());
            assert_eq!(Some(&last.to_string()), parsed.cells().last());
            assert_eq!(parsed.columns().len(), parsed.cells().len());
        }
    }
}
