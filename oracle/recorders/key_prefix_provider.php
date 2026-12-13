<?php
// Records KeyPrefixProcessorTest::commandArgumentsDataProvider() and what
// upstream's KeyPrefixProcessor gives for each case, as JSON:
// [[commandId, arguments, expected, actual], ...].
//
// Run from the repository root:
//   docker run --rm -v $PWD:/w:ro -w /w php:8.4.27-cli-bookworm \
//     php oracle/recorders/key_prefix_provider.php \
//     > crates/predis/tests/data/key_prefix_provider.json

declare(strict_types=1);

$root = 'upstream/predis/predis';
spl_autoload_register(static function (string $class) use ($root): void {
    if (str_starts_with($class, 'Predis\\')) {
        $file = $root . '/src/' . str_replace('\\', '/', substr($class, 7)) . '.php';
        if (is_file($file)) {
            require $file;
        }
    }
});

$source = file_get_contents($root . '/tests/Predis/Command/Processor/KeyPrefixProcessorTest.php');
if (!preg_match('/function commandArgumentsDataProvider\(\): array\s*\{(.*?)\n    \}/s', $source, $m)) {
    fwrite(STDERR, "provider not found\n");
    exit(1);
}
$cases = eval($m[1]);

$processor = new Predis\Command\Processor\KeyPrefixProcessor('prefix:');
$out = [];
foreach ($cases as [$id, $arguments, $expected]) {
    $command = new Predis\Command\RawCommand($id);
    $command->setRawArguments($arguments);
    $processor->process($command);
    $out[] = [$id, $arguments, $expected, $command->getArguments()];
}
// A string that is not UTF-8 is written as {"hex": "<bytes>"}.
$encode = static function (mixed $value) use (&$encode): mixed {
    if (is_array($value)) {
        return array_map($encode, $value);
    }
    if (is_string($value) && !mb_check_encoding($value, 'UTF-8')) {
        return ['hex' => bin2hex($value)];
    }
    return $value;
};
echo json_encode($encode($out), JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_THROW_ON_ERROR), "\n";
