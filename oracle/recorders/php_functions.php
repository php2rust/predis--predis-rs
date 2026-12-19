<?php

/*
 * Calls of the PHP functions that the command classes use, and what PHP
 * returned or threw (crates/predis/tests/php_functions_test.rs compares
 * php2rust-value's with them):
 *
 *     php oracle/recorders/php_functions.php > crates/predis/tests/data/php_functions.json
 *
 * No result is written by hand. The numbers for round() are drawn with a
 * fixed seed.
 */

declare(strict_types=0);

error_reporting(E_ALL & ~E_DEPRECATED);

$lines = [];

/** Calls $function, and records the call as $name. */
function record(string $name, callable $function, mixed ...$arguments): void
{
    global $lines;

    $call = ['call' => $name, 'with' => $arguments];

    try {
        $call['returns'] = $function(...$arguments);
    } catch (Throwable $e) {
        $call['throws'] = [$e::class, $e->getMessage()];
    }

    $lines[] = json_encode(
        $call,
        JSON_THROW_ON_ERROR | JSON_PRESERVE_ZERO_FRACTION | JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES
    );
}

$arrays = [
    [],
    ['a', 'b', 'c', 'd'],
    ['x' => 1, 'y' => 2],
    ['x' => 1, 5 => 'five', 9 => 'nine', 'y' => null],
    [3 => 'three', 1 => 'one'],
    ['Mixed' => 1, 'MIXED' => 2, 'été' => 3, 7 => 4, 'mixed' => 5],
    [[1, 2], ['k' => 'v']],
    [-5 => 'minus', 2 => 'two'],
];

foreach ($arrays as $array) {
    foreach ([0, 1, 3, 9] as $offset) {
        record('array_slice', 'array_slice', $array, $offset);

        foreach ([0, 1, 2, 9] as $length) {
            record('array_slice', 'array_slice', $array, $offset, $length);
        }
    }

    foreach ($arrays as $other) {
        record('array_merge', 'array_merge', $array, $other);
    }

    record('array_change_key_case', 'array_change_key_case', $array, CASE_UPPER);
}

// What array_pop() leaves shows in the key of the next value too.
$sparse = [[0 => 'a', 5 => 'b'], [5 => 'b', 0 => 'a'], ['one'], [-5 => 'x'], [7 => 'x', 'k' => 'y'], [PHP_INT_MAX => 'x']];

foreach ([...$arrays, ...$sparse] as $array) {
    record('array_pop, []=', static function (array $array): array {
        $popped = array_pop($array);
        $left = $array;
        $array[] = 'next';

        return [$popped, $left, $array];
    }, $array);
}

record('array_merge', 'array_merge', ...$arrays);
record('array_change_key_case', 'array_change_key_case', 'text', CASE_UPPER);
record('array_change_key_case', 'array_change_key_case', null, CASE_UPPER);

$values = [
    '', 'withscores', 'WithScores', 'ALL UPPER', 'déjà VU ÿ', '123abc', 0, -42, 1.5, 2.0, 1e100, 0.1,
    true, false, null, [], ['a'],
];

foreach (['strtoupper', 'strtolower'] as $function) {
    foreach ($values as $value) {
        record($function, $function, $value);
    }
}

mt_srand(20241);
$signed = static fn (float $number): float => mt_rand(0, 1) ? -$number : $number;

// Numbers of any size, small to large.
for ($i = 0; $i < 240; ++$i) {
    $number = $signed(mt_rand() / mt_getrandmax() * 10 ** mt_rand(-8, 20));
    record('round', 'round', $number, mt_rand(-4, 10));
}

// Halves in decimal: the digit after the last one to keep is a 5.
for ($i = 0; $i < 240; ++$i) {
    $precision = mt_rand(0, 9);
    $digits = sprintf('%d.%s5', mt_rand(0, 10 ** mt_rand(0, 6)), $precision === 0 ? '' : substr(sprintf('%09d', mt_rand(0, 999999999)), 0, $precision));
    record('round', 'round', $signed((float) $digits), $precision);
}

// Numbers next to a half.
for ($i = 0; $i < 60; ++$i) {
    $precision = mt_rand(0, 6);
    $half = (mt_rand(0, 100000) + 0.5) / 10 ** $precision;
    $next = $half * (1 + mt_rand(-3, 3) * PHP_FLOAT_EPSILON);
    record('round', 'round', $signed($next), $precision);
}

// Precisions below 0.
for ($i = 0; $i < 60; ++$i) {
    $precision = -mt_rand(1, 5);
    record('round', 'round', $signed((mt_rand(0, 2000) + 0.5) * 10 ** -$precision), $precision);
}

// Numbers whose last digits are
// near the limit of a float, where PHP's result is not the nearest one.
mt_srand(31337);

for ($i = 0; $i < 400; ++$i) {
    $precision = mt_rand(-6, 22);
    $number = match ($i % 4) {
        0 => mt_rand() / mt_getrandmax() * 10 ** mt_rand(-10, 22),
        1 => (mt_rand(0, 10 ** mt_rand(0, 9)) + 0.5) / 10 ** $precision,
        2 => (mt_rand(0, 10 ** mt_rand(0, 9)) + 0.5) / 10 ** $precision * (1 + mt_rand(-4, 4) * PHP_FLOAT_EPSILON),
        3 => mt_rand(1, 99999999) * mt_rand(1, 99999999) / 10 ** $precision,
    };
    record('round', 'round', $signed((float) $number), $precision);
}

foreach ([0.0, -0.0, 0.5, -0.4, 4.9999999999999e-6, 5e-6, 5e-324, PHP_FLOAT_MAX, PHP_FLOAT_MIN, 1e15, 1e16, 123456789012345.678, 9007199254740993.0] as $number) {
    foreach ([-3, 0, 1, 5, 14, 20] as $precision) {
        record('round', 'round', $number, $precision);
    }
}

echo "[\n", implode(",\n", $lines), "\n]\n";
