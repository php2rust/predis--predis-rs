//! Port of tests/Predis/Command/Processor/ProcessorChainTest.php.
//!
//! Upstream: predis/predis tests/Predis/Command/Processor/ProcessorChainTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the tests compare processors by identity, as assertSame() does"
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use php2rs_predis_predis::Command;
use php2rs_predis_predis::processor::{Processor, ProcessorChain};

/// A mock of `ProcessorInterface` that counts its calls.
#[derive(Debug, Default)]
struct Mock(AtomicUsize);

impl Processor for Mock {
    fn process(&self, _command: &mut Command) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
}

fn mock() -> Arc<dyn Processor> {
    Arc::new(Mock::default())
}

/// `assertSame($processors, $chain->getProcessors())`.
#[track_caller]
fn assert_processors(expected: &[Arc<dyn Processor>], actual: &[Arc<dyn Processor>]) {
    assert_eq!(expected.len(), actual.len());
    for (expected, actual) in expected.iter().zip(actual) {
        assert!(Arc::ptr_eq(expected, actual), "another processor");
    }
}

#[test]
fn testConstructor() {
    let chain = ProcessorChain::default();
    let processor: &dyn Processor = &chain;
    processor.process(&mut Command::raw("PING", Vec::new()));
    assert!(chain.is_empty());
}

#[test]
fn testConstructorWithProcessorsArray() {
    let processors = [mock(), mock()];
    let chain = ProcessorChain::new(processors.clone());
    assert_processors(&processors, chain.processors());
}

#[test]
fn testCountProcessors() {
    assert_eq!(2, ProcessorChain::new([mock(), mock()]).len());
}

#[test]
fn testAddProcessors() {
    let processors = [mock(), mock()];
    let mut chain = ProcessorChain::default();
    chain.add(Arc::clone(&processors[0]));
    chain.add(Arc::clone(&processors[1]));
    assert_processors(&processors, chain.processors());
}

#[test]
fn testAddMoreProcessors() {
    let processors = [mock(), mock(), mock(), mock()];
    let mut chain = ProcessorChain::new(processors[..2].to_vec());
    chain.add(Arc::clone(&processors[2]));
    chain.add(Arc::clone(&processors[3]));
    assert_processors(&processors, chain.processors());
}

#[test]
fn testRemoveProcessors() {
    let processors = [mock(), mock()];
    let mut chain = ProcessorChain::new(processors.clone());
    chain.remove(&processors[0]);
    assert_processors(&processors[1..], chain.processors());
    chain.remove(&processors[1]);
    assert!(chain.is_empty());
}

#[test]
fn testRemoveProcessorNotInChain() {
    let processors = [mock(), mock()];
    let mut chain = ProcessorChain::new(processors.clone());
    chain.remove(&mock());
    assert_processors(&processors, chain.processors());
}

#[test]
fn testRemoveProcessorFromEmptyChain() {
    let mut chain = ProcessorChain::default();
    assert!(chain.is_empty());
    chain.remove(&mock());
    assert!(chain.is_empty());
}

#[test]
fn testOffsetGet() {
    let processors = [mock(), mock()];
    let chain = ProcessorChain::new(processors.clone());
    assert!(Arc::ptr_eq(&processors[0], chain.get(0).unwrap()));
    assert!(Arc::ptr_eq(&processors[1], chain.get(1).unwrap()));
}

#[test]
fn testOffsetIsset() {
    let chain = ProcessorChain::new([mock(), mock()]);
    assert!(chain.get(0).is_some());
    assert!(chain.get(1).is_some());
    assert!(chain.get(2).is_none());
}

#[test]
fn testOffsetSet() {
    let processor = mock();
    let mut chain = ProcessorChain::default();
    chain.set(0, Arc::clone(&processor));
    assert!(Arc::ptr_eq(&processor, chain.get(0).unwrap()));
}

#[test]
fn testGetIterator() {
    let processors = [mock(), mock()];
    let chain = ProcessorChain::new(processors.clone());
    let iterated: Vec<_> = chain.processors().iter().map(Arc::clone).collect();
    assert_processors(&processors, &iterated);
}

#[test]
fn testProcessChain() {
    let mocks = [Arc::new(Mock::default()), Arc::new(Mock::default())];
    let processors = mocks.clone().map(|mock| mock as Arc<dyn Processor>);
    let chain = ProcessorChain::new(processors);
    chain.process(&mut Command::raw("PING", Vec::new()));
    for mock in mocks {
        assert_eq!(1, mock.0.load(Ordering::Relaxed));
    }
}

/// `unset($chain[$index])`, which upstream has no test of.
#[test]
fn unset_moves_the_next_processors_up() {
    let processors = [mock(), mock(), mock()];
    let mut chain = ProcessorChain::new(processors.clone());
    chain.unset(0);
    chain.unset(5);
    assert_processors(&processors[1..], chain.processors());
}
