#!/usr/bin/env bash
set -euo pipefail

if [[ $# != 2 || $1 != /* || $2 != /* || -e $2 || -L $2 ]]; then
    printf 'Использование: %s /путь/к/linux /новый/каталог\n' "$0" >&2
    exit 2
fi

kernel=$1
build=$2
source=$(cd "$(dirname "$0")" && pwd -P)
mkdir -p "$build/module"
cp "$source/module/Kbuild" "$source/../src/"*.rs "$build/module/"
cp -a "$source/../src/transport" "$build/module/transport"
cp -a "$source/../src/linux_tee" "$build/module/linux_tee"
cp -a "$source/../src/executor" "$build/module/executor"
cp -a "$source/../src/qsee" "$build/module/qsee"
cp "$source/qsee/"{firmware,firmware_source,image}.rs "$build/module/"
cp -a "$source/../src/contract" "$build/module/contract"
cp -a "$source/../src/snapshot" "$build/module/snapshot"
cp -a "$source/../src/lifecycle" "$build/module/lifecycle"
cp -a "$source/shared" "$build/module/shared"
make -C "$kernel" M="$build/module" ARCH=arm64 \
    CROSS_COMPILE=aarch64-linux-gnu- LOCALVERSION= modules
