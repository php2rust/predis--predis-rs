//! The connected test of `UNSUBSCRIBE` whose replies come in any order.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/SUNSUBSCRIBE_Test.php tests/Predis/Command/Redis/UNSUBSCRIBE_Test.php

use php2rs_compatibility_tools::value::{Key, Value};
use php2rs_predis_predis::{Exception, Response};

use rstest::rstest;

use crate::support::{assert_same, list, redis_8, reply, vals};

/// The channel of the reply `['unsubscribe', $channel, $count]`.
fn channel(response: Result<Response, Exception>) -> String {
    let response = reply(response);
    let channel = response.as_array().and_then(|r| r.get(&Key::Int(1)));
    let channel = channel.and_then(Value::as_string).expect("a channel");
    channel.to_string_lossy().into_owned()
}

#[rstest]
#[case::unsubscribe("subscribe", "unsubscribe")]
#[case::sunsubscribe("ssubscribe", "sunsubscribe")]
fn testUnsubscribesFromAllSubscribedChannels(#[case] subscribe: &str, #[case] unsubscribe: &str) {
    let Some((_lock, redis)) = redis_8() else {
        return;
    };
    for (count, name) in [(1, "channel:foo"), (2, "channel:bar")] {
        let expected = list(vals![subscribe, name, count]);
        assert_same(&expected, &reply(redis.call(subscribe, vals![name])));
    }

    let first = channel(redis.call(unsubscribe, Vec::new()));
    let second = channel(redis.connection().as_node().expect("one server").read());
    let mut channels = [first, second];
    channels.sort();
    assert_eq!(["channel:bar", "channel:foo"], channels);

    let echoed = reply(redis.call("echo", vals!["echoed"]));
    assert_same(&Value::from("echoed"), &echoed);
}
