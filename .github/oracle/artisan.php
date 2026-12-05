<?php

// Boots the application from .env.boot so that a hostile .env.oracle never reaches the boot parser.
require getcwd().'/vendor/autoload.php';

$app = require getcwd().'/bootstrap/app.php';
$app->loadEnvironmentFrom('.env.boot');

$kernel = $app->make(Illuminate\Contracts\Console\Kernel::class);
$status = $kernel->handle(
    $input = new Symfony\Component\Console\Input\ArgvInput,
    new Symfony\Component\Console\Output\ConsoleOutput
);
$kernel->terminate($input, $status);

exit($status);
