<?php
// Loaded by ../connected_tests.php once Predis can be autoloaded.

declare(strict_types=1);

namespace Recorder;

use Predis\Command\Argument\Search\HybridSearch\HybridSearchQuery;

/** The client of a connected test: records each call and its reply. */
final class RecordedClient extends \Predis\Client
{
    public function __construct($parameters = null, $options = null)
    {
        parent::__construct($parameters, $options);
        Log::client($this, $parameters, $options);
    }

    public function __call($commandID, $arguments)
    {
        if (array_any($arguments, static fn ($argument) => $argument instanceof HybridSearchQuery)) {
            // closures build the query: the command has what they made
            return $this->executeCommand($this->createCommand($commandID, $arguments));
        }

        return Log::call($this, [], $commandID, $arguments, fn () => parent::__call($commandID, $arguments));
    }

    /** $client->$name, a container of commands. */
    public function __get(string $name)
    {
        return new Recorded($this, ['container' => $name], parent::__get($name));
    }

    public function executeCommand(\Predis\Command\CommandInterface $command)
    {
        return Log::call($this, [], 'executeCommand', [$command], fn () => parent::executeCommand($command));
    }

    public function executeRaw(array $arguments, &$error = null)
    {
        return Log::call($this, [], 'executeRaw', [$arguments], function () use ($arguments, &$error) {
            return parent::executeRaw($arguments, $error);
        });
    }

    public function pipeline(...$arguments)
    {
        return $this->block('pipeline', $arguments[0], fn ($block) => parent::pipeline($block));
    }

    public function transaction(...$arguments)
    {
        return $this->block('transaction', $arguments[0], fn ($block) => parent::transaction($block));
    }

    /** Records a block of commands as the list of its commands. */
    private function block(string $method, \Closure $block, \Closure $call): mixed
    {
        $commands = new Commands();
        $block($commands);
        $run = static function ($context) use ($commands): void {
            foreach ($commands->calls as [$id, $arguments]) {
                $context->$id(...$arguments);
            }
        };

        return Log::call($this, [], $method, [$commands->calls], static fn () => $call($run));
    }

    public function getConnection()
    {
        if (Log::isNested()) {
            return parent::getConnection();
        }

        return new Recorded($this, ['connection' => true], parent::getConnection());
    }
}

/** The commands that a block gives to a pipeline or a transaction. */
final class Commands implements \Predis\ClientContextInterface
{
    public array $calls = [];

    public function __call($method, $arguments)
    {
        $this->calls[] = [$method, $arguments];

        return $this;
    }

    public function executeCommand(\Predis\Command\CommandInterface $command)
    {
        throw new \LogicException('cannot record a command object of a block');
    }

    public function execute($callable = null)
    {
        throw new \LogicException('cannot record the end of a block');
    }
}

/** A container or the connection of a client: records each call. */
final class Recorded
{
    public function __construct(private RecordedClient $client, private array $target, private object $object)
    {
    }

    public function __call(string $method, array $arguments): mixed
    {
        return Log::call(
            $this->client,
            $this->target,
            $method,
            $arguments,
            fn () => $this->object->$method(...$arguments)
        );
    }
}
