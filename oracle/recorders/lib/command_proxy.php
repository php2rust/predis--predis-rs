<?php
// Loaded by ../command_tests.php once Predis can be autoloaded.

declare(strict_types=1);

namespace Recorder;

/** The command that the tests get from getCommand(): records each call. */
final class CommandProxy implements \Predis\Command\CommandInterface
{
    public function __construct(public readonly object $command)
    {
    }

    public function __call(string $method, array $arguments): mixed
    {
        return Log::call($this, $method, $arguments, fn () => $this->command->$method(...$arguments));
    }

    public function getId()
    {
        return $this->__call('getId', []);
    }

    public function setArguments(array $arguments)
    {
        return $this->__call('setArguments', [$arguments]);
    }

    public function setRawArguments(array $arguments)
    {
        return $this->__call('setRawArguments', [$arguments]);
    }

    public function getArguments()
    {
        return $this->__call('getArguments', []);
    }

    public function getArgument($index)
    {
        return $this->__call('getArgument', [$index]);
    }

    public function setSlot($slot)
    {
        return $this->__call('setSlot', [$slot]);
    }

    public function getSlot()
    {
        return $this->__call('getSlot', []);
    }

    public function parseResponse($data)
    {
        return $this->__call('parseResponse', [$data]);
    }

    public function parseResp3Response($data)
    {
        return $this->__call('parseResp3Response', [$data]);
    }

    public function serializeCommand(): string
    {
        return $this->__call('serializeCommand', []);
    }

    public static function deserializeCommand(string $serializedCommand): \Predis\Command\CommandInterface
    {
        throw new \LogicException('a static call is not recorded');
    }
}
