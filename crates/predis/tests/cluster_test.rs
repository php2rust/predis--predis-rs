//! The connected tests of `CLUSTER`, whose replies are the state of the cluster.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/CLUSTER_Test.php

use std::thread;
use std::time::Duration;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};

use crate::support::{Server, list, reply, server};

/// Waits until the masters agree on the owner of each slot again: the next
/// tests use the same cluster.
fn wait_for_agreement(server: &Server) {
    let masters = server.masters();
    // [first slot, last slot, master] of each range
    let owners = |row: &Value| {
        let row = row.as_array().expect("an array").values().take(3);
        list(row.cloned().collect())
    };
    for _ in 0..100 {
        let views: Vec<Vec<Value>> = masters
            .iter()
            .map(|master| {
                let slots = master.execute_raw(&["CLUSTER".into(), "SLOTS".into()]);
                let (slots, _) = slots.unwrap();
                let slots = slots.as_array().expect("an array");
                slots.values().map(owners).collect()
            })
            .collect();
        let is_same = |a: &[Value], b: &[Value]| {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.identical(b))
        };
        if views.iter().all(|view| is_same(view, &views[0])) {
            return;
        }
        thread::sleep(Duration::from_millis(200));
    }
    panic!("the masters do not agree on their slots");
}

#[test]
fn testAddSlotsRangeToGivenNode() {
    let Some((_lock, server)) = server("cluster") else {
        return;
    };
    let redis = server.client(&PhpArray::new());
    reply(redis.call("FLUSHDB", Vec::new()));
    let cluster = redis.container("cluster").unwrap();

    // Upstream takes the first shard that has slots: their first and last.
    let shards = reply(cluster.call("shards", Vec::new()));
    let slots = shards
        .as_array()
        .expect("an array")
        .values()
        .find_map(|shard| {
            let slots = shard.as_array()?.get(&Key::Int(1))?.as_array()?;
            (!slots.is_empty()).then(|| slots.values().take(2).cloned().collect::<Vec<_>>())
        });
    let slots = slots.expect("a shard has slots");
    for method in ["delSlotsRange", "addSlotsRange"] {
        assert!(
            cluster.call(method, slots.clone()).unwrap().is_ok(),
            "{method}"
        );
    }
    wait_for_agreement(&server);
}

#[test]
fn testLinksReturnsClusterPeerLinks() {
    let Some((_lock, server)) = server("cluster") else {
        return;
    };
    let redis = server.client(&PhpArray::new());
    reply(redis.call("FLUSHDB", Vec::new()));
    let cluster = redis.container("cluster").unwrap();
    assert!(reply(cluster.call("links", Vec::new())).is_truthy());
}
