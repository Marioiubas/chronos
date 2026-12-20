//! One end of a worker session as the model carries it (ADR-0047): frames in sequence, each acknowledged at once,
//! the receiver taking only the next one in order (go-back-N), and the sender resending everything unacknowledged
//! when its retransmission timer fires, the timer doubling from 1 tick to 120 s. This stands for TCP, which is
//! ordered and reliable on a live connection; the network under it reorders, loses, and partitions single messages.

use super::{Body, Msg, RTO_FIRST, RTO_MAX};
use std::collections::VecDeque;

#[derive(Debug, Clone)]
pub struct Link {
    pub conn: u32,
    next_seq: u64,
    unacked: VecDeque<(u64, Msg)>,
    expected: u64,
    rto: i64,
}

/// What a received frame gives: the message to act on, if it was the next in order, and the acknowledgment to send.
pub struct Received {
    pub message: Option<Msg>,
    pub ack: Body,
}

impl Link {
    pub fn new(conn: u32) -> Link {
        Link {
            conn,
            next_seq: 1,
            unacked: VecDeque::new(),
            expected: 1,
            rto: RTO_FIRST,
        }
    }

    fn cumulative(&self) -> u64 {
        self.expected - 1
    }

    /// A frame for `msg`, kept until it is acknowledged.
    pub fn send(&mut self, msg: Msg) -> Body {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.unacked.push_back((seq, msg.clone()));
        Body::Frame {
            conn: self.conn,
            seq,
            ack: self.cumulative(),
            msg,
        }
    }

    pub fn has_unacked(&self) -> bool {
        !self.unacked.is_empty()
    }

    /// The current retransmission timeout.
    pub fn rto(&self) -> i64 {
        self.rto
    }

    /// Drops what `ack` covers; true when it covered something (the timer then starts over at its first value).
    pub fn acknowledged(&mut self, ack: u64) -> bool {
        let mut advanced = false;
        while self.unacked.front().is_some_and(|(seq, _)| *seq <= ack) {
            self.unacked.pop_front();
            advanced = true;
        }
        if advanced {
            self.rto = RTO_FIRST;
        }
        advanced
    }

    /// A data frame: its acknowledgment is applied, and its message is taken only if it is the next in order.
    pub fn receive(&mut self, seq: u64, ack: u64, msg: &Msg) -> Received {
        self.acknowledged(ack);
        let message = if seq == self.expected {
            self.expected += 1;
            Some(msg.clone())
        } else {
            None
        };
        Received {
            message,
            ack: Body::Ack {
                conn: self.conn,
                ack: self.cumulative(),
            },
        }
    }

    /// Every unacknowledged frame again, in order, with the current acknowledgment; the timeout doubles.
    pub fn retransmit(&mut self) -> Vec<Body> {
        self.rto = (self.rto * 2).min(RTO_MAX);
        let ack = self.cumulative();
        self.unacked
            .iter()
            .map(|(seq, msg)| Body::Frame {
                conn: self.conn,
                seq: *seq,
                ack,
                msg: msg.clone(),
            })
            .collect()
    }
}
