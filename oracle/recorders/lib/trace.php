<?php
// Traces the aggregate connections in upstream's tests: every call that a
// test makes on one, and what the aggregate does meanwhile: its calls on
// nodes, the nodes that it has made, and its random choices.

declare(strict_types=1);

namespace Recorder {
    use Predis\Command\CommandInterface;
    use Predis\Command\RawCommand;
    use Predis\Connection\FactoryInterface;
    use Predis\Connection\NodeConnectionInterface;
    use Predis\Connection\ParametersInterface;
    use Predis\Response\ErrorInterface;
    use Predis\Response\Status;
    use Predis\Retry\Retry;

    final class Trace
    {
        /** @var list<array> The calls of the test. */
        public static array $calls = [];
        /** @var list<NodeConnectionInterface> */
        private static array $nodes = [];
        /** @var list<object> The aggregates. */
        private static array $aggregates = [];
        /** What the running call has done so far; null outside of one. */
        private static ?array $events = null;
        /** Whether a node or a factory is running. */
        private static bool $isInside = false;

        public static function reset(): void
        {
            self::$calls = self::$nodes = self::$aggregates = [];
            self::$events = null;
            self::$isInside = false;
        }

        /** The parameters of the nodes, or null for a mock without any. */
        public static function nodes(): array
        {
            return array_map(
                static fn ($node) => $node->getParameters() === null ? null : self::parameters($node->getParameters()),
                self::$nodes
            );
        }

        /**
         * Runs $call, the method $method of an aggregate or of a $part of
         * the last one, and records it when the test calls it.
         */
        public static function call(object $object, ?string $part, string $method, array $arguments, \Closure $call): mixed
        {
            if (self::$events !== null) {
                return $call();
            }
            if ($part === null && !in_array($object, self::$aggregates, true)) {
                self::$aggregates[] = $object;
            }
            $on = $part === null
                ? array_search($object, self::$aggregates, true)
                : count(self::$aggregates) - 1;
            $entry = ['on' => $on] + ($part === null ? [] : ['part' => $part])
                + ['call' => $method, 'with' => array_map(self::value(...), $arguments)];
            self::$events = [];
            $start = hrtime(true);
            try {
                $result = $call();
                $outcome = ['returns' => $method === '__construct' ? null : self::value($result)];

                return $result;
            } catch (\Throwable $e) {
                $outcome = ['throws' => self::thrown($e)];
                throw $e;
            } finally {
                $seconds = round((hrtime(true) - $start) / 1e9);
                $entry += self::$events === [] ? [] : ['events' => self::$events];
                self::$events = null;
                self::$calls[] = $entry + $outcome + ($seconds > 1 ? ['seconds' => $seconds] : []);
            }
        }

        /** Runs $call, the method $method of a node or a factory, and records it. */
        public static function event(object $object, string $method, array $arguments, \Closure $call): mixed
        {
            if (self::$events === null || self::$isInside || in_array($method, ['getParameters', '__toString'], true)) {
                return $call();
            }
            self::$isInside = true;
            $entry = $object instanceof NodeConnectionInterface ? self::value($object) : ['factory' => true];
            $entry += ['call' => $method, 'with' => array_map(self::value(...), $arguments)];
            try {
                $result = $call();
                $outcome = ['returns' => self::value($result)];

                return $result;
            } catch (\Throwable $e) {
                $outcome = ['throws' => self::thrown($e)];
                throw $e;
            } finally {
                self::$isInside = false;
                self::$events[] = $entry + $outcome;
            }
        }

        /** Records a random choice of one of $count. */
        public static function pick(int $index, int $count): int
        {
            if (self::$events !== null) {
                self::$events[] = ['pick' => $index, 'of' => $count];
            }

            return $index;
        }

        private static function thrown(\Throwable $e): array
        {
            $node = method_exists($e, 'getConnection') ? self::value($e->getConnection()) : [];

            return ['class' => get_class($e), 'message' => $e->getMessage()] + $node;
        }

        /** The array of a slot map, as [first key, last key, value] for equal values. */
        private static function runs(array $value): array
        {
            $runs = [];
            foreach ($value as $key => $item) {
                $last = array_key_last($runs);
                if ($runs !== [] && $runs[$last][1] === $key - 1 && $runs[$last][2] === $item) {
                    $runs[$last][1] = $key;
                } else {
                    $runs[] = [$key, $key, $item];
                }
            }

            return $runs;
        }

        /** The parameters, without the `retry` that was not given. */
        private static function parameters(ParametersInterface $parameters): array
        {
            $all = $parameters->toArray();
            if ($parameters->isDisabledRetry()) {
                unset($all['retry']);
            }

            return self::value($all);
        }

        private static function retry(Retry $retry): array
        {
            $strategy = new \ReflectionObject($retry->getStrategy());
            $arguments = array_map(
                static fn ($property) => $property->getValue($retry->getStrategy()),
                $strategy->getProperties()
            );

            return [
                'retry' => $retry->getRetries(),
                'strategy' => $strategy->getShortName(),
                'arguments' => $arguments,
            ];
        }

        private static function value(mixed $value): mixed
        {
            if ($value instanceof \Iterator) {
                $value = iterator_to_array($value);
            }
            if (is_array($value) && count($value) > 1000) {
                return ['runs' => self::runs($value)];
            }
            if (is_array($value)) {
                return array_is_list($value)
                    ? array_map(self::value(...), $value)
                    : ['map' => array_map(
                        static fn ($k, $v) => [$k, self::value($v)],
                        array_keys($value),
                        $value
                    )];
            }
            if ($value instanceof NodeConnectionInterface) {
                $index = array_search($value, self::$nodes, true);
                if ($index === false) {
                    $index = count(self::$nodes);
                    self::$nodes[] = $value;
                }

                return ['node' => $index];
            }

            return match (true) {
                $value instanceof CommandInterface => [
                    'command' => $value->getId(),
                    'arguments' => encode($value->getArguments()),
                ] + ($value instanceof RawCommand ? ['raw' => true] : []),
                $value instanceof ParametersInterface => ['parameters' => self::parameters($value)],
                $value instanceof Retry => self::retry($value),
                $value instanceof FactoryInterface => ['factory' => true],
                $value instanceof \Closure => ['closure' => true],
                $value instanceof ErrorInterface => ['error' => $value->getMessage()],
                $value instanceof Status => ['status' => $value->getPayload()],
                is_object($value) => ['object' => get_class($value)],
                default => encode($value),
            };
        }
    }

    /**
     * Declares the class $class of upstream under the name `Upstream...`,
     * and a class with its own name whose public methods go through $trace,
     * the start of a call of Trace::call() or Trace::event().
     */
    function traced(string $class, string $trace, string $more = ''): void
    {
        $at = strrpos($class, '\\');
        [$namespace, $name] = [substr($class, 0, $at), substr($class, $at + 1)];
        load(ROOT . '/src/' . str_replace('\\', '/', substr($class, 7)) . '.php', [
            "/^class $name\\b/m" => "class Upstream$name",
            '/^    private (function|\$)/m' => '    protected $1',
        ]);
        $methods = '';
        foreach ((new \ReflectionClass("$namespace\\Upstream$name"))->getMethods(\ReflectionMethod::IS_PUBLIC) as $method) {
            $isStatic = $method->isStatic();
            $returns = returnType($method);
            $isVoid = $returns === ': void';
            $method = $method->getName();
            if ($isStatic || (str_starts_with($method, '__') && $method !== '__construct')) {
                continue;
            }
            $methods .= "#[\\ReturnTypeWillChange] public function $method(...\$arguments)$returns {"
                . ($isVoid ? '' : ' return') . " \\Recorder\\Trace::$trace '$method', \$arguments, fn () => parent::$method(...\$arguments)); }\n";
        }
        eval("namespace $namespace; class $name extends Upstream$name { $methods $more }");
    }

    traced('Predis\Cluster\SlotMap', "call(\$this, 'slotMap',");
    traced('Predis\Replication\ReplicationStrategy', "call(\$this, 'strategy',");
    foreach (['Cluster\PredisCluster', 'Replication\MasterSlaveReplication'] as $class) {
        traced("Predis\\Connection\\$class", 'call($this, null,');
    }
    traced('Predis\Connection\Replication\SentinelReplication', 'call($this, null,', <<<'PHP'
        public function sentinels(): array
        {
            return \Recorder\Trace::call($this, null, 'sentinels', [], fn () => $this->sentinels);
        }
        PHP);
    traced('Predis\Connection\Cluster\RedisCluster', 'call($this, null,', <<<'PHP'
        use \Recorder\Mock;

        protected function getRandomConnection()
        {
            if (!$this->isExpected('getRandomConnection')) {
                return parent::getRandomConnection();
            }
            $connection = $this->mocked('getRandomConnection', []);
            if ($connection === null && $this->pool === []) {
                return null;
            }
            $index = array_search($connection, array_values($this->pool), true);
            if ($index === false) {
                throw new \LogicException('the chosen connection is not in the pool');
            }
            \Recorder\Trace::pick($index, count($this->pool));

            return $connection;
        }
        PHP);
    traced('Predis\Connection\StreamConnection', 'event($this,');
    traced('Predis\Connection\Factory', 'event($this,');
}

namespace Predis\Connection\Cluster {
    function array_rand(array $array): mixed
    {
        $keys = array_keys($array);

        return $keys[\Recorder\Trace::pick(\array_rand($keys), count($keys))];
    }
}

namespace Predis\Connection\Replication {
    function array_rand(array $array): mixed
    {
        return \Predis\Connection\Cluster\array_rand($array);
    }

    function rand(int $first, int $last): int
    {
        return $first + \Recorder\Trace::pick(\rand($first, $last) - $first, $last - $first + 1);
    }
}
