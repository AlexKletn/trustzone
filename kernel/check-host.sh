#!/usr/bin/env bash
set -euo pipefail

if [[ $# != 2 || $1 != /* || $2 != /* || -e $2 || -L $2 ]]; then
    printf 'Использование: bash %s /путь/к/linux /новый/каталог\n' "$0" >&2
    exit 2
fi

kernel=$1
build=$2
source=$(cd "$(dirname "$0")" && pwd -P)

mkdir "$build"
CARGO_TARGET_DIR="$build/host" cargo test --manifest-path "$source/../Cargo.toml" --locked --offline
sh "$source/qsee/listener_scm_test.sh" "$kernel"
bash "$source/build.sh" "$kernel" "$build/arm64"
