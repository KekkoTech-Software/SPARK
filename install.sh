#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-only
# Copyright (c) 2026 KekkoTech Software
#
# Installs SPARK on macOS and Linux:
#   curl -fsSL https://raw.githubusercontent.com/KekkoTech-Software/SPARK/main/install.sh | sh
set -eu

if [ -t 1 ] && [ -z "${NO_COLOR:-}" ]; then
    c() { printf '\033[1;38;5;%sm%s\033[0m' "$1" "$2"; }
else
    c() { printf '%s' "$2"; }
fi
step() { echo "  $(c 208 '▸') $*"; }
ok() { echo "  $(c 114 '✓') $*"; }
fail() { echo "  $(c 203 '✗') $*" >&2; exit 1; }

# All in a function: an interrupted download never runs half a script.
main() {
    base=${SPARK_BASE:-https://github.com/KekkoTech-Software/SPARK/releases/latest/download}
    printf '\n  %s\n\n' "$(c 220 '⚡ SPARK') Software Packages And Releases Keeper for KekkoTech"
    case $(uname -s) in
        Darwin) os=macos ;;
        Linux) os=linux ;;
        *) fail "unsupported system: $(uname -s)" ;;
    esac
    case $(uname -m) in
        arm64 | aarch64) arch=arm64 ;;
        x86_64 | amd64) arch=x64 ;;
        *) fail "unsupported processor: $(uname -m)" ;;
    esac
    # Under Rosetta a terminal says x86_64 on Apple Silicon too.
    if [ "$os" = macos ] && [ "$(sysctl -n hw.optional.arm64 2>/dev/null)" = 1 ]; then arch=arm64; fi

    file=spark-$os-$arch
    dir=$HOME/.local/bin
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT

    step "Downloading $file"
    curl -fsSL --retry 3 -o "$tmp/$file" "$base/$file" || fail "download failed"
    curl -fsSL --retry 3 -o "$tmp/SHA256SUMS" "$base/SHA256SUMS" || fail "download failed"
    want=$(awk -v f="$file" '$2 == f { print $1 }' "$tmp/SHA256SUMS")
    if command -v sha256sum >/dev/null; then
        got=$(sha256sum "$tmp/$file")
    else
        got=$(shasum -a 256 "$tmp/$file")
    fi
    if [ -z "$want" ] || [ "${got%% *}" != "$want" ]; then fail "wrong checksum, try again"; fi

    mkdir -p "$dir"
    chmod 755 "$tmp/$file"
    mv -f "$tmp/$file" "$dir/spark"
    ok "$("$dir/spark" --version) installed in $dir"

    case ":$PATH:" in
        *":$dir:"*) ok "Ready: spark --help" ;;
        *)
            case ${SHELL:-} in
                */zsh) profile=${ZDOTDIR:-$HOME}/.zshrc ;;
                */bash) if [ "$os" = macos ]; then profile=$HOME/.bash_profile; else profile=$HOME/.bashrc; fi ;;
                *) profile=$HOME/.profile ;;
            esac
            # shellcheck disable=SC2016
            line='export PATH="$HOME/.local/bin:$PATH"'
            grep -qsF "$line" "$profile" || printf '\n# SPARK\n%s\n' "$line" >>"$profile"
            ok "Open a new terminal, then: spark --help"
            ;;
    esac
    echo
}

main
