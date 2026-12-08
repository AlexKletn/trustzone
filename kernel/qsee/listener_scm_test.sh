#!/bin/sh
set -eu

if [ "$#" -ne 1 ]; then
    printf 'Использование: sh %s /путь/к/linux\n' "$0" >&2
    exit 2
fi

source=$1/drivers/firmware/qcom/qcom_scm.c
fixtures=$(dirname "$0")
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT

awk '
    /^enum qcom_scm_qseecom_tz_(owner|svc|cmd_listener) \{/ { capture = 1 }
    /^static int qcom_scm_qseecom_(listener_continue|continue_blocked|call)\(/ { capture = 1 }
    capture { print }
    capture && /^\};?$/ { capture = 0; count++ }
    END { if (count != 6) exit 1 }
' "$source" > "$scratch/scm_listener.inc"

"${CC:-cc}" -std=gnu11 -Wall -Wextra -Werror -I "$scratch" \
    "$fixtures/listener_scm_test.c" -o "$scratch/listener_scm_test"
"$scratch/listener_scm_test"
