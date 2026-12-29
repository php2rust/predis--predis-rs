<?php
// The hash of the subject of a certificate, which is the name of its file in
// a `capath` (`openssl rehash`): each line is the hash, a tab and the
// certificate in base64. For crates/predis/src/socket/subject_hash.rs. From
// the repository's root, with an image that has the program `openssl`:
//   docker run --rm -i php:8.4.27-cli php < oracle/recorders/subject_hashes.php \
//     > crates/predis/tests/data/subject_hashes.tsv

/** One certificate; `$subject` is the section of a configuration. */
function certificate(string $subject, string $mask): string
{
    $configuration = tempnam('/tmp', 'cnf');
    file_put_contents($configuration, "[req]\ndistinguished_name=n\nprompt=no\nutf8=yes\nstring_mask=$mask\n[n]\n$subject\n");
    $command = 'openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -keyout /dev/null -days 3650 -multivalue-rdn -config ';
    $pem = shell_exec($command . escapeshellarg($configuration) . ' 2>/dev/null');
    unlink($configuration);

    return (string) $pem;
}

$subjects = [
    'CN=redis.test',
    'CN=Redis Test CA',
    "O=Redis Test\nCN=Certificate Authority",
    "C=JP\nST=Tokyo\nL=Chiyoda  Ku\nO=\"  Two  Spaces  \"\nCN=UPPER lower",
    "CN=\u{c9}cole \u{dc}ber \u{6771}\u{4eac}",
    "CN=a\u{a0}b",
    "C=US\nO=Example\n0.OU=One\n1.OU=Two\nemailAddress=Root@Example.COM\nCN=x",
    "O=b\n+CN=a\nC=DE",
    "CN=\"tab\\\\ta\"\nserialNumber=12 34",
    "dnQualifier=Q  q\nDC=example\nCN=x",
];
foreach ($subjects as $subject) {
    foreach (['utf8only', 'default', 'nombstr'] as $mask) {
        $pem = certificate($subject, $mask);
        if ('' === $pem) {
            continue;
        }
        openssl_x509_export($pem, $pem);
        $lines[openssl_x509_parse($pem)['hash'] . "\t" . preg_replace('/-----.*?-----|\s/', '', $pem)] = true;
    }
}
echo implode("\n", array_keys($lines)), "\n";
