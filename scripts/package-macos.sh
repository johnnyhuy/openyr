#!/bin/sh
# Build a local app or ZIP candidate without any retail game assets.
set -eu
if [ "$(uname -s)" != Darwin ]; then
    printf '%s\n' 'OpenYR.app must be built on macOS.' >&2
    exit 1
fi
repo=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
cd "$repo"
cargo_bin=${CARGO:-cargo}
if ! command -v "$cargo_bin" >/dev/null 2>&1; then
    cargo_bin="$HOME/.cargo/bin/cargo"
fi
target_dir=${CARGO_TARGET_DIR:-target}
archive_dir=
identity=-
signing=ad-hoc
if [ "${1:-}" = --archive ]; then
    shift
    if [ "${1:-}" = --sign ]; then
        case "${2:-}" in
            "Developer ID Application: "?*) identity=$2 ;;
            *) printf '%s\n' 'Expected a Developer ID Application identity.' >&2; exit 2 ;;
        esac
        signing="Developer ID"
        shift 2
    fi
    archive_dir=${1:-"$target_dir/dist"}
fi
if [ "$#" -gt 1 ] || [ "${1:-}" = --sign ]; then
    printf '%s\n' 'Usage: package-macos.sh [app-path | --archive [--sign identity] [output-directory]]' >&2
    exit 2
fi

app=${1:-"$target_dir/OpenYR.app"}
if [ -n "$archive_dir" ]; then
    mkdir -p -- "$archive_dir"
    archive_dir=$(CDPATH='' cd -- "$archive_dir" && pwd)
    staging=$(mktemp -d "$archive_dir/.openyr-package.XXXXXXXX")
    trap 'rm -rf -- "$staging"' EXIT
    trap 'exit 1' HUP INT TERM
    app="$staging/OpenYR.app"
    # A shared intermediate build directory can also supply stale executables.
    target_dir="$staging/target"
    export CARGO_BUILD_BUILD_DIR="$target_dir"
fi

"$cargo_bin" build --locked --release --target-dir "$target_dir" -p yr-app --bin openyr --bin launch-openyr
package_id=$("$cargo_bin" pkgid --locked -p yr-app)
version=${package_id##*#}
version=${version##*@}
binary="$target_dir/release/openyr"
launcher="$target_dir/release/launch-openyr"
if [ -n "$archive_dir" ]; then
    arch=$(lipo -archs "$binary")
    case "$arch" in
        arm64|x86_64) ;;
        *) printf 'Expected one Mac architecture, found %s.\n' "$arch" >&2; exit 1 ;;
    esac
    launcher_arch=$(lipo -archs "$launcher")
    if [ "$launcher_arch" != "$arch" ]; then
        printf 'Expected %s for launch-openyr, found %s.\n' "$arch" "$launcher_arch" >&2
        exit 1
    fi
    archive="$archive_dir/OpenYR-$version-macos-$arch.zip"
    if [ -d "$archive" ]; then
        printf 'Archive path is a directory: %s\n' "$archive" >&2
        exit 1
    fi
fi

mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$binary" "$app/Contents/MacOS/openyr"
cp "$launcher" "$app/Contents/MacOS/launch-openyr"
chmod 755 "$app/Contents/MacOS/launch-openyr" "$app/Contents/MacOS/openyr"
cp packaging/macos/Info.plist "$app/Contents/Info.plist"
cp LICENSE "$app/Contents/Resources/LICENSE"
plutil -replace CFBundleShortVersionString -string "${version%%[-+]*}" "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
sign_code() {
    if [ "$identity" = - ]; then
        codesign --force --sign - "$1"
    else
        codesign --force --options runtime --timestamp --sign "$identity" "$1"
    fi
}
sign_code "$app/Contents/MacOS/openyr"
sign_code "$app"
codesign --verify --deep --strict "$app"
if [ -n "$archive_dir" ]; then
    ditto -c -k --keepParent "$app" "$staging/OpenYR.zip"
    mv -fh "$staging/OpenYR.zip" "$archive"
    printf 'Built %s (%s signing).\n' "$archive" "$signing"
else
    printf 'Built %s. Open it in Finder to start EB1.MMX.\n' "$app"
fi
