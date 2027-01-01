#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-only
# Copyright (c) 2026-2027 KekkoTech Software
#
# Installs SPARK and SPARK GUI on macOS and Linux:
#   curl -fsSL https://raw.githubusercontent.com/KekkoTech-Software/SPARK/main/install-gui.sh | sh
set -eu

if [ -t 1 ] && [ -z "${NO_COLOR:-}" ]; then
    c() { printf '\033[1;38;5;%sm%s\033[0m' "$1" "$2"; }
else
    c() { printf '%s' "$2"; }
fi
step() { echo "  $(c 208 '▸') $*"; }
ok() { echo "  $(c 114 '✓') $*"; }
fail() { echo "  $(c 203 '✗') $*" >&2; exit 1; }

find_spark() {
    if [ -x "$HOME/.local/bin/spark" ]; then
        printf '%s\n' "$HOME/.local/bin/spark"
    elif command -v spark >/dev/null 2>&1; then
        command -v spark
    fi
}

# All in a function: an interrupted download never runs half a script.
main() {
    install_url=${SPARK_INSTALL_URL:-https://raw.githubusercontent.com/KekkoTech-Software/SPARK/main/install.sh}
    spark=$(find_spark || true)

    if [ -z "$spark" ]; then
        step "Installing SPARK CLI"
        curl -fsSL "$install_url" | sh || fail "SPARK CLI installation failed"
        spark=$(find_spark || true)
        if [ -z "$spark" ]; then
            fail "SPARK CLI was installed, but could not be found"
        fi
    else
        ok "Found $("$spark" --version) at $spark"
    fi

    step "Installing SPARK GUI"
    "$spark" install spark-gui || fail "SPARK GUI installation failed"
    ok "SPARK GUI is ready. To update later: spark update spark-gui"
    echo
}

main
