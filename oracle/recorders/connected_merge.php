<?php
// Makes one recording of several that connected_tests.php has made of the
// same tests, each against a server of its own:
//   php oracle/recorders/connected_merge.php 1.json 2.json 3.json \
//     > crates/predis/tests/data/connected/redis_8.json
//
// What is the same in all of them stays as it is. A reply whose elements
// come in another order gets "in_any_order": true: the order of a set's
// members follows the hash seed of the server, and upstream compares them
// with assertSameValues(). A number or text of a reply that is another one (a
// time, an address) becomes {"varies": "integer"}: only its type is compared.
// Any other difference stops the script: such a test belongs to NOT_RECORDED
// of connected_tests.php.

declare(strict_types=1);

/** Tests with a reply in any order that can be the same in each recording. */
const ANY_ORDER = [
    'FT_LIST_Test::testReturnListOfExistingIndices',
    'FTAGGREGATE_Test::testAggregatesWithCollectReducer',
    'FTAGGREGATE_Test::testAggregatesWithCollectReducerResp3',
    'FTAGGREGATE_Test::testCollectReducerProjectsAllFields',
    'FTHYBRID_Test::testHybridSearchQueryWithLoadAndGroupBy',
    'FTSEARCH_Test::testGeoSearchQueriesIntersectsAndDisjoint',
    'KEYS_Test::testReturnsArrayOfMatchingKeys',
    'KEYS_Test::testReturnsArrayOfMatchingKeysResp3',
];

/** $value without the sizes of an index, which follow the work that the server does in the background. */
function withoutSizes(mixed $value): mixed
{
    if (!is_array($value)) {
        return $value;
    }
    if (count($value) === 2 && array_is_list($value) && is_string($value[0]) && str_ends_with($value[0], '_sz_mb')) {
        return [$value[0], ['varies' => gettype($value[1])]];
    }

    return array_map(withoutSizes(...), $value);
}

/** $value with the elements of each list in an order of their own. */
function ordered(mixed $value): mixed
{
    if (!is_array($value)) {
        return $value;
    }
    $value = array_map(ordered(...), $value);
    if (array_is_list($value)) {
        usort($value, static fn ($a, $b) => strcmp(json($a), json($b)));
    }

    return $value;
}

/** $value with a marker in place of what differs in $other; null: another structure. */
function merged(mixed $value, mixed $other): mixed
{
    if ($value === $other) {
        return $value;
    }
    if (is_array($value) && isset($value['varies'])) {
        return $value['varies'] === gettype($other) ? $value : null;
    }
    if (!is_array($value) || !is_array($other)) {
        return gettype($value) === gettype($other) && !is_bool($value) && !is_array($value)
            ? ['varies' => gettype($value)]
            : null;
    }
    if (array_keys($value) !== array_keys($other)) {
        return null;
    }
    foreach ($value as $key => $element) {
        $value[$key] = merged($element, $other[$key]);
        if ($element !== null && $value[$key] === null) {
            return null;
        }
    }

    return $value;
}

function json(mixed $value): string
{
    return json_encode(
        $value,
        JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION | JSON_THROW_ON_ERROR
    );
}

$recordings = array_map(
    static fn (string $file) => json_decode(file_get_contents($file), true, 512, JSON_THROW_ON_ERROR),
    array_slice($argv, 1)
);
$lines = [];
foreach ($recordings[0] as $number => $case) {
    $case['events'] = withoutSizes($case['events']);
    if (in_array(basename($case['file'], '.php') . "::$case[test]", ANY_ORDER, true)) {
        foreach ($case['events'] as &$event) {
            if (is_array($event['returns'] ?? null) && !isset($event['returns']['new'])) {
                $event['in_any_order'] = true;
            }
        }
        unset($event);
    }
    foreach (array_slice(array_column($recordings, $number), 1) as $other) {
        $name = "$case[file]::$case[test]#" . json($case['set']);
        if (array_diff_key($case, ['events' => 0]) !== array_diff_key($other, ['events' => 0])) {
            throw new RuntimeException("$name is not the same test in each recording");
        }
        foreach (array_keys($case['events']) as $i) {
            $event = $case['events'][$i];
            $again = $other['events'][$i];
            if (array_diff_key($event, ['in_any_order' => 0]) === $again) {
                continue;
            }
            $rest = ['returns' => 0, 'in_any_order' => 0];
            if (
                !isset($event['returns'], $again['returns'])
                || array_diff_key($event, $rest) !== array_diff_key($again, $rest)
            ) {
                throw new RuntimeException("$name differs:\n" . json($event) . "\n" . json($again));
            }
            if (ordered($event['returns']) === ordered($again['returns'])) {
                $case['events'][$i]['in_any_order'] = true;
                continue;
            }
            $merged = merged($event['returns'], $again['returns']);
            if ($merged === null) {
                $merged = merged(ordered($event['returns']), ordered($again['returns']));
                $case['events'][$i]['in_any_order'] = true;
            }
            if ($merged === null) {
                throw new RuntimeException("$name differs:\n" . json($event) . "\n" . json($again));
            }
            $case['events'][$i]['returns'] = $merged;
        }
    }
    $lines[] = json($case);
}
if (count(array_unique(array_map(count(...), $recordings))) !== 1) {
    throw new RuntimeException('the recordings have not the same number of tests');
}
echo "[\n", implode(",\n", $lines), "\n]\n";
