#!/usr/bin/env bash
# Usage: oracle.sh <laravel app> <rust binary> <random files or seed list> <output dir>
# Each implementation must decrypt the other's file to the bytes that the other's own round trip
# gives. A blob round trip must also give back the source. Readable files that split the source
# into other entries, and sources that only Rust refuses, are counted and kept for review.
set -uo pipefail

oracle=$(cd "$(dirname "$0")" && pwd)
php_app=$1
rust_bin=$(realpath "$2")
random=$3
out=$4
rust_app=$(mktemp -d)
work=$(mktemp -d)
mkdir -p "$out"

php_cmd() { (cd "$php_app" && php "$oracle/artisan.php" "$@" --no-interaction >/dev/null 2>&1); }
rust_cmd() { (cd "$rust_app" && "$rust_bin" "$@" --no-interaction >/dev/null 2>&1); }
key() { echo "base64:$(head -c "$1" /dev/urandom | base64 -w0)"; }

cases=0 skipped=0 failures=0 refused=0 split=0

keep() {
    local dir="$out/$1"
    mkdir -p "$dir"
    cp "$source" "$dir/source.env"
    cp "$work"/* "$dir/" 2>/dev/null
    echo "$cipher $k $2" > "$dir/case.txt"
}

fail() {
    failures=$((failures + 1))
    keep "failure-$failures" "$1"
    echo "FAIL $label: $1"
}

check() {
    source=$1 cipher=$2 format=$3 label=$4
    local size=32
    [[ $cipher == aes-128-* ]] && size=16
    k=$(key $size)
    local decrypt=(env:decrypt --env=oracle "--cipher=$cipher" "--key=$k" --force)
    local encrypt=(env:encrypt --env=oracle "--cipher=$cipher" "--key=$k" --force)
    [[ $format == readable ]] && encrypt+=(--readable)
    cases=$((cases + 1))
    rm -f "$work"/*

    cp "$source" "$php_app/.env.oracle"
    if ! php_cmd "${encrypt[@]}" || ! cp "$php_app/.env.oracle.encrypted" "$work/php.encrypted" || ! php_cmd "${decrypt[@]}"; then
        skipped=$((skipped + 1))
        return
    fi
    cp "$php_app/.env.oracle" "$work/php-round-trip.env"

    cp "$source" "$rust_app/.env.oracle"
    if ! rust_cmd "${encrypt[@]}"; then
        [[ $label == valid* || $label =~ ^random\ [0-9]*[02468]\  ]] && { fail "rust refuses a file the application can load"; return; }
        refused=$((refused + 1))
        keep "refused-$refused" "only rust refuses this source"
        return
    fi
    cp "$rust_app/.env.oracle.encrypted" "$work/rust.encrypted"
    rust_cmd "${decrypt[@]}" || { fail "rust can't decrypt its own file"; return; }
    cp "$rust_app/.env.oracle" "$work/rust-round-trip.env"

    if [[ $format == blob ]]; then
        cmp -s "$work/php-round-trip.env" "$source" || { fail "the php round trip changed the file"; return; }
        cmp -s "$work/rust-round-trip.env" "$source" || { fail "the rust round trip changed the file"; return; }
    elif ! diff -q <(cut -d= -f1 "$work/php.encrypted") <(cut -d= -f1 "$work/rust.encrypted") >/dev/null; then
        split=$((split + 1))
        keep "split-$split" "the implementations split the source into other entries"
    fi

    cp "$work/rust.encrypted" "$php_app/.env.oracle.encrypted"
    php_cmd "${decrypt[@]}" || { fail "php can't decrypt the rust file"; return; }
    cp "$php_app/.env.oracle" "$work/php-from-rust.env"
    cmp -s "$work/php-from-rust.env" "$work/rust-round-trip.env" || { fail "php decrypts the rust file to other bytes"; return; }

    cp "$work/php.encrypted" "$rust_app/.env.oracle.encrypted"
    rust_cmd "${decrypt[@]}" || { fail "rust can't decrypt the php file"; return; }
    cp "$rust_app/.env.oracle" "$work/rust-from-php.env"
    cmp -s "$work/rust-from-php.env" "$work/php-round-trip.env" || { fail "rust decrypts the php file to other bytes"; return; }
}

for cipher in aes-128-cbc aes-256-cbc aes-128-gcm aes-256-gcm; do
    for format in blob readable; do
        check "$oracle/fixture.env" "$cipher" "$format" "fixture $cipher $format"
        check "$oracle/valid.env" "$cipher" "$format" "valid $cipher $format"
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

echo "cases=$cases skipped=$skipped failures=$failures refused=$refused split=$split"
[[ $failures -eq 0 ]]
