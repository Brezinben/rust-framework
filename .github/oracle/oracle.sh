#!/usr/bin/env bash
# Usage: oracle.sh <laravel app> <rust binary> <random files> <output dir>
# Each implementation decrypts what the other encrypts, for each cipher and both formats.
set -uo pipefail

oracle=$(cd "$(dirname "$0")" && pwd)
php_app=$1
rust_bin=$(realpath "$2")
random=$3
out=$4
rust_app=$(mktemp -d)
mkdir -p "$out"

php_cmd() { (cd "$php_app" && php "$oracle/artisan.php" "$@" --no-interaction >/dev/null 2>&1); }
rust_cmd() { (cd "$rust_app" && "$rust_bin" "$@" --no-interaction >/dev/null 2>&1); }
key() { echo "base64:$(head -c "$1" /dev/urandom | base64 -w0)"; }

cases=0 skipped=0 failures=0

fail() {
    failures=$((failures + 1))
    local dir="$out/failure-$failures"
    mkdir -p "$dir"
    cp "$source" "$dir/source.env"
    echo "$1" > "$dir/reason.txt"
    cp "$php_app/.env.oracle.encrypted" "$dir/rust.encrypted" 2>/dev/null
    cp "$rust_app/.env.oracle.encrypted" "$dir/php.encrypted" 2>/dev/null
    cp "$out/expected" "$dir/expected.env" 2>/dev/null
    cp "$rust_app/.env.oracle" "$dir/rust-decrypted.env" 2>/dev/null
    cp "$php_app/.env.oracle" "$dir/php-decrypted.env" 2>/dev/null
    echo "$cipher $k" > "$dir/key.txt"
    echo "FAIL $label: $1"
}

check() {
    source=$1 cipher=$2 format=$3 label=$4
    local size=32
    [[ $cipher == aes-128-* ]] && size=16
    local k
    k=$(key $size)
    local options=(--env=oracle "--cipher=$cipher" "--key=$k" --force)
    [[ $format == readable ]] && options+=(--readable)
    cases=$((cases + 1))

    cp "$source" "$php_app/.env.oracle"
    cp "$source" "$rust_app/.env.oracle"

    if ! php_cmd env:encrypt "${options[@]}" || ! php_cmd env:decrypt --env=oracle "--cipher=$cipher" "--key=$k" --force; then
        skipped=$((skipped + 1))
        return
    fi
    cp "$php_app/.env.oracle" "$out/expected"
    [[ $format == blob ]] && ! cmp -s "$out/expected" "$source" && { fail "the php round trip changed the file"; return; }
    php_cmd env:encrypt "${options[@]}"

    rust_cmd env:encrypt "${options[@]}" || { fail "rust encrypt failed"; return; }
    if [[ $format == readable ]] && ! diff -q <(cut -d= -f1 "$php_app/.env.oracle.encrypted") <(cut -d= -f1 "$rust_app/.env.oracle.encrypted") >/dev/null; then
        fail "the readable files hold different names"
        return
    fi

    local swap
    swap=$(mktemp)
    mv "$php_app/.env.oracle.encrypted" "$swap"
    mv "$rust_app/.env.oracle.encrypted" "$php_app/.env.oracle.encrypted"
    mv "$swap" "$rust_app/.env.oracle.encrypted"

    php_cmd env:decrypt --env=oracle "--cipher=$cipher" "--key=$k" --force || { fail "php can't decrypt the rust file"; return; }
    cmp -s "$php_app/.env.oracle" "$out/expected" || { fail "php decrypts the rust file to other bytes"; return; }
    rust_cmd env:decrypt --env=oracle "--cipher=$cipher" "--key=$k" --force || { fail "rust can't decrypt the php file"; return; }
    cmp -s "$rust_app/.env.oracle" "$out/expected" || { fail "rust decrypts the php file to other bytes"; return; }
}

for cipher in aes-128-cbc aes-256-cbc aes-128-gcm aes-256-gcm; do
    for format in blob readable; do
        check "$oracle/fixture.env" "$cipher" "$format" "fixture $cipher $format"
    done
done

ciphers=(aes-128-cbc aes-256-cbc aes-128-gcm aes-256-gcm)
# A comma-separated list replays those seeds only.
seeds=$(if [[ $random == *,* ]]; then tr , ' ' <<< "$random"; else seq 1 "$random"; fi)
for seed in $seeds; do
    php "$oracle/random_env.php" "$seed" "$out/random.env"
    check "$out/random.env" "${ciphers[seed % 4]}" readable "random $seed readable"
    check "$out/random.env" "${ciphers[(seed + 1) % 4]}" blob "random $seed blob"
done

echo "cases=$cases skipped=$skipped failures=$failures"
[[ $failures -eq 0 ]]
