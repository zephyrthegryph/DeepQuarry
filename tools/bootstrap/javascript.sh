#!/bin/sh
# bootstrap/bun
#
# Bun-finding script for all `sh` environments, including Linux, MSYS2,
# Git for Windows, and GitHub Desktop. Invokable from CLI or automation.
#
# If a bun executable installed by a bootstrapper is present, it will be used.
# Otherwise, this script requires a system `bun` to be provided.
set -e

# Load Bun version from dependencies.sh
OldPWD="$PWD"
case "$0" in
    */*) BootstrapDir="${0%/*}" ;;
    *) BootstrapDir=. ;;
esac
BootstrapDir="${BuildBootstrapDir:-$BootstrapDir}"
cd "$BootstrapDir/../.."
. ./dependencies.sh  # sets BUN_VERSION (define this in dependencies.sh)
cd "$OldPWD"
BunVersion="$BUN_VERSION"
BunFullVersion="bun-v$BunVersion"

# Check if symlinks are supported in this directory
test_symlink_support() {
    echo "Testing symlink support."
    TMPDIR=$(mktemp -d)
    TARGET="$TMPDIR/target.txt"
    LINK="$TMPDIR/link.txt"
    echo "test" > "$TARGET"
    if ln -s "$TARGET" "$LINK" 2>/dev/null; then
        rm -rf "$TMPDIR"
        echo "Symlinks are supported."
        return 0
    else
        rm -rf "$TMPDIR"
        echo "File system does not support symlinks. Compilation won't be possible."
        exit 1
    fi
}

# The probe costs several process spawns on Windows and its answer does not change for a checkout:
# a marker under the gitignored data/ skips it after the first pass.
SymlinkMarker="$BootstrapDir/../../data/.symlink_ok"
if [ ! -f "$SymlinkMarker" ]; then
    test_symlink_support
    mkdir -p "$(dirname "$SymlinkMarker")" 2>/dev/null && : > "$SymlinkMarker" 2>/dev/null || true
fi

# If Bun is not present, install using the official installer.
if ! command -v bun >/dev/null 2>&1; then
    echo "Bun not found, installing with official installer..."
    curl -fsSL https://bun.sh/install | bash -s $BunFullVersion
    if [ -d "$HOME/.bun/bin" ]; then
        export PATH="$HOME/.bun/bin:$PATH"
    else
        echo "Bun installation directory not found. Please check the installation."
        exit 1
    fi
fi

echo "Using Bun (pinned $BunVersion)"
# Shared transpiler cache can resolve across identical worktrees; keep it off.
export BUN_RUNTIME_TRANSPILER_CACHE_PATH=0
# An npm-installed bun is a sh shim that runs uname and cygpath before the executable on every start (two process starts in Git
# Bash); run the executable behind it directly when it is there.
BunExe="$(command -v bun)"
case "$BunExe" in
    */npm/bun) [ -x "${BunExe%/bun}/node_modules/bun/bin/bun.exe" ] && BunExe="${BunExe%/bun}/node_modules/bun/bin/bun.exe" ;;
esac
# The pin is enforced, not just printed: a different Bun transpiles and behaves differently from CI's. The check starts bun once, so its
# result is kept in a marker under the gitignored data/ and repeated only when the executable is newer than the marker or the pin changed.
BunMarker="$BootstrapDir/../../data/.bun_version_ok"
# Use shell builtins for the common case. A missing or partial marker must recheck.
if [ ! -f "$BunMarker" ] || [ "$BunExe" -nt "$BunMarker" ] || ! IFS= read -r BunRecorded <"$BunMarker" || [ "$BunRecorded" != "$BunVersion" ]; then
    BunActual="$("$BunExe" --version 2>/dev/null | tr -d '\r')"
    if [ "$BunActual" != "$BunVersion" ]; then
        echo "Bun $BunActual is installed at $BunExe but this checkout pins Bun $BunVersion (dependencies.sh). Install $BunVersion (curl -fsSL https://bun.sh/install | bash -s $BunFullVersion) or set BUN_ANY_VERSION=1 to run anyway." >&2
        [ "${BUN_ANY_VERSION:-}" = 1 ] || exit 1
    else
        mkdir -p "${BunMarker%/*}" 2>/dev/null && printf '%s\n' "$BunVersion" >"$BunMarker" 2>/dev/null || true
    fi
fi
export BUILD_BUN_START="${EPOCHREALTIME:-}"
exec "$BunExe" "$@"
