<?php
// Loaded by recorder.php.

declare(strict_types=1);

namespace Recorder;

/** The ids that the server made in a test, which differ from run to run. */
final class Made
{
    public static array $ids = [];

    /** {"made": ...} for such an id, null for another value. */
    public static function encode(mixed $value): ?array
    {
        $number = array_search($value, self::$ids, true);

        return $number === false ? null : ['made' => $number];
    }
}
