<?php
// The mock objects of PHPUnit that upstream's connection tests use:
// getMockBuilder() for an interface, or for a class with one method of it
// replaced. The arguments and the number of the calls are checked as
// PHPUnit does.

declare(strict_types=1);

namespace Recorder;

use PHPUnit\Framework\AssertionFailedError;
use PHPUnit\Framework\Constraint\Constraint;

/** The declaration of the method's return type, empty without one. */
function returnType(\ReflectionMethod $method): string
{
    $type = $method->getReturnType();
    if ($type instanceof \ReflectionNamedType && !$type->isBuiltin() && $type->getName() !== 'self') {
        return ': ' . ($type->allowsNull() ? '?' : '') . '\\' . $type->getName();
    }

    return $type === null ? '' : ": $type";
}

/** once(), any(), never() and exactly(). */
final readonly class Times
{
    public function __construct(public int $least, public int $most)
    {
    }
}

/** What `$mock->expects($times)` gives: one method, its arguments and results. */
final class Expectation
{
    public string $method = '';
    private int $calls = 0;
    /** The arguments of each call, or those of all. */
    private ?array $each = null;
    private ?array $all = null;
    private ?\Closure $result = null;

    public function __construct(private readonly Times $times)
    {
    }

    public function method(string $name): self
    {
        $this->method = $name;

        return $this;
    }

    public function with(mixed ...$arguments): self
    {
        $this->all = $arguments;

        return $this;
    }

    public function withConsecutive(array ...$arguments): self
    {
        $this->each = $arguments;

        return $this;
    }

    public function willReturn(mixed $value): self
    {
        return $this->willReturnCallback(static fn () => $value);
    }

    public function willReturnCallback(callable $callback): self
    {
        $this->result = $callback(...);

        return $this;
    }

    public function willReturnOnConsecutiveCalls(mixed ...$values): self
    {
        return $this->willReturnCallback(static function () use (&$values) {
            $value = array_shift($values);

            return $value instanceof Thrower ? throw $value->exception : $value;
        });
    }

    public function willThrowException(\Throwable $exception): self
    {
        return $this->willReturnCallback(static fn () => throw $exception);
    }

    /** With onConsecutiveCalls(). */
    public function will(array $values): self
    {
        return $this->willReturnOnConsecutiveCalls(...$values);
    }

    public function call(array $arguments): mixed
    {
        $expected = $this->each === null ? $this->all : $this->each[$this->calls] ?? null;
        ++$this->calls;
        foreach ($expected ?? [] as $i => $value) {
            $actual = $arguments[$i] ?? null;
            $holds = $value instanceof Constraint ? $value->evaluate($actual) : $value == $actual;
            if (!$holds) {
                throw new AssertionFailedError("$this->method(): another argument $i in call $this->calls");
            }
        }
        if ($this->calls > $this->times->most) {
            throw new AssertionFailedError("$this->method() is called $this->calls times");
        }

        return $this->result === null ? null : ($this->result)(...$arguments);
    }

    public function verify(): void
    {
        if ($this->calls < $this->times->least) {
            throw new AssertionFailedError("$this->method() is called $this->calls times only");
        }
    }
}

/** throwException(), an element of willReturnOnConsecutiveCalls(). */
final readonly class Thrower
{
    public function __construct(public \Throwable $exception)
    {
    }
}

/** The methods of a mock object. */
trait Mock
{
    /** @var list<Expectation> */
    private array $expectations = [];

    public function expects(Times $times): Expectation
    {
        return Mocks::$expectations[] = $this->expectations[] = new Expectation($times);
    }

    /** As expects() with any(). */
    public function method(string $name): Expectation
    {
        return $this->expects(new Times(0, PHP_INT_MAX))->method($name);
    }

    /** The result of a mocked method; null without an expectation for it. */
    private function mocked(string $method, array $arguments): mixed
    {
        $found = array_values(array_filter(
            $this->expectations,
            static fn ($expectation) => strcasecmp($expectation->method, $method) === 0
        ));
        if (count($found) > 1) {
            throw new \LogicException("several expectations for $method()");
        }

        return $found === [] ? null : $found[0]->call($arguments);
    }

    private function isExpected(string $method): bool
    {
        return array_any($this->expectations, static fn ($expectation) => $expectation->method === $method);
    }
}

final class Mocks
{
    /** @var list<Expectation> */
    public static array $expectations = [];

    /** Checks the number of calls, at the end of a test. */
    public static function verify(): void
    {
        $expectations = self::$expectations;
        self::$expectations = [];
        foreach ($expectations as $expectation) {
            $expectation->verify();
        }
    }
}

/** getMockBuilder(). */
final class MockBuilder
{
    private array $arguments = [];

    public function __construct(private readonly string $type)
    {
    }

    public function onlyMethods(array $methods): self
    {
        return $this;
    }

    public function setConstructorArgs(array $arguments): self
    {
        $this->arguments = $arguments;

        return $this;
    }

    /**
     * A class is a traced one (lib/trace.php), which uses the trait Mock
     * itself; an interface gets a class with all of its methods.
     */
    public function getMock(): object
    {
        $type = new \ReflectionClass($this->type);
        if (!$type->isInterface()) {
            return $type->newInstanceArgs($this->arguments);
        }
        $name = 'Mock_' . $type->getShortName();
        if (!class_exists($name, false)) {
            $methods = '';
            foreach ($type->getMethods() as $method) {
                if ($method->isStatic()) {
                    $methods .= "public static function {$method->getName()}(...\$arguments)" . returnType($method)
                        . " { throw new \\LogicException('a static method of a mock'); }\n";
                    continue;
                }
                $method = $method->getName();
                [$parameters, $returns, $collect] = match ($method) {
                    '__toString' => ['', ': string', '$arguments = [];'],
                    '__get', '__isset' => ['$property', '', '$arguments = [$property];'],
                    '__call' => ['$name, $values', '', '$arguments = [$name, $values];'],
                    default => ['...$arguments', returnType($type->getMethod($method)), ''],
                };
                $result = "\$this->mocked('$method', \$arguments)";
                $result = $returns === ': string' ? "(string) $result" : $result;
                if (class_exists(Trace::class, false)) {
                    $result = "\\Recorder\\Trace::event(\$this, '$method', \$arguments, fn () => $result)";
                }
                $methods .= "public function $method($parameters)$returns { $collect" . ($returns === ': void' ? '' : ' return') . " $result; }\n";
            }
            eval("class $name implements \\$this->type { use \\Recorder\\Mock;\n$methods }");
        }

        return new $name();
    }
}

/** The part of PHPUnit\Framework\TestCase for mock objects. */
trait Mocking
{
    protected function getMockBuilder(string $type): MockBuilder
    {
        return new MockBuilder($type);
    }

    public static function any(): Times
    {
        return new Times(0, PHP_INT_MAX);
    }

    public static function never(): Times
    {
        return self::exactly(0);
    }

    public static function once(): Times
    {
        return self::exactly(1);
    }

    public static function atLeastOnce(): Times
    {
        return new Times(1, PHP_INT_MAX);
    }

    public static function exactly(int $count): Times
    {
        return new Times($count, $count);
    }

    public static function throwException(\Throwable $exception): Thrower
    {
        return new Thrower($exception);
    }

    public static function onConsecutiveCalls(mixed ...$values): array
    {
        return $values;
    }
}
