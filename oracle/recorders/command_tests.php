<?php
// Records upstream's disconnected command tests: runs each test method with
// each of its data sets, checks its assertions, and writes every call that
// the test makes on the command under test, with what upstream returned or
// threw. A test that fails, or makes no call or no assertion, stops the
// recorder. crates/predis/tests/recorded_command_test.rs replays them.
//
// Run from the repository root (DIRECTORY is below tests/Predis/Command,
// a trailing /* leaves its sub-directories out):
//   docker run --rm -v $PWD:/w:ro -w /w php:8.4.27-cli-bookworm \
//     php -d display_errors=stderr oracle/recorders/command_tests.php 'Redis/*' \
//     > crates/predis/tests/data/command/redis.json
//
// Output, one test a line:
//   {"file": ..., "class": the command class or the traits under test,
//    "test": method, "set": data set name, "calls": [...]}
// and each call:
//   {"on": number of the command object, "offset": {...} (traits: their
//    position properties), "call": method, "with": arguments,
//    "returns": value | "throws": [class, message]}
// Values are JSON, except an array that is not a list: {"map": [[key,
// value], ...]}, an object: {"new": class, "with": constructor arguments}
// (a builder has "then": [[method, arguments], ...] too, its chained calls),
// a float that JSON lacks: {"float": "NAN"}, and a string that is not
// UTF-8: {"hex": bytes}.

declare(strict_types=1);

namespace Recorder;

final class Log
{
    public static array $calls = [];
    /** The calls on builders: a case of their own in a test without a command. */
    public static array $built = [];
    private static ?\SplObjectStorage $objects = null;
    private static ?\SplObjectStorage $builders = null;

    public static function reset(): void
    {
        self::$calls = self::$built = [];
        self::$objects = new \SplObjectStorage();
        self::$builders = new \SplObjectStorage();
    }

    /** The class of the builders of a test, which are all of one class. */
    public static function builderClass(): string
    {
        $classes = [];
        foreach (self::$builders as $builder) {
            $classes[get_class($builder->object)] = true;
        }
        if (count($classes) !== 1) {
            throw new \LogicException('builders of several classes');
        }

        return array_key_first($classes);
    }

    /** Runs $call, the method $method of $builder, and records it. */
    public static function build(Builder $builder, string $method, array $arguments, \Closure $call): mixed
    {
        self::$builders ??= new \SplObjectStorage();
        self::$builders[$builder] ??= count(self::$builders);
        $entry = self::$builders[$builder] === 0 ? [] : ['on' => self::$builders[$builder]];
        $entry += ['call' => $method, 'with' => encode($arguments)];
        try {
            $result = $call();
        } catch (\Throwable $e) {
            self::$built[] = $entry + ['throws' => [get_class($e), $e->getMessage()]];
            throw $e;
        }
        self::$built[] = $entry + ['returns' => encode($result)];

        return $result;
    }

    /** Runs $call, the method $method of $command, and records it. */
    public static function call(object $command, string $method, array $arguments, \Closure $call): mixed
    {
        self::$objects[$command] ??= count(self::$objects);
        $entry = self::$objects[$command] === 0 ? [] : ['on' => self::$objects[$command]];
        $offsets = array_filter(
            (new \ReflectionClass($command))->getStaticProperties(),
            static fn ($name) => str_ends_with($name, 'ArgumentPositionOffset'),
            ARRAY_FILTER_USE_KEY
        );
        if ($offsets !== []) {
            $entry['offset'] = array_values($offsets)[0];
        }
        $entry += ['call' => $method, 'with' => encode($arguments)];
        try {
            $result = $call();
        } catch (\Throwable $e) {
            self::$calls[] = $entry + ['throws' => [get_class($e), $e->getMessage()]];
            throw $e;
        }
        self::$calls[] = $entry + ['returns' => encode($result)];

        return $result;
    }
}

/**
 * The anonymous commands of the trait tests: their trait's methods, and
 * getArguments(), go through Log::call().
 */
function traceTrait(array $match, string $trait): string
{
    $aliases = $methods = '';
    foreach (['setArguments', 'parseResponse', 'resolveModifier'] as $method) {
        if (!method_exists($trait, $method)) {
            continue;
        }
        $reference = $method === 'resolveModifier' ? 'int $offset, array &$data' : '$data, ...$rest';
        $pass = $method === 'resolveModifier' ? '$offset, $data' : '$data, ...$rest';
        $data = $method === 'setArguments' ? "array $reference" : $reference;
        $result = $method === 'resolveModifier' ? '; return $data;' : ';';
        $aliases .= " $match[2]::$method as private recorded$method;";
        $methods .= "public function $method($data) { return \\Recorder\\Log::call(\$this, '$method', [$pass],"
            . " function () use (&\$data" . ($method === 'resolveModifier' ? ', $offset' : ', $rest') . ") {"
            . ($method === 'resolveModifier' ? '' : ' return')
            . " \$this->recorded$method($pass)$result }); }\n";
    }

    return "$match[1]use $match[2] {{$aliases} }\n$methods"
        . "public function getArguments() { return \\Recorder\\Log::call(\$this, 'getArguments', [],"
        . " fn () => parent::getArguments()); }\n";
}

require __DIR__ . '/lib/recorder.php';
require __DIR__ . '/lib/command_proxy.php';
require ROOT . '/tests/PHPUnit/PredisTestCase.php';
load(ROOT . '/tests/PHPUnit/PredisCommandTestCase.php', [
    '/new \$command\(\)/' => 'new \Recorder\CommandProxy(new $command())',
]);

// crates/predis/tests/hybrid_search_test.rs has the tests of FT.HYBRID: its
// query is made with callbacks, which a recording cannot hold.
const LEFT_OUT = '/HybridSearch|FTHYBRID_/';

$lines = [];
$needServer = [];
foreach (preg_grep(LEFT_OUT, testFiles($argv[1] ?? ''), PREG_GREP_INVERT) as $file) {
    $source = file_get_contents($file);
    $namespace = preg_match('/^namespace (.*);/m', $source, $match) ? $match[1] : '';
    $subject = null;
    load($file, [
        // the builders are not of the class that a test names
        '/\b\w+Arguments (\$\w+[,)])/' => '$1',
        '/new (\w+(?:Arguments|Field|StreamOptions))\(/' => '\Recorder\build($1::class, ',
        '/^( {12})use (\w+);$/m' => static function (array $match) use ($namespace, $source, &$subject): string {
            $trait = preg_match("/^use (.*\\\\$match[2]);$/m", $source, $import) ? $import[1] : "$namespace\\$match[2]";
            $subject = substr($trait, strlen('Predis\\Command\\'));

            return traceTrait($match, $trait);
        },
        // the abstract command of BZPOPBaseTest
        '/(new class extends (BZPOPBase) \{.*?\n {8}\});/s' => static function (array $match) use ($namespace, &$subject): string {
            $subject = substr("$namespace\\$match[2]", strlen('Predis\\Command\\'));

            return "new \\Recorder\\CommandProxy($match[1]);";
        },
    ]);
    $class = $namespace . '\\' . basename($file, '.php');
    foreach ((new \ReflectionClass($class))->getMethods(\ReflectionMethod::IS_PUBLIC) as $method) {
        $name = $method->getName();
        if (!str_starts_with($name, 'test') || str_contains((string) $method->getDocComment(), '@group connected')) {
            continue;
        }
        foreach (dataSets($method, new $class()) as $set => $arguments) {
            Log::reset();
            $where = "$class::$name with data set " . json($set);
            try {
                $test = new $class();
                $test->runBare($name, $arguments);
            } catch (\Throwable $e) {
                // getClient(): a test that is not in the `connected` group
                // but needs a server all the same.
                if (str_starts_with($e->getMessage(), 'Undefined constant "REDIS_') && Log::$calls === []) {
                    $needServer["$class::$name"] = true;
                    fwrite(STDERR, "left out, it needs a server: $where\n");
                    continue;
                }
                throw new \RuntimeException("$where failed", 0, $e);
            }
            $built = Log::$calls === [];
            $calls = $built ? Log::$built : Log::$calls;
            if ($calls === []) {
                throw new \RuntimeException("$where makes no call on the command");
            }
            if ($test->assertions === 0) {
                throw new \RuntimeException("$where makes no assertion");
            }
            if (isset($needServer["$class::$name"])) {
                throw new \RuntimeException("$where was recorded, but other data sets need a server");
            }
            $expected = match (true) {
                $built => Log::builderClass(),
                method_exists($class, 'getExpectedCommand') => (new \ReflectionMethod($class, 'getExpectedCommand'))
                    ->invoke(new $class()),
                default => null,
            };
            $lines[] = json([
                'file' => substr($file, strlen(ROOT) + 1),
                'class' => $expected === null ? $subject : substr($expected, strlen('Predis\\Command\\')),
                'test' => $name,
                'set' => $set === '' ? null : $set,
                'calls' => $calls,
            ]);
        }
    }
}
echo "[\n", implode(",\n", $lines), "\n]\n";
