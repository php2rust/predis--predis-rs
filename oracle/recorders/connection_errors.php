<?php
// Records what Predis' StreamConnection does with a server that does not
// answer, or not as Redis does, and with the options of TLS: the reply of
// PING or the exception, and PHP's warnings. The servers are PHP streams of
// a second process; their certificate is made for the run. From the
// repository's root, with the upstream checkout:
//   docker run --rm -v "$PWD:/w:ro" -w /w php:8.4.27-cli php \
//     oracle/recorders/connection_errors.php \
//     > crates/predis/tests/data/connection_errors.json

declare(strict_types=1);

if (($argv[1] ?? '') === 'serve') {
    $server = json_decode($argv[2], true);
    $ssl = ['local_cert' => $server['certificate'], 'verify_peer' => false];
    $listener = stream_socket_server(
        'tcp://127.0.0.1:0',
        context: stream_context_create(['ssl' => $ssl]),
    );
    echo stream_socket_get_name($listener, false), "\n";
    $client = stream_socket_accept($listener);
    if ($server['tls']) {
        @stream_socket_enable_crypto($client, true, STREAM_CRYPTO_METHOD_TLS_SERVER);
    }
    fread($client, 100);
    @fwrite($client, $server['reply']);
    if ($server['holds']) {
        // Until the client goes.
        while (!feof($client) && fread($client, 100) !== false) {
        }
    }
    exit;
}

require 'upstream/predis/predis/autoload.php';

use Predis\Command\RawCommand;
use Predis\Connection\Parameters;
use Predis\Connection\StreamConnection;
use Predis\PredisException;
use Predis\Response\ErrorInterface;
use Predis\Response\Status;

/**
 * A certificate for redis.test, signed by itself, with its key; the name is
 * an alternative name of the certificate, or only its common name.
 */
function certificate(string $names): string
{
    $configuration = tempnam('/tmp', 'cnf');
    file_put_contents($configuration, "[req]\ndistinguished_name=n\n[n]\n[v]\nbasicConstraints=critical,CA:false\n$names");
    $key = openssl_pkey_new(['private_key_type' => OPENSSL_KEYTYPE_EC, 'curve_name' => 'prime256v1']);
    $options = ['config' => $configuration, 'digest_alg' => 'sha256', 'x509_extensions' => 'v'];
    $request = openssl_csr_new(['commonName' => 'redis.test'], $key, $options);
    $signed = openssl_csr_sign($request, null, $key, 2, $options);
    openssl_x509_export($signed, $certificate);
    openssl_pkey_export($key, $private);
    $file = tempnam('/tmp', 'crt');
    file_put_contents($file, $certificate . $private);

    return $file;
}

$certificate = certificate("subjectAltName=DNS:redis.test\n");
$common = certificate('');

function fingerprint(string $algorithm): string
{
    return openssl_x509_fingerprint(file_get_contents($GLOBALS['certificate']), $algorithm);
}

/** What a server answers, and whether it keeps the connection then. */
function server(
    string $reply = "+PONG\r\n",
    bool $holds = false,
    bool $tls = false,
    string $certificate = '{certificate}',
): array {
    return compact('reply', 'holds', 'tls', 'certificate');
}

/** The value with each string changed. */
function replaced(mixed $value, array $words): mixed
{
    return match (true) {
        is_array($value) => array_map(static fn ($value) => replaced($value, $words), $value),
        is_string($value) => strtr($value, $words),
        default => $value,
    };
}

$trusted = ['cafile' => '{certificate}', 'peer_name' => 'redis.test'];
$tls = static fn (array $ssl): array => [
    server(holds: true, tls: true),
    ['scheme' => 'tls', 'ssl' => $ssl],
];
$cases = [
    'nothing listens' => [null, ['port' => 1]],
    'an unknown host' => [null, ['host' => 'predis.invalid']],
    'no Unix socket' => [null, ['scheme' => 'unix', 'path' => '/tmp/nonexistent/redis.sock']],
    'a file that is no socket' => [null, ['scheme' => 'unix', 'path' => '/etc/passwd']],
    'no path' => [null, ['scheme' => 'unix']],
    'a named persistent Unix socket' => [
        null,
        ['scheme' => 'unix', 'path' => '/tmp/redis.sock', 'persistent' => 'name'],
    ],
    'a reply' => [server(), []],
    'no reply' => [server(''), []],
    'no reply in time' => [server('', true), ['read_write_timeout' => 0.2]],
    'half a bulk' => [server("\$10\r\nhalf"), []],
    'half a bulk in time' => [server("\$10\r\nhalf", true), ['read_write_timeout' => 0.2]],
    'half an array' => [server("*2\r\n:1\r\n"), []],
    'another protocol' => [server("HTTP/1.1 400 Bad Request\r\n\r\n"), []],
    'TLS of a server without it' => [server("-ERR no TLS\r\n"), ['scheme' => 'tls']],
    'TLS that nobody vouches for' => $tls([]),
    'TLS with the authority' => $tls($trusted),
    'rediss with the authority' => [
        server(holds: true, tls: true),
        ['scheme' => 'rediss', 'ssl' => $trusted],
    ],
    'TLS of another name' => $tls(['peer_name' => 'other.test'] + $trusted),
    'TLS of the host, which is another name' => $tls(['cafile' => '{certificate}']),
    'TLS of any name' => $tls(['cafile' => '{certificate}', 'verify_peer_name' => false]),
    'TLS of any authority' => $tls(['verify_peer' => false, 'peer_name' => 'redis.test']),
    'TLS of any authority and another name' => $tls(['verify_peer' => false]),
    'TLS without checks' => $tls(['verify_peer' => false, 'verify_peer_name' => false]),
    'TLS signed by itself' => $tls(['allow_self_signed' => true, 'peer_name' => 'redis.test']),
    'TLS without the file of the authority' => $tls(['cafile' => '/tmp/nonexistent.pem'] + $trusted),
    'TLS with a file without an authority' => $tls(['cafile' => '/etc/passwd'] + $trusted),
    'TLS of a common name' => [
        server(holds: true, tls: true, certificate: '{common}'),
        ['scheme' => 'tls', 'ssl' => ['cafile' => '{common}', 'peer_name' => 'redis.test']],
    ],
    'TLS of another common name' => [
        server(holds: true, tls: true, certificate: '{common}'),
        ['scheme' => 'tls', 'ssl' => ['cafile' => '{common}']],
    ],
    'TLS with the MD5' => $tls($trusted + ['peer_fingerprint' => '{md5}']),
    'TLS with the SHA-1' => $tls($trusted + ['peer_fingerprint' => '{sha1}']),
    'TLS with the SHA-256' => $tls($trusted + ['peer_fingerprint' => ['sha256' => '{sha256}']]),
    'TLS with another SHA-256' => $tls(
        $trusted + ['peer_fingerprint' => ['sha256' => str_repeat('0', 64)]],
    ),
    'TLS with an unknown digest' => $tls($trusted + ['peer_fingerprint' => ['crc' => '00']]),
    'TLS with an unnamed digest' => $tls($trusted + ['peer_fingerprint' => ['{sha256}']]),
    'TLS with half a digest' => $tls($trusted + ['peer_fingerprint' => '00']),
    'TLS with a number as the digest' => $tls($trusted + ['peer_fingerprint' => 1]),
];

$words = ['{certificate}' => $certificate, '{common}' => $common];
foreach (['md5', 'sha1', 'sha256'] as $algorithm) {
    $words["{{$algorithm}}"] = fingerprint($algorithm);
}
$lines = [];
foreach ($cases as $name => [$server, $parameters]) {
    $given = replaced($parameters, $words);
    $names = array_flip($words);
    if ($server !== null) {
        $command = [PHP_BINARY, __FILE__, 'serve', json_encode(replaced($server, $words))];
        $process = proc_open($command, [1 => ['pipe', 'w'], 2 => ['file', '/dev/null', 'w']], $pipes);
        [$given['host'], $given['port']] = explode(':', trim(fgets($pipes[1])));
        $names[':' . $given['port']] = ':{port}';
    }
    $warnings = [];
    set_error_handler(static function (int $level, string $message) use (&$warnings): bool {
        if (error_reporting() & $level) {
            $warnings[] = $message;
        }

        return true;
    });
    try {
        $connection = new StreamConnection(new Parameters($given));
        $reply = $connection->executeCommand(new RawCommand('PING'));
        $outcome = ['returns' => $reply instanceof Status || $reply instanceof ErrorInterface ? (string) $reply : $reply];
    } catch (PredisException|InvalidArgumentException $e) {
        $outcome = ['throws' => [
            'class' => $e::class,
            'message' => $e->getMessage(),
            'code' => $e->getCode(),
        ]];
    }
    restore_error_handler();
    $is_connected = isset($connection) && $connection->isConnected();
    unset($connection, $e);
    if ($server !== null) {
        fclose($pipes[1]);
        proc_close($process);
    }
    $case = compact('name', 'server', 'parameters') + $outcome
        + ['is_connected' => $is_connected, 'warnings' => $warnings];
    $lines[] = json_encode(replaced($case, $names), JSON_THROW_ON_ERROR | JSON_UNESCAPED_SLASHES);
}
echo "[\n", implode(",\n", $lines), "\n]\n";
