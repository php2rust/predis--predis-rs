//! Port of Predis\Command\Processor\ProcessorChain: processors that each
//! change a command, one after the other.
//!
//! Upstream: predis/predis src/Command/Processor/ProcessorChain.php

use super::{Processor, SharedProcessor};
use crate::command::Command;

/// `Predis\Command\Processor\ProcessorChain`.
#[derive(Debug, Clone, Default)]
pub struct ProcessorChain {
    processors: Vec<SharedProcessor>,
}

impl ProcessorChain {
    /// `new ProcessorChain($processors)`.
    pub fn new(processors: impl IntoIterator<Item = SharedProcessor>) -> Self {
        Self {
            processors: processors.into_iter().collect(),
        }
    }

    /// `add($processor)`.
    pub fn add(&mut self, processor: SharedProcessor) {
        self.processors.push(processor);
    }

    /// `remove($processor)`: the first place of this very object, if it is
    /// in the chain.
    pub fn remove(&mut self, processor: &SharedProcessor) {
        let place = self
            .processors
            .iter()
            .position(|p| SharedProcessor::ptr_eq(p, processor));
        if let Some(index) = place {
            self.processors.remove(index);
        }
    }

    /// `getProcessors()` and `getIterator()`.
    pub fn processors(&self) -> &[SharedProcessor] {
        &self.processors
    }

    /// `count()`.
    pub const fn len(&self) -> usize {
        self.processors.len()
    }

    /// `count() === 0`.
    pub const fn is_empty(&self) -> bool {
        self.processors.is_empty()
    }

    /// `$chain[$index]`; `None` when `isset($chain[$index])` is false.
    pub fn get(&self, index: usize) -> Option<&SharedProcessor> {
        self.processors.get(index)
    }

    /// `$chain[$index] = $processor`. After the end, the processor is
    /// added at the end; upstream leaves a gap there, and its `process()`
    /// then fails.
    pub fn set(&mut self, index: usize, processor: SharedProcessor) {
        match self.processors.get_mut(index) {
            Some(place) => *place = processor,
            None => self.processors.push(processor),
        }
    }

    /// `unset($chain[$index])`: the processors after it move up.
    pub fn unset(&mut self, index: usize) {
        if index < self.processors.len() {
            self.processors.remove(index);
        }
    }
}

impl Processor for ProcessorChain {
    fn process(&self, command: &mut Command) {
        for processor in &self.processors {
            processor.process(command);
        }
    }
}
