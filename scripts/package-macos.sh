#!/bin/sh
# Build a local app or ZIP candidate without any retail game assets.
set -eu
if [ "$(uname -s)" != Darwin ]; then
    printf '%s\n' 'OpenYR.app must be built on macOS.' >&2
    exit 1
fi
repo=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$repo"
cargo_bin=${CARGO:-cargo}
if ! command -v "$cargo_bin" >/dev/null 2>&1; then
    cargo_bin="$HOME/.cargo/bin/cargo"
fi
target_dir=${CARGO_TARGET_DIR:-target}
archive_dir=
if [ "${1:-}" = --archive ]; then
    shift
    archive_dir=${1:-"$target_dir/dist"}
fi
if [ "$#" -gt 1 ]; then
    printf '%s\n' 'Usage: package-macos.sh [app-path | --archive [output-directory]]' >&2
    exit 2
fi

"$cargo_bin" build --locked --release -p yr-app --bin openyr --bin launch-openyr
package_id=$("$cargo_bin" pkgid --locked -p yr-app)
version=${package_id##*#}
version=${version##*@}
binary="$target_dir/release/openyr"
app=${1:-"$target_dir/OpenYR.app"}
if [ -n "$archive_dir" ]; then
    arch=$(lipo -archs "$binary")
    case "$arch" in
        arm64|x86_64) ;;
        *) printf 'Expected one Mac architecture, found %s.\n' "$arch" >&2; exit 1 ;;
    esac
    mkdir -p -- "$archive_dir"
    archive_dir=$(CDPATH= cd -- "$archive_dir" && pwd)
    archive="$archive_dir/OpenYR-$version-macos-$arch.zip"
    if [ -d "$archive" ]; then
        printf 'Archive path is a directory: %s\n' "$archive" >&2
        exit 1
    fi
    staging=$(mktemp -d "$archive_dir/.openyr-package.XXXXXXXX")
    trap 'rm -rf -- "$staging"' EXIT
    trap 'exit 1' HUP INT TERM
    app="$staging/OpenYR.app"
fi

mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$binary" "$app/Contents/MacOS/openyr"
cp "$target_dir/release/launch-openyr" "$app/Contents/MacOS/launch-openyr"
chmod 755 "$app/Contents/MacOS/launch-openyr" "$app/Contents/MacOS/openyr"
cp packaging/macos/Info.plist "$app/Contents/Info.plist"
cp LICENSE "$app/Contents/Resources/LICENSE"
plutil -replace CFBundleShortVersionString -string "${version%%[-+]*}" "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app/Contents/MacOS/openyr"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
if [ -n "$archive_dir" ]; then
    ditto -c -k --keepParent "$app" "$staging/OpenYR.zip"
    mv -fh "$staging/OpenYR.zip" "$archive"
    printf 'Built %s with an ad-hoc signed app.\n' "$archive"
else
    printf 'Built %s. Open it in Finder to start EB1.MMX.\n' "$app"
fi
