<?php
// Records upstream's tests of the aggregate connections (clusters and
// replications), whose nodes are mock objects: runs each test method, checks
// its assertions and the calls that it expects of the mocks, and writes every
// call that the test makes on the aggregate, with what the aggregate did on
// its nodes. crates/predis/tests/recorded_connection_test.rs replays them.
//
// Run from the repository root:
//   docker run --rm -v $PWD:/w:ro -w /w php:8.4.27-cli-bookworm \
//     php -d display_errors=stderr oracle/recorders/connection_tests.php \
//     > crates/predis/tests/data/connection.json
//
// Output, one test a line:
//   {"file": ..., "test": method, "set": data set name,
//    "nodes": [the parameters of each], "calls": [...]}
// and each call:
//   {"on": number of the aggregate, "part": "slotMap" | "strategy" (the call
//    is on this object of it), "call": method, "with": arguments,
//    "events": [...], "returns": value | "throws": exception,
//    "seconds": if it took more than one}
// and each event, in the order in which the aggregate made them:
//   {"node": number, "call": method, "with": ..., "returns" | "throws": ...}
//   {"factory": true, "call": "create", ...}: a node that it made
//   {"pick": index, "of": count}: a random choice
// Values are written as command_tests.php writes them, and besides
// {"retry": count, "strategy": class, "arguments": [...]},
// {"node": number}, {"command": id, "arguments": [...], "raw": true},
// {"parameters": {...}}, {"error": message}, {"status": payload},
// {"runs": [[first key, last key, value], ...]} (a large array), and
// {"factory"|"closure": true}. An exception is {"class": ..., "message": ...,
// "node": the one that it names}.

declare(strict_types=1);

namespace Recorder;

/**
 * PHP's serialize() of a connection has no counterpart in Rust, and Relay is
 * an extension of PHP; testRetryCommandFailureOnCustomRetryConfiguration()
 * uses a stream and has a Rust test of its own, as have the others, which
 * only look at the objects that the aggregate was made with.
 */
const NOT_RECORDED = [
    'testCanBeSerialized',
    'testMethodSerializeCanSerializeWholeObject',
    'testCreatesRelayConnectionsCluster',
    'testRetryCommandFailureOnCustomRetryConfiguration',
    'testAcceptsCustomConnectionFactory',
    'testUsesRedisClusterStrategyByDefault',
    'testAcceptsCustomClusterStrategy',
    'testExposesCommandHashStrategy',
    'testExposesReplicationStrategy',
    'testMethodGetReplicationStrategyReturnsInstance',
    // It asks the servers again and again for some time.
    'testReadThrowsTimeoutExceptionWhenNoConnectionHasDataToRead',
    // They change the private properties of the aggregate.
    'testUpdateSentinelsInheritsParametersFromQueriedSentinel',
    'testGetParametersReturnsParametersFromArrayAfterQuerySentinel',
    'testGetParametersReturnsNullWhenNoConnectionsAvailable',
];

require __DIR__ . '/lib/recorder.php';
require __DIR__ . '/lib/trace.php';
require ROOT . '/tests/PHPUnit/PredisTestCase.php';

mt_srand(1);
$lines = [];
$names = ['Cluster/PredisCluster', 'Cluster/RedisCluster', 'Replication/MasterSlaveReplication', 'Replication/SentinelReplication'];
foreach ($names as $path) {
    $file = "tests/Predis/Connection/{$path}Test.php";
    load(ROOT . "/$file", [
        '/\$reflection->getValue\(\$replication\)/' => '$replication->sentinels()',
    ]);
    $class = new \ReflectionClass('Predis\\Connection\\' . str_replace('/', '\\', $path) . 'Test');
    foreach ($class->getMethods(\ReflectionMethod::IS_PUBLIC) as $method) {
        $test = $method->getName();
        if (!str_starts_with($test, 'test') || in_array($test, NOT_RECORDED, true)) {
            continue;
        }
        foreach (dataSets($method, $class->newInstance()) as $set => $arguments) {
            Trace::reset();
            $name = "{$class->getShortName()}::$test" . ($set === '' ? '' : "#$set");
            try {
                $class->newInstance()->runBare($test, $arguments);
                Mocks::verify();
            } catch (\Throwable $e) {
                throw new \RuntimeException("$name: {$e->getMessage()}", 0, $e);
            }
            if (Trace::$calls === []) {
                throw new \LogicException("$name calls no aggregate");
            }
            $lines[] = json(['file' => $file, 'test' => $test] + ($set === '' ? [] : ['set' => $set])
                + ['nodes' => Trace::nodes(), 'calls' => Trace::$calls]);
        }
    }
}
echo "[\n", implode(",\n", $lines), "\n]\n";
