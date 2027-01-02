//! Port of tests/Predis/PubSub/DispatcherLoopTest.php. Upstream skips both
//! tests on CI only (`markTestSkippedOnCIEnvironment`); they run here
//! against the test server.
//!
//! Upstream: predis/predis tests/Predis/PubSub/DispatcherLoopTest.php

use std::cell::RefCell;
use std::ptr;

use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::Client;
use php2rs_predis_predis::consumer::pub_sub::{Consumer, DispatcherLoop};

use crate::support::{another_client, client_with, reply, vals};

const PARAMETERS: [(&str, Value); 1] = [("read_write_timeout", Value::Int(2))];

#[test]
fn testDispatcherLoopAgainstRedisServer() {
    let Some((_lock, producer)) = client_with(&PARAMETERS, &[]) else {
        return;
    };
    let consumer = another_client(&PARAMETERS, &[]);
    let calls01 = RefCell::new(Vec::new());
    let calls02 = RefCell::new(Vec::new());
    let calls03 = RefCell::new(Vec::new());
    let pubsub = Consumer::new(&consumer, None).unwrap();
    let mut dispatcher = DispatcherLoop::new(pubsub);
    let address: *const DispatcherLoop<'_, Client> = &raw const dispatcher;
    dispatcher
        .attach_callback(
            "function:01",
            Box::new(|argument, dispatcher| {
                assert!(ptr::eq(address, dispatcher));
                let quit = argument == Value::from("01:quit");
                calls01.borrow_mut().push(argument);
                if quit {
                    dispatcher.stop()?;
                }
                Ok(())
            }),
        )
        .unwrap();
    dispatcher
        .attach_callback(
            "function:02",
            Box::new(|argument, _| {
                calls02.borrow_mut().push(argument);
                Ok(())
            }),
        )
        .unwrap();
    dispatcher
        .attach_callback(
            "function:03",
            Box::new(|argument, _| {
                calls03.borrow_mut().push(argument);
                Ok(())
            }),
        )
        .unwrap();
    reply(producer.call("publish", vals!["function:01", "01:argument"]));
    reply(producer.call("publish", vals!["function:02", "02:argument"]));
    reply(producer.call("publish", vals!["function:01", "01:quit"]));
    dispatcher.run().unwrap();
    drop(dispatcher);
    assert_eq!(vals!["01:argument", "01:quit"], calls01.into_inner());
    assert_eq!(vals!["02:argument"], calls02.into_inner());
    assert_eq!(Vec::<Value>::new(), calls03.into_inner());
    assert_eq!(
        Value::from("PONG"),
        reply(consumer.call("ping", Vec::new()))
    );
}

#[test]
fn testDispatcherLoopAgainstRedisServerWithPrefix() {
    let Some((_lock, producer_non_pfx)) = client_with(&PARAMETERS, &[]) else {
        return;
    };
    let prefix = [("prefix", Value::from("foobar"))];
    let producer_pfx = another_client(&PARAMETERS, &prefix);
    let consumer = another_client(&PARAMETERS, &prefix);
    let calls = RefCell::new(Vec::new());
    let pubsub = Consumer::new(&consumer, None).unwrap();
    let mut dispatcher = DispatcherLoop::new(pubsub);
    let address: *const DispatcherLoop<'_, Client> = &raw const dispatcher;
    dispatcher
        .attach_callback(
            "callback",
            Box::new(|argument, dispatcher| {
                assert!(ptr::eq(address, dispatcher));
                calls.borrow_mut().push(argument);
                dispatcher.stop()
            }),
        )
        .unwrap();
    reply(producer_non_pfx.call("publish", vals!["callback", "arg:non-prefixed"]));
    reply(producer_pfx.call("publish", vals!["callback", "arg:prefixed"]));
    dispatcher.run().unwrap();
    drop(dispatcher);
    assert_eq!(vals!["arg:prefixed"], calls.into_inner());
    assert_eq!(
        Value::from("PONG"),
        reply(consumer.call("ping", Vec::new()))
    );
}
