<?php

// Usage: php random_env.php <seed> <path>. Writes one random environment file.
mt_srand((int) $argv[1]);

$pieces = [
    'plain', '', ' ', '#', '#!', '%', '%s', '$', '${A}', '$(id)', '`id`', ';', '|', '&', '<', '>',
    '\\', '\\\\', '\\"', '"', "'", '=', '==', "\t", "\0", "\r", 'é', '日本', "\u{00A0}", "\u{FEFF}",
    'base64:'.base64_encode(random_bytes(12)), 'eyJpdiI6', 'null', 'true', '0',
];

$name = fn () => ['APP_', 'DB_', 'A', 'X_Y', 'export A', 'K'][mt_rand(0, 5)].mt_rand(0, 9);
$value = function () use ($pieces) {
    $value = '';
    for ($i = mt_rand(0, 6); $i > 0; $i--) {
        $value .= $pieces[mt_rand(0, count($pieces) - 1)];
    }

    return match (mt_rand(0, 4)) {
        0 => '"'.$value.'"',
        1 => "'".$value."'",
        2 => '"'.$value."\n".$value.'"',
        default => $value,
    };
};

$eols = ["\n", "\r\n", "\r"];
$eol = $eols[mt_rand(0, 2)];
$lines = mt_rand(0, 1) ? ["\u{FEFF}"] : [];

for ($i = mt_rand(0, 30); $i > 0; $i--) {
    $lines[] = match (mt_rand(0, 9)) {
        0 => '# '.$value(),
        1 => '',
        2 => 'NO_EQUALS_'.mt_rand(0, 9),
        default => $name().(mt_rand(0, 3) ? '=' : ' = ').$value().(mt_rand(0, 5) ? '' : ' # trailing'),
    };
}

file_put_contents($argv[2], implode($eol, $lines).(mt_rand(0, 1) ? $eol : ''));
