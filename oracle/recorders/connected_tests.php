<?php
// Records upstream's connected command tests (`@group connected`): runs each
// test method with each of its data sets against a Redis server, checks its
// assertions, and writes every call that the test makes on a client, with the
// reply. crates/predis/tests/connected_command_test.rs makes the same calls
// against the same server and compares the replies.
//
// Run from the repository root, with the server in the environment as
// README.md ("Recorded tests") shows:
//   php -d display_errors=stderr oracle/recorders/connected_tests.php \
//     standalone > redis_8.json
// The first argument `cluster` runs the tests of `@group cluster` instead,
// against REDIS_CLUSTER_ENDPOINTS. Each further argument is a recording whose
// tests are left out: those that an earlier server has run. A test whose
// requirements the server does not meet is left out too, as PHPUnit skips it;
// one that fails is named on the standard error.
//
// Output, one test a line:
//   {"file": ..., "test": method, "set": data set name, "events": [...]}
// and each event is one of
//   {"client": parameters other than the server's, "options": options other
//    than the ones of the server}: a new client
//   {"on": number of the client, "container": name | "connection": true,
//    "call": method, "with": arguments,
//    "returns": reply | "throws": [class, message]}
//   {"sleep": seconds}
//   {"clock": true}: the start of a second, see lib/clock.php
// Values are written as command_tests.php writes them, a command as
// {"command": [id, arguments]}, and an id that the server made (of a stream's
// entry, of a cursor) as {"made": number of the id in the test}.
//
// connected_merge.php makes the committed files from several recordings. Make
// one of them with PAUSE=3000, the microseconds before each call: its times
// are then not the ones of the others, and only their type is compared.

declare(strict_types=1);

namespace Recorder;

/**
 * The tests whose replies are a time, a random choice, the state of the
 * server or text with its parts in any order. Upstream asserts little about
 * them; they have Rust tests of their own.
 */
const NOT_RECORDED = [
    'BLESS_Test::testSetGetScanAndClearFlags',
    'BLESS_Test::testSetGetScanAndClearFlagsResp3',
    'CLIENT_Test::testReturnsListOfConnectedClients',
    'CLIENT_Test::testReturnsListOfConnectedClientsResp3',
    'CLIENT_Test::testSetInfoToCurrentClientConnection',
    'CLUSTER_Test::testAddSlotsRangeToGivenNode',
    'CLUSTER_Test::testLinksReturnsClusterPeerLinks',
    'COMMAND_Test::testReturnsListOfCommandInfoWithNoArguments',
    'CONFIG_Test::testReturnsListOfConfigurationValues',
    'CONFIG_Test::testReturnsListOfConfigurationValuesResp3',
    'FTHYBRID_Test::testHybridSearchQueryWithVsimKNN',
    'FTHYBRID_Test::testHybridSearchQueryWithVsimRange',
    'FTPROFILE_Test::testProfileReturnsPerformanceInformationAboutGivenQuery',
    'FTSEARCH_Test::testSearchQueryWithTimeoutFailPolicyThrowsException',
    'FTSEARCH_Test::testSearchQueryWithTimeoutReturnPolicyCarriesWarningResp3',
    'FTSEARCH_Test::testSearchQueryWithTimeoutReturnPolicyReturnsPartialResults',
    'FTSEARCH_Test::testSearchQueryWithTimeoutReturnStrictPolicyReturnsPartialResults',
    'HGETEX_Test::testRemovesAssociatedTTLFromHash',
    'HIMPORT_Test::testClusterAutoPrepareRecoversOnNodeMissingFieldset',
    'HIMPORT_Test::testClusterContainerSetUsesFieldsetPreloadedOnOwningNode',
    'HIMPORT_Test::testClusterFansOutPrepareToEveryMasterAndPinsPerNode',
    'HIMPORT_Test::testClusterMultiplePreparesAndDiscardManageStatePerNode',
    'HIMPORT_Test::testClusterPerNodeStateWithoutAutoPrepareErrorsOnlyWhereMissing',
    'HOTKEYS_Test::testRetrieveHotKeys',
    'HOTKEYS_Test::testRetrieveHotKeysResp3',
    'HPTTL_Test::testReturnsRemainingTTL',
    'HRANDFIELD_Test::testReturnsRandomFieldsFromHash',
    'HRANDFIELD_Test::testReturnsRandomFieldsFromHashResp3',
    'HSETEX_Test::testSetHashFieldRetainingTTLValue',
    'INFO_Test::testReturnsAnArrayOfInfo',
    'INFO_Test::testReturnsAnArrayOfInfoResp3',
    'JSONGET_Test::testReturnsJsonValuesArrayOnMultiplePathsProvided',
    'LASTSAVE_Test::testReturnsIntegerValue',
    'LASTSAVE_Test::testReturnsIntegerValueResp3',
    'MIGRATE_Test::testReturnsErrorOnUnreacheableDestination',
    'MONITOR_Test::testReturnsStatusResponseAndReadsEventsFromTheConnection',
    'OBJECT_Test::testObjectIdletime',
    'PEXPIRE_Test::testConsistencyWithTTL',
    'PTTL_Test::testReturnsTTL',
    'RANDOMKEY_Test::testReturnsZeroOnNonExpiringKeys',
    'RANDOMKEY_Test::testReturnsZeroOnNonExpiringKeysResp3',
    'SET_Test::testSetStringValueWithModifierPX',
    'SET_Test::testSetStringValueWithModifierPXUsingCluster',
    'SLOWLOG_Test::testReturnsAnArrayOfLoggedCommands',
    'SLOWLOG_Test::testReturnsAnArrayOfLoggedCommandsResp3',
    'SPOP_Test::testPopsRandomMemberFromSet',
    'SPOP_Test::testPopsRandomMemberFromSetResp3',
    'SRANDMEMBER_Test::testReturnsRandomMemberFromSet',
    'SRANDMEMBER_Test::testReturnsRandomMemberFromSetResp3',
    'SUNSUBSCRIBE_Test::testUnsubscribesFromAllSubscribedChannels',
    'TIME_Test::testReturnsServerTime',
    'UNSUBSCRIBE_Test::testUnsubscribesFromAllSubscribedChannels',
    'VINFO_Test::testReturnsInfoAboutVectorSet',
    'VINFO_Test::testReturnsInfoAboutVectorSetResp3',
    'VLINKS_Test::testReturnsLinksOfGivenVectorSetElement',
    'VLINKS_Test::testReturnsLinksOfGivenVectorSetElementResp3',
    'VRANDMEMBER_Test::testReturnsRandomMember',
    'VRANDMEMBER_Test::testReturnsRandomMemberResp3',
];

final class Log
{
    public static array $events = [];
    private static ?\SplObjectStorage $clients = null;
    /** A call of a client makes others, which are not the test's. */
    private static bool $isNested = false;

    public static function reset(): void
    {
        self::$events = Made::$ids = [];
        self::$clients = new \SplObjectStorage();
    }

    public static function client(RecordedClient $client, array $parameters, ?array $options): void
    {
        self::$clients[$client] = count(self::$clients);
        $defaults = ['database' => constant('REDIS_SERVER_DBNUM'), 'protocol' => 2, 'retry' => null, 'cache' => null];
        $parameters = array_filter(
            array_intersect_key(($options['parameters'] ?? []) + $parameters, $defaults),
            static fn ($value, $name) => $value !== $defaults[$name],
            ARRAY_FILTER_USE_BOTH
        );
        $options = array_diff_key($options ?? [], ['commands' => true, 'cluster' => true, 'parameters' => true]);
        self::$events[] = ['client' => encode($parameters)] + ($options === [] ? [] : ['options' => encode($options)]);
    }

    /** Whether a call of a client runs, which makes others. */
    public static function isNested(): bool
    {
        return self::$isNested;
    }

    /** The calls that fill a builder are written with the builder. */
    public static function build(Builder $builder, string $method, array $arguments, \Closure $call): mixed
    {
        return $call();
    }

    /** Runs $call, the method $method of $client or of its $target. */
    public static function call(
        RecordedClient $client,
        array $target,
        string $method,
        array $arguments,
        \Closure $call
    ): mixed {
        if (self::$isNested) {
            return $call();
        }
        $on = self::$clients[$client];
        $entry = ($on === 0 ? [] : ['on' => $on]) + $target + ['call' => $method, 'with' => array_map(
            static fn ($argument) => $argument instanceof \Predis\Command\CommandInterface
                ? ['command' => [$argument->getId(), encode($argument->getArguments())]]
                : encode($argument),
            $arguments
        )];
        if (strtolower($method) === 'xadd') {
            // the ids are of milliseconds: no two of a test may be the same
            usleep(2_000);
        }
        // other times than in a recording without it: connected_merge.php
        usleep((int) getenv('PAUSE'));
        self::$isNested = true;
        try {
            $result = $call();
        } catch (\Throwable $e) {
            self::$events[] = $entry + ['throws' => [get_class($e), $e->getMessage()]];
            throw $e;
        } finally {
            self::$isNested = false;
        }
        $made = match (strtolower($method)) {
            'xadd' => $result,
            'ftaggregate' => $result[1] ?? null,
            default => null,
        };
        if ((is_string($made) || is_int($made) && $made !== 0) && !in_array($made, Made::$ids, true)) {
            Made::$ids[] = $made;
        }
        self::$events[] = $entry + ['returns' => encode($result)];

        return $result;
    }
}

/** The server's INFO, asked for once: upstream's tests keep it for each test. */
function serverInfo(\Closure $info): array
{
    static $answer = null;
    if ($answer === null) {
        // from setUp(), before the test makes a client
        $events = Log::$events;
        $answer = $info();
        Log::reset();
        Log::$events = $events;
    }

    return $answer;
}

function groups(\ReflectionMethod $method): array
{
    preg_match_all('/@group ([\w-]+)/', (string) $method->getDocComment(), $match);

    return $match[1];
}

define('REDIS_SERVER_HOST', getenv('REDIS_SERVER_HOST'));
define('REDIS_SERVER_PORT', (int) (getenv('REDIS_SERVER_PORT') ?: 6379));
define('REDIS_SERVER_DBNUM', (int) getenv('REDIS_SERVER_DBNUM'));
define('REDIS_PASSWORD', '');
define('REDIS_CLUSTER_ENDPOINTS', (string) getenv('REDIS_CLUSTER_ENDPOINTS'));
putenv('REDIS_STACK_SERVER_PORT=' . REDIS_SERVER_PORT);

require __DIR__ . '/lib/psr.php';
require __DIR__ . '/lib/recorder.php';
require __DIR__ . '/lib/client_proxy.php';
load(ROOT . '/tests/PHPUnit/PredisTestCase.php', [
    '/new Client\(/' => 'new \Recorder\RecordedClient(',
    '/(?<![\w>])usleep\(/' => '\Recorder\Clock::usleep(',
    '/\$client = (\$this->createClient(?:ForVersionCheck)?\((?:null, null, true)?\));\s+\$info = (array_change_key_case\()\$client(->info\(\)\));/'
        => '$info = \Recorder\serverInfo(fn () => $2$1$3);',
]);
require ROOT . '/tests/PHPUnit/PredisCommandTestCase.php';

Clock::$log = static function (array $event): void {
    Log::$events[] = $event;
};
$isCluster = ($argv[1] ?? '') === 'cluster';
$recorded = [];
foreach (array_slice($argv, 2) as $recording) {
    foreach (json_decode(file_get_contents($recording), true) as $case) {
        $recorded["$case[file]::$case[test]"] = true;
    }
}
$lines = $left = [];
foreach (testFiles('Redis') as $file) {
    $source = file_get_contents($file);
    $namespace = preg_match('/^namespace (.*);/m', $source, $match) ? $match[1] : '';
    $class = $namespace . '\\' . basename($file, '.php');
    $upstream = substr($file, strlen(ROOT) + 1);
    load($file, [
        '/new (\w+(?:Arguments|Field|StreamOptions))\(/' => '\Recorder\build($1::class, ',
        // the class of a parameter: it is a builder here
        '/\w+Arguments (?=\$arguments,)/' => '',
        '/(?<![\w>:\\\\])(?<!function )(usleep|sleep|time|microtime)\(/' => '\Recorder\Clock::$1(',
    ]);
    foreach ((new \ReflectionClass($class))->getMethods(\ReflectionMethod::IS_PUBLIC) as $method) {
        $name = $method->getName();
        $groups = groups($method);
        if (
            !str_starts_with($name, 'test')
            || in_array('disconnected', $groups, true)
            || in_array('ext-relay', $groups, true)
            || in_array('cluster', $groups, true) !== $isCluster
            || str_contains($file, '/Container/')
            || isset($recorded["$upstream::$name"])
            || in_array(basename($file, '.php') . "::$name", NOT_RECORDED, true)
        ) {
            continue;
        }
        $cases = [];
        foreach (array_keys(dataSets($method, new $class())) as $set) {
            Log::reset();
            Clock::$start = null;
            // again for each set: a provider may ask for the time
            $arguments = dataSets($method, new $class())[$set];
            $test = new $class();
            if ($isCluster) {
                // FLUSHDB of a test clears one node; what the test before
                // left on the others would change the replies
                $node = new \Predis\Client('tcp://' . explode(',', REDIS_CLUSTER_ENDPOINTS)[0]);
                foreach ($node->executeRaw(['CLUSTER', 'SLOTS']) as [, , [$host, $port]]) {
                    (new \Predis\Client("tcp://$host:$port"))->flushall();
                }
            }
            try {
                $test->runBare($name, $arguments);
            } catch (\PHPUnit\Framework\SkippedTestError $e) {
                $left["$class::$name"] = 'skipped: ' . $e->getMessage();
            } catch (\Throwable $e) {
                $left["$class::$name"] = 'failed with data set ' . json($set) . ': '
                    . get_class($e) . ': ' . substr($e->getMessage(), 0, 2000) . " at {$e->getFile()}:{$e->getLine()}";
            }
            // a test without a group that needs no server: command_tests.php
            $isConnected = in_array('connected', $groups, true)
                || array_any(Log::$events, static fn ($event) => isset($event['client']));
            if (!$isConnected) {
                continue;
            }
            if ($test->assertions === 0) {
                $left["$class::$name"] ??= 'makes no assertion';
            }
            $cases[] = json([
                'file' => $upstream,
                'test' => $name,
                'set' => $set === '' ? null : $set,
                'events' => Log::$events,
            ]);
        }
        if (!isset($left["$class::$name"])) {
            array_push($lines, ...$cases);
        }
    }
}
foreach ($left as $test => $reason) {
    fwrite(STDERR, "left out: $test: $reason\n");
}
echo "[\n", implode(",\n", $lines), "\n]\n";
