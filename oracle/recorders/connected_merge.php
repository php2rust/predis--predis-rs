<?php
// Makes one recording of several that connected_tests.php has made of the
// same tests, each against a server of its own:
//   php oracle/recorders/connected_merge.php 1.json 2.json 3.json \
//     > crates/predis/tests/data/connected/redis_8.json
//
// What is the same in all of them stays as it is. A reply whose elements
// come in another order gets "in_any_order": true: the order of a set's
// members follows the hash seed of the server, and upstream compares them
// with assertSameValues(). Any other difference stops the script: such a test
// belongs to NOT_RECORDED of connected_tests.php.

declare(strict_types=1);

/** Tests with a reply in any order that can be the same in each recording. */
const ANY_ORDER = ['FT_LIST_Test::testReturnListOfExistingIndices'];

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
    if (in_array(basename($case['file'], '.php') . "::$case[test]", ANY_ORDER, true)) {
        foreach ($case['events'] as &$event) {
            if (count((array) ($event['returns'] ?? null)) > 1) {
                $event['in_any_order'] = true;
            }
        }
        unset($event);
    }
    foreach (array_column($recordings, $number) as $other) {
        $name = "$case[file]::$case[test]#" . json($case['set']);
        if (array_diff_key($case, ['events' => 0]) !== array_diff_key($other, ['events' => 0])) {
            throw new RuntimeException("$name is not the same test in each recording");
        }
        foreach ($case['events'] as $i => $event) {
            $again = $other['events'][$i];
            if (array_diff_key($event, ['in_any_order' => 0]) === $again) {
                continue;
            }
            $isOrder = isset($event['returns'], $again['returns'])
                && ordered($event['returns']) === ordered($again['returns'])
                && array_diff_key($event, ['returns' => 0, 'in_any_order' => 0]) === array_diff_key($again, ['returns' => 0]);
            if (!$isOrder) {
                throw new RuntimeException("$name differs:\n" . json($event) . "\n" . json($again));
            }
            $case['events'][$i]['in_any_order'] = true;
        }
    }
    $lines[] = json($case);
}
if (count(array_unique(array_map(count(...), $recordings))) !== 1) {
    throw new RuntimeException('the recordings have not the same number of tests');
}
echo "[\n", implode(",\n", $lines), "\n]\n";
