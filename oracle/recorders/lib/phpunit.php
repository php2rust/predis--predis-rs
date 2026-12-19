<?php
// The part of PHPUnit that upstream's disconnected command tests use, so
// that the recorders need PHP and the pinned checkout only: the assertions
// are checked as PHPUnit checks them, and a failed one stops the recorder.

declare(strict_types=1);

namespace PHPUnit\Framework {
    class AssertionFailedError extends \Exception
    {
    }

    class SkippedTestError extends \Exception
    {
    }

    abstract class TestCase
    {
        /** @var array{class?: string, message?: string, pattern?: string} */
        public array $expected = [];

        public int $assertions = 0;

        private static ?self $running = null;

        protected function setUp(): void
        {
        }

        protected function tearDown(): void
        {
        }

        public function runBare(string $method, array $arguments): void
        {
            self::$running = $this;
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

        private static function check(bool $holds, string $message): void
        {
            ++self::$running->assertions;
            if (!$holds) {
                throw new AssertionFailedError($message);
            }
        }

        public function getName(bool $withDataSet = true): string
        {
            return '';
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

        public static function assertSame($expected, $actual, string $message = ''): void
        {
            self::check($expected === $actual, $message . var_export($expected, true) . ' !== ' . var_export($actual, true));
        }

        public static function assertEquals($expected, $actual, string $message = ''): void
        {
            self::check($expected == $actual, $message . var_export($expected, true) . ' != ' . var_export($actual, true));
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
}

namespace PHPUnit\Util {
    class Test
    {
        // Only the connected tests' requirements are read from here.
        public static function parseTestMethodAnnotations(string $class, ?string $method = ''): array
        {
            return [];
        }
    }
}
