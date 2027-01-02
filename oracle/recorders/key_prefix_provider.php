<?php
// Records KeyPrefixProcessorTest::commandArgumentsDataProvider(): checks
// what upstream's KeyPrefixProcessor gives for each case, and writes
// [[commandId, arguments, arguments with the prefix], ...], one case a
// line, with values as command_tests.php writes them.
//
// Run from the repository root:
//   docker run --rm -v $PWD:/w:ro -w /w php:8.4.27-cli-bookworm \
//     php oracle/recorders/key_prefix_provider.php \
//     > crates/predis/tests/data/key_prefix_provider.json

declare(strict_types=1);

namespace Recorder;

require __DIR__ . '/lib/recorder.php';

$source = file_get_contents(ROOT . '/tests/Predis/Command/Processor/KeyPrefixProcessorTest.php');
if (!preg_match('/function commandArgumentsDataProvider\(\): array\s*\{(.*?)\n    \}/s', $source, $provider)) {
    throw new \LogicException('provider not found');
}
preg_match_all('/^use Predis\\\\.*;$/m', $source, $uses);
$cases = eval('namespace Provider; ' . implode(' ', $uses[0]) . $provider[1]);

$processor = new \Predis\Command\Processor\KeyPrefixProcessor('prefix:');
$factory = new \Predis\Command\RedisFactory();
$lines = [];
foreach ($cases as [$id, $arguments, $expected]) {
    $given = encode($arguments);
    $command = $factory->create($id, $arguments);
    $processor->process($command);
    if ($command->getArguments() !== $expected) {
        throw new \LogicException("$id: another result than the expected one");
    }
    $lines[] = json([$id, $given, encode($expected)]);
}
echo "[\n", implode(",\n", $lines), "\n]\n";
