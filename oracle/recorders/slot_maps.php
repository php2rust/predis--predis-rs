<?php
// Records random calls on Predis' slot maps, with the node of the first
// twelve slots and count() after each call. From the repository's root, with
// the upstream checkout:
//   docker run --rm -v "$PWD:/w:ro" -w /w php:8.4.27-cli php \
//     oracle/recorders/slot_maps.php > crates/predis/tests/data/slot_maps.json

declare(strict_types=1);

require 'upstream/predis/predis/autoload.php';

mt_srand(1);
$lines = [];
foreach (['SlotMap', 'SimpleSlotMap'] as $name) {
    for ($case = 0; $case < 40; ++$case) {
        $class = "Predis\\Cluster\\$name";
        $map = new $class();
        $calls = [];
        for ($i = 0; $i < 8; ++$i) {
            $first = mt_rand(0, 11);
            $last = mt_rand($first, 11);
            $node = chr(mt_rand(ord('a'), ord('c')));
            $call = ['setSlots', 'offsetSet', 'offsetUnset'][mt_rand(0, 2)];
            match ($call) {
                'setSlots' => $map->setSlots($first, $last, $node),
                'offsetSet' => $map[$first] = $node,
                'offsetUnset' => $map->offsetUnset($first),
            };
            $calls[] = [
                'call' => $call, 'first' => $first, 'last' => $last, 'node' => $node,
                'slots' => array_map(static fn ($slot) => $map[$slot], range(0, 11)),
                'count' => count($map),
            ];
        }
        $lines[] = json_encode(['class' => $name, 'calls' => $calls], JSON_THROW_ON_ERROR);
    }
}
echo "[\n", implode(",\n", $lines), "\n]\n";
