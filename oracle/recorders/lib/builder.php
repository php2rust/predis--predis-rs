<?php
// Loaded by recorder.php once Predis can be autoloaded. Without strict types,
// as the tests whose calls it passes on.

namespace Recorder;

/**
 * An argument builder, a schema field or a strategy that a test makes with
 * `new`: passes each call on and records it. Inside the arguments of a
 * command it is written as its class, its constructor arguments and the
 * calls that filled it.
 */
final class Builder implements \Predis\Command\Argument\Search\SchemaFields\FieldInterface
{
    /** The encoded calls that returned the builder itself. */
    public array $then = [];

    public function __construct(public readonly object $object, public readonly array $arguments)
    {
    }

    public function __call(string $method, array $arguments): mixed
    {
        $result = Log::build($this, $method, $arguments, function () use ($method, $arguments) {
            $result = $this->object->$method(...unwrapped(new \ReflectionMethod($this->object, $method), $arguments));

            return $result === $this->object ? null : $result;
        });
        if ($result !== null) {
            return $result;
        }
        $this->then[] = [$method, encode($arguments)];

        return $this;
    }

    public function toArray(): array
    {
        return $this->__call('toArray', []);
    }
}

/** The object of a builder, for a parameter whose type is a class that is no interface. */
function unwrapped(\ReflectionMethod $method, array $arguments): array
{
    $parameters = $method->getParameters();
    foreach ($arguments as $i => $argument) {
        $type = ($parameters[$i] ?? null)?->getType();
        if ($argument instanceof Builder && $type instanceof \ReflectionNamedType && class_exists($type->getName())) {
            $arguments[$i] = $argument->object;
        }
    }

    return $arguments;
}

/** `new $class(...$arguments)`, recorded. */
function build(string $class, mixed ...$arguments): Builder
{
    $constructor = (new \ReflectionClass($class))->getConstructor();
    $object = new $class(...($constructor === null ? $arguments : unwrapped($constructor, $arguments)));
    $builder = new Builder($object, encode($arguments));
    Log::build($builder, '__construct', $arguments, static fn () => null);

    return $builder;
}
