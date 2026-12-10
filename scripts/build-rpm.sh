#!/usr/bin/env bash
# Build an RPM that installs the tested AppImage plus its launcher and metadata.
# Usage: scripts/build-rpm.sh [x86_64|aarch64|all]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST="$ROOT/dist"
BUILD="$ROOT/build"
LOCK="$ROOT/upstream.lock"
SPEC="$ROOT/packaging/rpm/proton-drive.spec"
die() { printf 'build-rpm: %s\n' "$*" >&2; exit 1; }
lock_get() { awk -F= -v key="$1" '$1 == key { sub(/^[^=]*=/, ""); print; exit }' "$LOCK"; }

command -v rpmbuild >/dev/null 2>&1 || die "rpmbuild not found (install rpm-build or rpm)"
command -v rpm >/dev/null 2>&1 || die "rpm not found"

VERSION="$(lock_get VERSION)"
GUI_VERSION="$(sed -n 's/^pub const GUI_VERSION: &str = "\(.*\)";$/\1/p' "$ROOT/gui/src/main.rs" | head -1)"
[ -n "$VERSION" ] && [ -n "$GUI_VERSION" ] || die "missing VERSION or GUI_VERSION"
[ -f "$SPEC" ] || die "missing spec: $SPEC"

# RPM packaging runs on the target architecture; cross-building an RPM needs a
# native rpmbuild for that arch. CI's x86_64 runner produces the x86_64 RPM.
HOST_ARCH="$(uname -m)"
case "$HOST_ARCH" in
    x86_64|amd64) HOST_ARCH="x86_64" ;;
    aarch64|arm64) HOST_ARCH="aarch64" ;;
    *) die "unsupported RPM host architecture: $HOST_ARCH" ;;
esac
TARGETS=("$HOST_ARCH")
if [ $# -gt 0 ]; then
    case "$1" in
        all) ;;
        x86_64|amd64) [ "$HOST_ARCH" = "x86_64" ] || die "build the x86_64 RPM on an x86_64 host" ;;
        aarch64|arm64) [ "$HOST_ARCH" = "aarch64" ] || die "build the aarch64 RPM on an aarch64 host" ;;
        *) die "unknown target: $1 (use x86_64, aarch64 or all)" ;;
    esac
fi

epoch="${SOURCE_DATE_EPOCH:-$(git -C "$ROOT" log -1 --format=%ct 2>/dev/null || date +%s)}"
changelog_date="$(LC_ALL=C date -u -d "@${epoch}" +"%a %b %d %Y")"

for arch in "${TARGETS[@]}"; do
    app="$DIST/ProtonDrive-CLI-${VERSION}-GUI-${GUI_VERSION}-${arch}.AppImage"
    [ -f "$app" ] || die "missing $app - run ./build.sh ${arch} first"

    work="$(mktemp -d /tmp/proton-rpm.XXXXXX)"
    trap 'rm -rf "$work"' EXIT
    top="$work/proton-drive-${GUI_VERSION}"
    mkdir -p "$top/usr/bin" "$top/usr/lib/proton-drive" \
        "$top/usr/share/applications" "$top/usr/share/metainfo" \
        "$top/usr/share/icons/hicolor/256x256/apps" \
        "$top/usr/share/icons/hicolor/512x512/apps" \
        "$top/usr/share/licenses/proton-drive" \
        "$work/BUILD" "$work/BUILDROOT" "$work/RPMS" "$work/SOURCES" "$work/SPECS" "$work/SRPMS"

    install -m 0755 "$app" "$top/usr/lib/proton-drive/ProtonDrive.AppImage"

    cat > "$top/usr/bin/proton-drive" <<'WRAPPER'
#!/bin/sh
exec /usr/lib/proton-drive/ProtonDrive.AppImage "$@"
WRAPPER
    chmod 0755 "$top/usr/bin/proton-drive"

    # Metadata and icons come from the same AppDir the AppImage was built from,
    # so the package can never describe a different GUI version.
    desktop="$BUILD/ProtonDrive-CLI.AppDir/usr/share/applications/io.github.zhafribs.protondrivecli.desktop"
    metainfo="$BUILD/ProtonDrive-CLI.AppDir/usr/share/metainfo/io.github.zhafribs.protondrivecli.appdata.xml"
    [ -f "$desktop" ] || die "missing generated desktop file - run ./build.sh first"
    [ -f "$metainfo" ] || die "missing generated metainfo - run ./build.sh first"
    install -m 0644 "$desktop" "$top/usr/share/applications/"
    install -m 0644 "$metainfo" "$top/usr/share/metainfo/"
    install -m 0644 "$BUILD/icon-256.png" "$top/usr/share/icons/hicolor/256x256/apps/proton-drive.png"
    install -m 0644 "$BUILD/icon-512.png" "$top/usr/share/icons/hicolor/512x512/apps/proton-drive.png"
    install -m 0644 "$ROOT/LICENSE" "$top/usr/share/licenses/proton-drive/LICENSE"
    install -m 0644 "$ROOT/NOTICE" "$top/usr/share/licenses/proton-drive/NOTICE"

    sed -e "s/@GUI_VERSION@/${GUI_VERSION}/g" \
        -e "s/@CLI_VERSION@/${VERSION}/g" \
        -e "s/@ARCH@/${arch}/g" \
        -e "s/@CHANGELOG_DATE@/${changelog_date}/g" \
        "$SPEC" > "$work/SPECS/proton-drive.spec"

    SOURCE_DATE_EPOCH="$epoch" rpmbuild -bb --target "${arch}" \
        --define "_topdir $work" \
        --define "_stagedir $top" \
        --define "_builddir $work/BUILD" \
        --define "_buildrootdir $work/BUILDROOT" \
        --define "_rpmdir $work/RPMS" \
        --define "_sourcedir $work/SOURCES" \
        --define "_specdir $work/SPECS" \
        --define "_srcrpmdir $work/SRPMS" \
        --define "use_source_date_epoch_as_buildtime 1" \
        --define "clamp_mtime_to_source_date_epoch 1" \
        "$work/SPECS/proton-drive.spec" >/dev/null

    built="$work/RPMS/${arch}/proton-drive-${GUI_VERSION}-1.${arch}.rpm"
    [ -f "$built" ] || die "rpmbuild produced no package for ${arch}"
    out="$DIST/proton-drive-${GUI_VERSION}-1.${arch}.rpm"
    install -m 0644 "$built" "$out"

    rpm -qip "$out" | grep -q '^License *: *AGPL-3.0-or-later' \
        || die "RPM metadata is missing the AGPL licence"
    rpm -qlp "$out" | grep -qx '/usr/lib/proton-drive/ProtonDrive.AppImage' \
        || die "RPM does not contain the AppImage payload"

    echo "built $out ($(du -h "$out" | cut -f1))"
    rm -rf "$work"
    trap - EXIT
done
