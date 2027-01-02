<?php
// What the recorders of upstream's tests share: PHP values as JSON, the
// data sets of a test, and upstream's classes.

declare(strict_types=1);

namespace Recorder;

const ROOT = 'upstream/predis/predis';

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
    $special = Made::encode($value) ?? Clock::encode($value);
    if ($special !== null) {
        return $special;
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
    if ($value instanceof \Predis\Consumer\Push\PushResponse) {
        $response = (new \ReflectionProperty($value, 'response'))->getValue($value);

        return ['new' => get_class($value), 'with' => [encode($response)]];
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

function dataSets(\ReflectionMethod $method, object $test): iterable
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

/** The test files below tests/Predis/Command that $directory names. */
function testFiles(string $directory): array
{
    $files = str_ends_with($directory, '/*')
        ? glob(ROOT . "/tests/Predis/Command/{$directory}[Tt]est.php")
        : array_map(strval(...), iterator_to_array(new \RegexIterator(
            new \RecursiveIteratorIterator(new \RecursiveDirectoryIterator(ROOT . "/tests/Predis/Command/$directory")),
            '/[Tt]est\.php$/'
        ), false));
    sort($files);

    return $files;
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
require __DIR__ . '/clock.php';
require __DIR__ . '/made.php';
require __DIR__ . '/mocks.php';
require __DIR__ . '/phpunit.php';
require __DIR__ . '/builder.php';
foreach (['ArrayHasSameValuesConstraint', 'OneOfConstraint', 'AssertSameWithPrecisionConstraint', 'RedisCommandConstraint'] as $name) {
    require ROOT . "/tests/PHPUnit/$name.php";
}
