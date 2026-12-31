//! A graph of operations, what of it is still to do, and which tensors share a piece of memory (`residual.rs`,
//! `memory_plan.rs`).
//!
//! All tensors have the same size here. The source gives a new tensor the smallest free slot that is large enough; with
//! one size, that is the first free one.

use super::Device;
use std::collections::{BTreeMap, BTreeSet};

/// A tensor's place in [`Graph::tensors`].
pub type Tensor = usize;

/// An operation, which makes one tensor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operation {
    pub makes: Tensor,
    pub from: Vec<Tensor>,
    /// Where it runs: the first of these that the run may still use. Every device is in it once.
    pub on: Vec<Device>,
    /// Its result has an infinite number in it.
    pub infinite: bool,
}

/// Operations in an order in which they can run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Graph {
    /// The names: first the inputs, then what each operation makes, in their order.
    pub tensors: Vec<String>,
    pub inputs: usize,
    pub operations: Vec<Operation>,
    pub returns: Vec<Tensor>,
}

/// A part of a graph that is still to do, by the places of its operations, and the tensors it starts from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rest {
    pub operations: Vec<usize>,
    pub starts_from: BTreeSet<Tensor>,
}

impl Graph {
    /// All of it.
    pub fn whole(&self) -> Rest {
        Rest {
            operations: (0..self.operations.len()).collect(),
            starts_from: (0..self.inputs).collect(),
        }
    }

    /// What is needed for the outputs when `available` is there already.
    pub fn rest(&self, available: &BTreeSet<Tensor>) -> Rest {
        let mut needed = BTreeSet::new();
        let mut starts_from = BTreeSet::new();
        let mut open = self.returns.clone();
        while let Some(tensor) = open.pop() {
            let maker = tensor.checked_sub(self.inputs);
            match maker.filter(|_| !available.contains(&tensor)) {
                Some(operation) if needed.insert(operation) => {
                    open.extend(&self.operations[operation].from);
                }
                Some(_) => {}
                None => {
                    starts_from.insert(tensor);
                }
            }
        }
        Rest {
            operations: needed.into_iter().collect(),
            starts_from,
        }
    }
}

/// For each device its slots, and which slot each tensor has there.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Slots {
    pub count: BTreeMap<Device, usize>,
    pub of: BTreeMap<(Device, Tensor), usize>,
}

/// Which tensors are in use on a device from which step to which, and so which of them can share a slot. A step is a
/// place in `rest.operations`, and `places` has the device of each.
pub fn slots(graph: &Graph, rest: &Rest, places: &[Device]) -> Slots {
    let mut used: BTreeMap<Device, BTreeMap<Tensor, (usize, usize)>> = BTreeMap::new();
    let mut touch = |device: Device, tensor: Tensor, step: usize| {
        let range = used
            .entry(device)
            .or_default()
            .entry(tensor)
            .or_insert((step, step));
        *range = (range.0.min(step), range.1.max(step));
    };
    let steps = || {
        rest.operations
            .iter()
            .map(|o| &graph.operations[*o])
            .zip(places)
    };
    for (step, (operation, device)) in steps().enumerate() {
        touch(*device, operation.makes, step);
        for tensor in &operation.from {
            touch(*device, *tensor, step);
        }
    }
    // Where a tensor is made, it stays until every other device has its copy, and the host if it is an output.
    for (made, home) in steps() {
        let mut copied: BTreeMap<Device, usize> = BTreeMap::new();
        for (step, (user, device)) in steps().enumerate() {
            if device != home && user.from.contains(&made.makes) {
                copied.entry(*device).or_insert(step);
            }
        }
        for step in copied.into_values() {
            touch(*home, made.makes, step);
        }
        if graph.returns.contains(&made.makes) {
            touch(*home, made.makes, rest.operations.len());
        }
    }
    let mut slots = Slots::default();
    for (device, ranges) in used {
        let mut order: Vec<(Tensor, (usize, usize))> = ranges.into_iter().collect();
        // Of two that begin together, what the rest starts from comes first.
        order.sort_by_key(|(t, (first, _))| (*first, !rest.starts_from.contains(t), *t));
        let mut busy_until: Vec<usize> = Vec::new();
        for (tensor, (first, last)) in order {
            let slot = match busy_until.iter().position(|until| *until < first) {
                Some(slot) => slot,
                None => {
                    busy_until.push(last);
                    busy_until.len() - 1
                }
            };
            busy_until[slot] = last;
            slots.of.insert((device, tensor), slot);
        }
        slots.count.insert(device, busy_until.len());
    }
    slots
}
