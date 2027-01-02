<?php
// The part of PHPUnit that upstream's command tests use, so that the
// recorders need PHP and the pinned checkout only: the assertions are
// checked as PHPUnit checks them, and a failed one throws.

declare(strict_types=1);

namespace PHPUnit\Framework {
    class AssertionFailedError extends \Exception
    {
    }

    class SkippedTestError extends \Exception
    {
    }

    abstract class Assert
    {
        protected static ?TestCase $running = null;

        protected static function check(bool $holds, string $message): void
        {
            ++self::$running->assertions;
            if (!$holds) {
                throw new AssertionFailedError($message);
            }
        }

        // PredisTestCase calls the one of its grandparent.
        public static function assertMatchesRegularExpression(string $pattern, string $string, $message = ''): void
        {
            self::check(preg_match($pattern, $string) === 1, $message . "$string does not match $pattern");
        }
    }

    abstract class TestCase extends Assert
    {
        use \Recorder\Mocking;

        /** @var array{class?: string, message?: string, pattern?: string} */
        public array $expected = [];

        public int $assertions = 0;

        private string $method = '';

        protected function setUp(): void
        {
        }

        protected function tearDown(): void
        {
        }

        public function runBare(string $method, array $arguments): void
        {
            self::$running = $this;
            $this->method = $method;
            $this->setUp();
            $this->assertions = 0;
            try {
                $this->$method(...array_values($arguments));
            } catch (AssertionFailedError | SkippedTestError $e) {
                throw $e;
            } catch (\Throwable $e) {
                if ($this->expected === []) {
                    throw $e;
                }
                $class = $this->expected['class'] ?? \Throwable::class;
                self::check($e instanceof $class, get_class($e) . " is not a $class: {$e->getMessage()}");
                self::check(
                    str_contains($e->getMessage(), $this->expected['message'] ?? ''),
                    "unexpected message: {$e->getMessage()}"
                );
                $pattern = $this->expected['pattern'] ?? '//';
                self::check(preg_match($pattern, $e->getMessage()) === 1, "unexpected message: {$e->getMessage()}");

                return;
            } finally {
                $this->tearDown();
            }
            if ($this->expected !== []) {
                throw new AssertionFailedError('the expected exception was not thrown');
            }
        }

        public function getName(bool $withDataSet = true): string
        {
            return $this->method;
        }

        public static function markTestSkipped(string $message = ''): void
        {
            throw new SkippedTestError($message);
        }

        public function expectException(string $class): void
        {
            $this->expected['class'] = $class;
        }

        public function expectExceptionMessage(string $message): void
        {
            $this->expected['message'] = $message;
        }

        public function expectExceptionMessageMatches(string $pattern): void
        {
            $this->expected['pattern'] = $pattern;
        }

        /** A value in a message; an object can have itself in it. */
        private static function text(mixed $value): string
        {
            return is_object($value) ? get_class($value) : var_export($value, true);
        }

        public static function assertSame($expected, $actual, string $message = ''): void
        {
            self::check($expected === $actual, $message . self::text($expected) . ' !== ' . self::text($actual));
        }

        public static function assertEquals($expected, $actual, string $message = ''): void
        {
            // PHPUnit takes INF and -INF for equal.
            $finite = static function ($value) use (&$finite) {
                return is_array($value)
                    ? array_map($finite, $value)
                    : (is_float($value) && is_infinite($value) ? INF : $value);
            };
            self::check($expected == $actual || $finite($expected) == $finite($actual), $message . var_export($expected, true) . ' != ' . var_export($actual, true));
        }

        public static function assertNotSame($expected, $actual, string $message = ''): void
        {
            self::check($expected !== $actual, $message . self::text($actual) . ' is the same');
        }

        public static function assertEqualsCanonicalizing($expected, $actual, string $message = ''): void
        {
            sort($expected);
            sort($actual);
            self::assertEquals($expected, $actual, $message);
        }

        public static function assertNull($actual, string $message = ''): void
        {
            self::assertSame(null, $actual, $message);
        }

        public static function assertTrue($actual, string $message = ''): void
        {
            self::assertSame(true, $actual, $message);
        }

        public static function assertFalse($actual, string $message = ''): void
        {
            self::assertSame(false, $actual, $message);
        }

        public static function assertEmpty($actual, string $message = ''): void
        {
            self::check(empty($actual), $message . var_export($actual, true) . ' is not empty');
        }

        public static function assertIsArray($actual, string $message = ''): void
        {
            self::check(is_array($actual), $message . get_debug_type($actual) . ' is not an array');
        }

        public static function assertCount(int $expected, $actual, string $message = ''): void
        {
            self::assertSame($expected, count($actual), $message);
        }

        public static function assertArrayHasKey($key, $array, string $message = ''): void
        {
            self::check(array_key_exists($key, $array), $message . "no key $key");
        }

        public static function assertInstanceOf(string $class, $actual, string $message = ''): void
        {
            self::check($actual instanceof $class, $message . get_debug_type($actual) . " is not a $class");
        }

        public static function assertArrayNotHasKey($key, $array, string $message = ''): void
        {
            self::check(!array_key_exists($key, $array), $message . "the key $key");
        }

        public static function assertContainsOnlyInstancesOf(string $class, iterable $haystack, string $message = ''): void
        {
            foreach ($haystack as $value) {
                self::assertInstanceOf($class, $value, $message);
            }
        }

        public static function assertStringStartsWith(string $prefix, $actual, string $message = ''): void
        {
            self::check(str_starts_with($actual, $prefix), $message . var_export($actual, true) . " does not start with $prefix");
        }

        public static function assertNotEmpty($actual, string $message = ''): void
        {
            self::check(!empty($actual), $message . 'the value is empty');
        }

        public static function assertNotNull($actual, string $message = ''): void
        {
            self::check($actual !== null, $message . 'the value is null');
        }

        public static function assertIsInt($actual, string $message = ''): void
        {
            self::check(is_int($actual), $message . get_debug_type($actual) . ' is not an int');
        }

        public static function assertIsString($actual, string $message = ''): void
        {
            self::check(is_string($actual), $message . get_debug_type($actual) . ' is not a string');
        }

        public static function assertContains($needle, iterable $haystack, string $message = ''): void
        {
            self::check(in_array($needle, [...$haystack], true), $message . var_export($needle, true) . ' is not contained');
        }

        public static function assertStringContainsString(string $needle, string $haystack, string $message = ''): void
        {
            self::check(str_contains($haystack, $needle), $message . "'$needle' is not contained");
        }

        public static function assertStringNotContainsString(string $needle, string $haystack, string $message = ''): void
        {
            self::check(!str_contains($haystack, $needle), $message . "'$needle' is contained");
        }

        public static function assertStringContainsStringIgnoringCase(
            string $needle,
            string $haystack,
            string $message = ''
        ): void {
            self::check(stripos($haystack, $needle) !== false, $message . "'$needle' is not contained");
        }

        public static function assertIsFloat($actual, string $message = ''): void
        {
            self::check(is_float($actual), $message . get_debug_type($actual) . ' is not a float');
        }

        public static function assertGreaterThan($expected, $actual, string $message = ''): void
        {
            self::assertThat($actual, self::greaterThan($expected), $message);
        }

        public static function assertGreaterThanOrEqual($expected, $actual, string $message = ''): void
        {
            self::assertThat($actual, self::greaterThanOrEqual($expected), $message);
        }

        public static function assertLessThan($expected, $actual, string $message = ''): void
        {
            self::assertThat($actual, self::lessThan($expected), $message);
        }

        public static function assertLessThanOrEqual($expected, $actual, string $message = ''): void
        {
            self::assertThat($actual, self::lessThanOrEqual($expected), $message);
        }

        public static function greaterThan($value): Constraint\Constraint
        {
            return new Constraint\Compared("is greater than $value", static fn ($actual) => $actual > $value);
        }

        public static function greaterThanOrEqual($value): Constraint\Constraint
        {
            return new Constraint\Compared("is at least $value", static fn ($actual) => $actual >= $value);
        }

        public static function lessThan($value): Constraint\Constraint
        {
            return new Constraint\Compared("is less than $value", static fn ($actual) => $actual < $value);
        }

        public static function lessThanOrEqual($value): Constraint\Constraint
        {
            return new Constraint\Compared("is at most $value", static fn ($actual) => $actual <= $value);
        }

        public static function logicalAnd(Constraint\Constraint ...$constraints): Constraint\Constraint
        {
            return new Constraint\Compared(
                implode(' and ', array_map(static fn ($constraint) => $constraint->toString(), $constraints)),
                static fn ($actual) => array_all($constraints, static fn ($constraint) => $constraint->evaluate($actual))
            );
        }

        public static function assertEqualsWithDelta($expected, $actual, float $delta, string $message = ''): void
        {
            $same = static function ($expected, $actual) use (&$same, $delta): bool {
                if (is_array($expected) && is_array($actual)) {
                    return array_diff_key($expected, $actual) === [] && array_diff_key($actual, $expected) === []
                        && array_all($expected, static fn ($value, $key) => $same($value, $actual[$key]));
                }

                return is_numeric($expected) && is_numeric($actual)
                    ? abs($expected - $actual) <= $delta
                    : $expected == $actual;
            };
            self::check(
                $same($expected, $actual),
                $message . var_export($expected, true) . ' is not near ' . var_export($actual, true)
            );
        }

        public static function assertThat($actual, Constraint\Constraint $constraint, string $message = ''): void
        {
            self::check($constraint->evaluate($actual), $message . $constraint->toString());
        }
    }
}

namespace PHPUnit\Framework\Constraint {
    abstract class Constraint
    {
        abstract public function toString(): string;

        public function evaluate($other): bool
        {
            return $this->matches($other);
        }

        protected function matches($other): bool
        {
            return false;
        }
    }

    final class Compared extends Constraint
    {
        public function __construct(private string $text, private \Closure $holds)
        {
        }

        public function toString(): string
        {
            return $this->text;
        }

        protected function matches($other): bool
        {
            return ($this->holds)($other);
        }
    }
}

namespace PHPUnit\Util {
    class Test
    {
        public static function parseTestMethodAnnotations(string $class, ?string $method = ''): array
        {
            return [
                'class' => self::annotations((new \ReflectionClass($class))->getDocComment()),
                'method' => self::annotations((new \ReflectionMethod($class, $method))->getDocComment()),
            ];
        }

        /** @return array<string, list<string>> */
        private static function annotations(string|false $comment): array
        {
            preg_match_all('/^\s*\*\s*@(\w+)[ \t]*(.*?)[ \t]*\r?$/m', (string) $comment, $matches, PREG_SET_ORDER);
            $annotations = [];
            foreach ($matches as [, $name, $value]) {
                $annotations[$name][] = $value;
            }

            return $annotations;
        }
    }
}
