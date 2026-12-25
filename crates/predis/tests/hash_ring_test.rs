//! Port of tests/Predis/Cluster/Distributor/HashRingTest.php and
//! KetamaRingTest.php, which have the same tests (some of them in
//! tests/PHPUnit/PredisDistributorTestCase.php) with other numbers.
//!
//! Upstream: predis/predis tests/Predis/Cluster/Distributor/HashRingTest.php tests/Predis/Cluster/Distributor/KetamaRingTest.php

#![allow(
    clippy::needless_pass_by_value,
    reason = "a case of rstest gives its value away"
)]

use std::sync::atomic::{AtomicU32, Ordering};

use php2rs_compatibility_tools::value::{Value, ops};
use php2rs_predis_predis::ExceptionClass;
use php2rs_predis_predis::cluster::distributor::{Distributor, NodeHash};
use php2rs_predis_predis::cluster::{HashRing, KetamaRing};
use rstest::rstest;

use crate::recording::{array, member, recording, text};
use crate::support::{assert_same, assert_throws};

type ARing = Box<dyn Distributor<Node = String>>;

fn hash_ring() -> ARing {
    Box::new(HashRing::new())
}

fn ketama_ring() -> ARing {
    Box::new(KetamaRing::new())
}

/// The node `127.0.0.1:700$number`.
fn node(number: usize) -> String {
    format!("127.0.0.1:700{number}")
}

fn nodes(numbers: &[usize]) -> Vec<String> {
    numbers.iter().copied().map(node).collect()
}

/// `getNodes($distributor, $iterations)`.
fn get_nodes(ring: &dyn Distributor<Node = String>, iterations: usize) -> Vec<String> {
    (0..iterations)
        .map(|i| {
            let hash = ring.hash((i * i).to_string().as_bytes());
            ring.get_by_hash(hash).unwrap().clone()
        })
        .collect()
}

/// `getSampleDistribution()` with the nodes 0, 1 and 2.
fn add_three(ring: &mut ARing) {
    for number in 0..3 {
        ring.add(node(number), None);
    }
}

#[rstest]
#[case::hash_ring(hash_ring())]
#[case::ketama_ring(ketama_ring())]
fn testEmptyRingThrowsException(#[case] ring: ARing) {
    let message = "Cannot initialize an empty hashring.";
    // upstream asks for the hash 'nodehash'
    assert_throws(ring.get_by_hash(0), ExceptionClass::EmptyRing, message);
}

#[rstest]
#[case::hash_ring(hash_ring())]
#[case::ketama_ring(ketama_ring())]
fn testRemoveOnEmptyRingDoesNotThrowException(#[case] mut ring: ARing) {
    ring.remove(&"node".to_owned());
}

#[rstest]
#[case::hash_ring(hash_ring(), 0x9ef6_1f95)]
#[case::ketama_ring(ketama_ring(), 0x22f6_5838)]
fn testHash(#[case] ring: ARing, #[case] expected: u32) {
    assert_eq!(expected, ring.hash(b"foobar"));
}

#[rstest]
#[case::hash_ring(hash_ring())]
#[case::ketama_ring(ketama_ring())]
fn testSingleNodeInRing(#[case] mut ring: ARing) {
    ring.add(node(0), None);
    assert_eq!(nodes(&[0; 20]), get_nodes(&*ring, 20));
}

#[rstest]
#[case::hash_ring(hash_ring(), &[1, 1, 1, 2, 2, 1, 1, 0, 1, 2, 2, 2, 2, 0, 2, 2, 2, 0, 1, 2])]
#[case::ketama_ring(ketama_ring(), &[0, 1, 0, 2, 0, 1, 0, 1, 0, 2, 0, 0, 1, 0, 1, 2, 0, 2, 1, 2])]
fn testMultipleNodesInRing(#[case] mut ring: ARing, #[case] expected: &[usize]) {
    add_three(&mut ring);
    assert_eq!(nodes(expected), get_nodes(&*ring, 20));
}

#[rstest]
#[case::hash_ring(hash_ring(), &[1, 1, 1, 1, 1, 1, 1, 0, 1, 0])]
#[case::ketama_ring(ketama_ring(), &[0, 1, 0, 1, 0, 1, 0, 1, 0, 1])]
fn testSubsequendAddAndRemoveFromRing(#[case] mut ring: ARing, #[case] expected: &[usize]) {
    ring.add(node(0), None);
    assert_eq!(nodes(&[0; 10]), get_nodes(&*ring, 10));
    ring.add(node(1), None);
    assert_eq!(nodes(expected), get_nodes(&*ring, 10));
    ring.remove(&node(0));
    assert_eq!(nodes(&[1; 10]), get_nodes(&*ring, 10));
}

#[rstest]
#[case::hash_ring(hash_ring(), &[("uid:256", 1), ("uid:281", 1), ("uid:312", 0), ("uid:432", 1), ("uid:500", 2), ("uid:641", 0)])]
#[case::ketama_ring(ketama_ring(), &[("uid:256", 1), ("uid:281", 2), ("uid:312", 1), ("uid:432", 0), ("uid:500", 0), ("uid:641", 2)])]
fn testGetByValue(#[case] mut ring: ARing, #[case] expected: &[(&str, usize)]) {
    add_three(&mut ring);
    for (value, number) in expected {
        assert_eq!(
            &node(*number),
            ring.get(value.as_bytes()).unwrap(),
            "{value}"
        );
    }
}

#[rstest]
#[case::hash_ring(hash_ring(), &[(3_045_577_209, 1), (2_655_861_271, 1), (3_611_605_715, 0), (3_762_147_028, 1), (618_436_108, 2), (905_043_399, 0)])]
#[case::ketama_ring(ketama_ring(), &[(3_703_689_762, 1), (2_662_956_036, 2), (345_494_622, 1), (3_252_341_478, 0), (3_829_503_673, 0), (2_141_928_822, 2)])]
fn testGetByHash(#[case] mut ring: ARing, #[case] expected: &[(u32, usize)]) {
    add_three(&mut ring);
    for (hash, number) in expected {
        assert_eq!(&node(*number), ring.get_by_hash(*hash).unwrap(), "{hash}");
    }
}

#[rstest]
#[case::hash_ring(hash_ring(), &[(3_039_891_617, 1), (2_652_652_386, 1), (3_607_228_001, 0), (3_750_124_951, 1), (609_245_004, 2), (902_549_909, 0), (2_198_864_415, 1), (2_146_453_549, 2)])]
#[case::ketama_ring(ketama_ring(), &[(3_709_282_143, 1), (2_677_727_763, 2), (353_009_954, 1), (3_257_173_273, 0), (3_836_242_955, 0), (2_151_204_104, 2), (2_159_338_143, 2), (2_137_506_232, 0)])]
fn testGetBySlot(#[case] mut ring: ARing, #[case] expected: &[(u32, usize)]) {
    add_three(&mut ring);
    for (slot, number) in expected {
        assert_eq!(
            Some(&node(*number)),
            ring.get_by_slot(*slot).unwrap(),
            "{slot}"
        );
    }
    assert_eq!(None, ring.get_by_slot(0).unwrap());
}

/// A callback that counts its calls.
fn counting(calls: &'static AtomicU32) -> NodeHash<String> {
    Box::new(|node| {
        assert_eq!("127.0.0.1:7000", node);
        calls.fetch_add(1, Ordering::Relaxed);
        node.clone().into_bytes()
    })
}

#[rstest]
#[case::hash_ring(|calls| Box::new(HashRing::with(128, Some(counting(calls)))) as ARing)]
#[case::ketama_ring(|calls| Box::new(KetamaRing::with(counting(calls))) as ARing)]
fn testCallbackToGetNodeHash(#[case] ring: fn(&'static AtomicU32) -> ARing) {
    let calls: &'static AtomicU32 = Box::leak(Box::default());
    let mut ring = ring(calls);
    ring.add(node(0), None);
    get_nodes(&*ring, 10);
    assert_eq!(1, calls.load(Ordering::Relaxed));
}

/// The rings that `oracle/recorders/hash_rings.php` made in PHP: no test of
/// upstream has weights, or a hash before the first point of a ring or
/// after its last one.
#[test]
fn finds_the_slots_of_php() {
    let cases = recording("hash_rings");
    assert_eq!(16, cases.len());
    for case in &cases {
        let mut ring: ARing = if text(case, "class") == "HashRing" {
            let replicas = member(case, "replicas").map_or(0, ops::to_int);
            Box::new(HashRing::with(replicas, None))
        } else {
            ketama_ring()
        };
        let weights = array(member(case, "weights").unwrap());
        for (i, weight) in weights.values().enumerate() {
            ring.add(
                format!("node:{i}"),
                (!weight.is_null()).then(|| ops::to_int(weight)),
            );
        }
        for found in array(member(case, "found").unwrap()).values() {
            let found: Vec<&Value> = array(found).values().collect();
            let number = |i: usize| u32::try_from(ops::to_int(found[i])).unwrap();
            let hash = number(0);
            assert_eq!(number(1), ring.slot(hash).unwrap(), "{hash} {case:?}");
            let node = Value::from(ring.get_by_hash(hash).unwrap().as_str());
            assert_same(found[2], &node);
        }
    }
}
