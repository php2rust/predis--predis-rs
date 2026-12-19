<?php
// Records the slots and nodes that Predis' two rings give for hashes, at
// their ends too, with several weights and replicas. From the repository's
// root, with the upstream checkout:
//   docker run --rm -v "$PWD:/w:ro" -w /w php:8.4.27-cli php \
//     oracle/recorders/hash_rings.php > crates/predis/tests/data/hash_rings.json

declare(strict_types=1);

require 'upstream/predis/predis/autoload.php';

mt_srand(1);
$lines = [];
foreach (['HashRing' => [128, 1, 7], 'KetamaRing' => [160]] as $name => $allReplicas) {
    $class = "Predis\\Cluster\\Distributor\\$name";
    foreach ($allReplicas as $replicas) {
        foreach ([[null], [null, null, null], [100, 50, 3], [1, 0, 250, 33, 7]] as $weights) {
            $ring = $name === 'HashRing' ? new $class($replicas) : new $class();
            foreach ($weights as $i => $weight) {
                $ring->add("node:$i", $weight);
            }
            $hashes = [0, 1, 0x7FFFFFFF, 0x80000000, 0xFFFFFFFE, 0xFFFFFFFF];
            for ($i = 0; $i < 20; ++$i) {
                $hashes[] = mt_rand(0, 0xFFFF) << 16 | mt_rand(0, 0xFFFF);
            }
            // the hash of a point, and those beside it
            $slot = $ring->getSlot(0x40000000);
            array_push($hashes, $slot - 1, $slot, $slot + 1);
            $found = [];
            foreach ($hashes as $hash) {
                $found[] = [$hash, $ring->getSlot($hash), $ring->getByHash($hash)];
            }
            $lines[] = json_encode([
                'class' => $name, 'replicas' => $replicas, 'weights' => $weights, 'found' => $found,
            ], JSON_THROW_ON_ERROR);
        }
    }
}
echo "[\n", implode(",\n", $lines), "\n]\n";
