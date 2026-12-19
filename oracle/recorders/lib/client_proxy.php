<?php
// Loaded by ../connected_tests.php once Predis can be autoloaded.

declare(strict_types=1);

namespace Recorder;

/** The client of a connected test: records each call and its reply. */
final class RecordedClient extends \Predis\Client
{
    public function __construct($parameters = null, $options = null)
    {
        parent::__construct($parameters, $options);
        Log::client($this, $parameters);
    }

    public function __call($commandID, $arguments)
    {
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

    public function getConnection()
    {
        return new Recorded($this, ['connection' => true], parent::getConnection());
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
