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
            $result = $this->object->$method(...$arguments);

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

/** `new $class(...$arguments)`, recorded. */
function build(string $class, mixed ...$arguments): Builder
{
    $builder = new Builder(new $class(...$arguments), encode($arguments));
    Log::build($builder, '__construct', $arguments, static fn () => null);

    return $builder;
}
