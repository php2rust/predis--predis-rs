<?php
// Loaded by recorder.php.

declare(strict_types=1);

namespace Recorder;

/**
 * The functions of time that the connected tests call. The first time() of
 * a test waits for the start of a second, which is the test's clock: the
 * integers near it, in seconds or in milliseconds, are recorded as their
 * distance from it, {"clock": seconds} and {"clock_ms": milliseconds}, and
 * the id of a stream's entry that begins with one as
 * {"clock": seconds, "then": rest of the id}.
 */
final class Clock
{
    /** How far from the clock a number of seconds is still a time. */
    private const RANGE = 200_000;

    public static ?int $start = null;

    /** What a test waits for: called with each event. */
    public static ?\Closure $log = null;

    public static function time(): int
    {
        if (self::$start === null) {
            \usleep((int) ((1 - fmod(\microtime(true), 1)) * 1_000_000) + 1_000);
            self::$start = \time();
            (self::$log)(['clock' => true]);
        }

        return \time();
    }

    public static function microtime(bool $asFloat): float
    {
        self::time();

        return \microtime($asFloat);
    }

    public static function usleep(int|float $microseconds): void
    {
        (self::$log)(['sleep' => $microseconds / 1_000_000]);
        \usleep((int) $microseconds);
    }

    public static function sleep(int|float $seconds): void
    {
        self::usleep($seconds * 1_000_000);
    }

    /** {"clock": ...} for a time, null for another value. */
    public static function encode(mixed $value): ?array
    {
        if (self::$start !== null && is_string($value) && preg_match('/^(\d{10})(-\d+)$/', $value, $match)) {
            return ['clock' => (int) $match[1] - self::$start, 'then' => $match[2]];
        }
        if (self::$start === null || !is_int($value) && !is_float($value)) {
            return null;
        }
        foreach (['clock' => 1, 'clock_ms' => 1000] as $name => $unit) {
            if (abs($value - self::$start * $unit) < self::RANGE * $unit) {
                return [$name => $value - self::$start * $unit];
            }
        }

        return null;
    }
}
