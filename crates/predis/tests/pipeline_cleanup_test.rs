//! Port of tests/Predis/Pipeline/PipelineCleanupTest.php.
//!
//! Upstream: predis/predis tests/Predis/Pipeline/PipelineCleanupTest.php

use php2rs_compatibility_tools::php_array;
use php2rs_compatibility_tools::value::{Key, Value, random};
use php2rs_predis_predis::command::Definition;
use php2rs_predis_predis::pipeline::{Kind as PipelineKind, Pipeline};
use php2rs_predis_predis::{
    Client, Command, Exception, ExceptionClass, Options, Parameters, Response,
};
use rstest::rstest;

use crate::fake_connection::{FakeAggregate, FakeNode, Kind};
use crate::pipeline_test::client_of;
use crate::support::{assert_throws, client_with, keyed, reply, vals};

const INTERRUPTED: &str = "Interrupted pipeline";

/// The failure of the first `execute()`; the second one has nothing to
/// send.
#[track_caller]
fn assert_cleaned(client: &Client, node: &FakeNode, class: ExceptionClass) {
    let mut pipeline = Pipeline::new(client);
    pipeline.call("echo", vals!["first"]).unwrap();
    pipeline.call("exists", vals!["missing"]).unwrap();
    assert_throws(pipeline.execute(), class, INTERRUPTED);
    assert_eq!(Vec::<Response>::new(), pipeline.execute().unwrap());
    assert_eq!(1, node.count("disconnect"));
}

#[rstest]
#[case::write("write")]
#[case::read_response("readResponse")]
#[case::connection_by_command("getConnectionByCommand")]
fn testDisconnectsAfterFailureAndDiscardsRemainingCommands(
    #[case] method: &str,
    #[values(ExceptionClass::Runtime, ExceptionClass::TypeError)] class: ExceptionClass,
) {
    let failure = Exception::new(class, INTERRUPTED);
    if method == "getConnectionByCommand" {
        let route = move |_: &Command| Err(failure.clone());
        let cluster = FakeAggregate::routing(Kind::Cluster, Parameters::default(), route);
        cluster.node().set_connected();
        let client = Client::from_connection(cluster.connection(), Options::default());
        assert_cleaned(&client, cluster.node(), class);
        assert_eq!(1, cluster.routes());
        return;
    }
    let node = FakeNode::new();
    node.set_connected();
    if method == "write" {
        node.on_send_failures(vec![failure]);
    } else {
        node.on_read_response(move |_| Err(failure.clone()));
    }
    assert_cleaned(&client_of(&node, &[]), &node, class);
    assert_eq!(1, node.count(method));
}

#[rstest]
#[case::php_error(ExceptionClass::TypeError)]
#[case::exception(ExceptionClass::Runtime)]
fn testDiscardsQueuedCommandsAndResetsRunningStateAfterCallbackFailure(
    #[case] class: ExceptionClass,
) {
    let node = FakeNode::new();
    let client = client_of(&node, &[]);
    let mut pipeline = Pipeline::new(&client);
    let result = pipeline.execute_with(|pipe| {
        pipe.call("set", vals!["aborted-write", "value"])?;
        Err(Exception::new(class, "Callback failed"))
    });
    assert_throws(result, class, "Callback failed");
    assert_eq!(Vec::<Response>::new(), pipeline.execute().unwrap());
    for method in ["disconnect", "write", "readResponse"] {
        assert_eq!(0, node.count(method));
    }
}

#[rstest]
fn testClientReceivesCorrectRepliesAfterParserFailure(
    #[values(PipelineKind::Pipeline, PipelineKind::Atomic)] kind: PipelineKind,
    #[values(false, true)] is_persistent: bool,
) {
    let parameters = [("persistent", is_persistent.into())];
    let Some((_lock, client)) = client_with(&parameters, &[]) else {
        return;
    };
    let prefix = format!("pipeline-cleanup:{}:", random::mt_rand());
    let [hash, sorted, missing] =
        ["hash", "sorted", "missing"].map(|name| Value::from(format!("{prefix}{name}")));
    let fields = keyed(vec![(Key::from("field"), "value".into())]);
    reply(client.call("hmset", vec![hash.clone(), fields]));
    let members = keyed(vec![(Key::from("member"), 1_i64.into())]);
    reply(client.call("zadd", vec![sorted.clone(), members]));

    let definition = Definition::new("ECHO_", "ECHO").parser(|_, _| {
        let class = ExceptionClass::TypeError;
        Err(Exception::new(class, "Response parser failed"))
    });
    let mut command = Command::new(definition);
    command.set_arguments(php_array!["first"]).unwrap();
    let mut pipeline = match kind {
        PipelineKind::Atomic => Pipeline::atomic(&client).unwrap(),
        _ => Pipeline::new(&client),
    };
    pipeline.execute_command(command);
    pipeline.call("exists", vec![missing]).unwrap();
    let result = pipeline.execute();
    assert_throws(result, ExceptionClass::TypeError, "Response parser failed");

    assert!(!client.is_connected());
    let fields = keyed(vec![(Key::from("field"), "value".into())]);
    assert_eq!(fields, reply(client.call("hgetall", vec![hash.clone()])));
    let options = keyed(vec![(Key::from("withscores"), true.into())]);
    let range = vec![sorted.clone(), 0_i64.into(), (-1_i64).into(), options];
    let members = keyed(vec![(Key::from("member"), "1".into())]);
    assert_eq!(members, reply(client.call("zrange", range)));
    pipeline.call("echo", vals!["next"]).unwrap();
    assert_eq!(
        vec![Response::Value("next".into())],
        pipeline.execute().unwrap()
    );
    client.disconnect();
}
