<?php

// Usage: php random_env.php <seed> <path>. Writes one random environment file.
// Even seeds write a file that the Rust application can load: quoted values, no stray quote, no
// backslash, no lone CR, and every line an assignment. Odd seeds write anything.
mt_srand((int) $argv[1]);
$clean = (int) $argv[1] % 2 === 0;

$safe = [
    'plain', ' ', '#', '#!', '%', '%s', '`id`', ';', '|', '&', '<', '>', '=', '==', "\t", 'é', '日本',
    "\u{00A0}", 'base64:'.base64_encode(random_bytes(12)), 'eyJpdiI6', 'null', 'true', '0',
];
$pieces = $clean ? $safe : array_merge($safe, [
    '', '$', '${A}', '$(id)', '\\', '\\\\', '\\"', '"', "'", "\0", "\r", "\u{FEFF}",
]);

$name = fn () => ['APP_', 'DB_', 'A', 'X_Y', 'export A', 'K'][mt_rand(0, 5)].mt_rand(0, 9);
$text = function () use ($pieces) {
    $text = '';
    for ($i = mt_rand(0, 6); $i > 0; $i--) {
        $text .= $pieces[mt_rand(0, count($pieces) - 1)];
    }

    return $text;
};
$value = function () use ($text, $clean) {
    $first = $text();
    $second = $text();

    return match (mt_rand(0, $clean ? 3 : 4)) {
        0 => '"'.$first.'"',
        1 => "'".$first."'",
        2 => '"'.$first."\n".$second.'"',
        3 => "'".$first."\n\n# not a comment\n".$second."'",
        default => $first,
    };
};

$eols = $clean ? ["\n", "\r\n"] : ["\n", "\r\n", "\r"];
$eol = $eols[mt_rand(0, count($eols) - 1)];
$lines = mt_rand(0, 1) ? ["\u{FEFF}"] : [];

for ($i = mt_rand(0, 30); $i > 0; $i--) {
    $lines[] = match (mt_rand(0, 9)) {
        0 => '# '.$text(),
        1 => '',
        2 => $clean ? $name().'=' : 'NO_EQUALS_'.mt_rand(0, 9),
        default => $name().(mt_rand(0, 3) ? '=' : ' = ').$value().(mt_rand(0, 5) ? '' : ' # trailing'),
    };
}

file_put_contents($argv[2], implode($eol, $lines).(mt_rand(0, 1) ? $eol : ''));
