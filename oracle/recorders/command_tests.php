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

const ROOT = 'upstream/predis/predis';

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

function encode(mixed $value): mixed
{
    if (is_array($value)) {
        if (array_is_list($value)) {
            return array_map(encode(...), $value);
        }

        return ['map' => array_map(
            static fn ($k, $v) => [encode($k), encode($v)],
            array_keys($value),
            $value
        )];
    }
    if (is_string($value) && !mb_check_encoding($value, 'UTF-8')) {
        return ['hex' => bin2hex($value)];
    }
    if (is_float($value) && !is_finite($value)) {
        return ['float' => (string) $value];
    }
    if ($value instanceof Builder) {
        return ['new' => get_class($value->object), 'with' => $value->arguments]
            + ($value->then === [] ? [] : ['then' => $value->then]);
    }
    if (is_object($value)) {
        return ['new' => get_class($value), 'with' => constructorArguments($value)];
    }

    return $value;
}

/** The constructor arguments of an object that keeps them in properties. */
function constructorArguments(object $object): array
{
    $class = new \ReflectionClass($object);
    $arguments = [];
    foreach ($class->getConstructor()?->getParameters() ?? [] as $parameter) {
        if (!$class->hasProperty($parameter->getName())) {
            throw new \LogicException("cannot record a {$class->getName()}");
        }
        $arguments[] = encode($class->getProperty($parameter->getName())->getValue($object));
    }

    return $arguments;
}

/** Declares the classes of a source file after an edit of its text. */
function load(string $file, array $patterns): void
{
    $source = file_get_contents($file);
    foreach ($patterns as $pattern => $replacement) {
        $source = is_string($replacement)
            ? preg_replace($pattern, $replacement, $source)
            : preg_replace_callback($pattern, $replacement, $source);
    }
    eval('?>' . $source);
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

function dataSets(\ReflectionMethod $method, object $test): array
{
    if (!preg_match('/@dataProvider\s+(\w+)/', (string) $method->getDocComment(), $match)) {
        return [null => []];
    }

    return $test->{$match[1]}();
}

function json(mixed $value): string
{
    return json_encode(
        $value,
        JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION | JSON_THROW_ON_ERROR
    );
}

ini_set('serialize_precision', '-1');
error_reporting(E_ALL);
set_error_handler(static function (int $level, string $message, string $file, int $line): bool {
    if (error_reporting() & $level) {
        throw new \ErrorException($message, 0, $level, $file, $line);
    }

    return true;
});
spl_autoload_register(static function (string $class): void {
    if (str_starts_with($class, 'Predis\\')) {
        $file = ROOT . '/src/' . str_replace('\\', '/', substr($class, 7)) . '.php';
        if (is_file($file)) {
            require $file;
        }
    }
});
require __DIR__ . '/lib/phpunit.php';
require __DIR__ . '/lib/command_proxy.php';
require __DIR__ . '/lib/builder.php';
foreach (['ArrayHasSameValuesConstraint', 'OneOfConstraint', 'AssertSameWithPrecisionConstraint', 'RedisCommandConstraint', 'PredisTestCase'] as $name) {
    require ROOT . "/tests/PHPUnit/$name.php";
}
load(ROOT . '/tests/PHPUnit/PredisCommandTestCase.php', [
    '/new \$command\(\)/' => 'new \Recorder\CommandProxy(new $command())',
]);

$directory = $argv[1] ?? '';
$files = str_ends_with($directory, '/*')
    ? glob(ROOT . "/tests/Predis/Command/{$directory}[Tt]est.php")
    : array_map(strval(...), iterator_to_array(new \RegexIterator(
        new \RecursiveIteratorIterator(new \RecursiveDirectoryIterator(ROOT . "/tests/Predis/Command/$directory")),
        '/[Tt]est\.php$/'
    ), false));
sort($files);
$lines = [];
$needServer = [];
foreach ($files as $file) {
    $source = file_get_contents($file);
    $namespace = preg_match('/^namespace (.*);/m', $source, $match) ? $match[1] : '';
    $subject = null;
    load($file, [
        '/new (\w+(?:Arguments|Field|Strategy))\(/' => '\Recorder\build($1::class, ',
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
                if ($e->getMessage() === 'Undefined constant "REDIS_SERVER_HOST"' && Log::$calls === []) {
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
