#!/usr/bin/env bash
# Usage: bench.sh <laravel app> <rust binary> <output dir>
# Times the commands as users run them: `php artisan` against the release binary.
set -euo pipefail

php_app=$1
rust_bin=$(realpath "$2")
out=$(realpath "$3")
rust_app=$(mktemp -d)
mkdir -p "$out"
key="base64:$(head -c 32 /dev/urandom | base64 -w0)"

cp "$php_app/.env.example" "$php_app/.env.oracle"
cp "$php_app/.env.example" "$rust_app/.env.oracle"
for i in $(seq 1 10000); do echo "VARIABLE_$i=value-$i-$RANDOM$RANDOM"; done > "$php_app/.env.large"
cp "$php_app/.env.large" "$rust_app/.env.large"

bench() {
    local name=$1
    shift
    hyperfine --shell=default --warmup 3 --runs "$runs" --export-markdown "$out/$name.md" --export-json "$out/$name.json" \
        -n php "cd $php_app && php artisan $* --no-interaction" \
        -n rust "cd $rust_app && $rust_bin $* --no-interaction"
}

runs=30 bench encrypt env:encrypt --env=oracle "--key=$key" --force
runs=30 bench decrypt env:decrypt --env=oracle "--key=$key" --force
runs=10 bench readable-10000 env:encrypt --env=large "--key=$key" --force --readable
runs=10 bench readable-update-10000 env:encrypt --env=large "--key=$key" --readable

cat "$out"/*.md
