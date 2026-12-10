#!/usr/bin/env bash
#
# release-notes.sh - Render release-notes.md.tmpl for the current build.
#
# Usage: ./scripts/release-notes.sh [version]   (defaults to upstream.lock)
#
# Must run AFTER ./build.sh: the notes embed the SHA-256 of the artifacts that
# were actually built, so readers can verify what they download.
#
set -euo pipefail

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TEMPLATE="$ROOT/release-notes.md.tmpl"
LOCK="$ROOT/upstream.lock"
DIST="$ROOT/dist"

lock_get() { awk -F= -v key="$1" '$1 == key { sub(/^[^=]*=/, ""); print; exit }' "$LOCK"; }

VERSION="${1:-$(lock_get VERSION)}"
[ -n "$VERSION" ] || { echo "error: no version given and none in upstream.lock" >&2; exit 1; }

# The GUI version travels in the tag and in every asset name.
GUI_VERSION="$(sed -n 's/^pub const GUI_VERSION: &str = "\(.*\)";$/\1/p' "$ROOT/gui/src/main.rs" | head -1)"
[ -n "$GUI_VERSION" ] || { echo "error: GUI_VERSION not found in gui/src/main.rs" >&2; exit 1; }
[ -f "$ROOT/CHANGELOG.md" ] || { echo "error: CHANGELOG.md missing" >&2; exit 1; }

RELEASE_DATE="$(lock_get RELEASE_DATE)"
PAGE_URL="$(lock_get PAGE_URL)"
SHA512_X64="$(lock_get SHA512_LINUX_X64)"

X86="$DIST/ProtonDrive-CLI-${VERSION}-GUI-${GUI_VERSION}-x86_64.AppImage"
ARM="$DIST/ProtonDrive-CLI-${VERSION}-GUI-${GUI_VERSION}-aarch64.AppImage"
DEB_AMD64="$DIST/proton-drive_${VERSION}+gui${GUI_VERSION}_amd64.deb"
DEB_ARM64="$DIST/proton-drive_${VERSION}+gui${GUI_VERSION}_arm64.deb"
FLATPAK="$DIST/proton-drive_${VERSION}+gui${GUI_VERSION}_x86_64.flatpak"
ARCH_PKG="$DIST/proton-drive-${VERSION}+gui${GUI_VERSION}-1-x86_64.pkg.tar.zst"
RPM_X86="$DIST/proton-drive-${GUI_VERSION}-1.x86_64.rpm"
for artifact in "$X86" "$ARM" "$DEB_AMD64" "$DEB_ARM64" "$RPM_X86" "$FLATPAK" "$ARCH_PKG" "$DIST/SHA256SUMS"; do
    [ -f "$artifact" ] || { echo "error: missing $(basename "$artifact") - run the build scripts first" >&2; exit 1; }
done

# Sanity: SHA256SUMS must describe exactly the artifacts we are about to announce.
( cd "$DIST" && sha256sum -c --ignore-missing SHA256SUMS >/dev/null ) \
    || { echo "error: dist/SHA256SUMS does not match the built artifacts" >&2; exit 1; }

REPO="$(git -C "$ROOT" remote get-url origin 2>/dev/null \
    | sed -E 's#^(git@github.com:|https://github.com/)##; s#\.git$##')"
REPO="${REPO:-zhafribs/Proton-Drive-Linux-Cli}"

sha256() { sha256sum "$1" | cut -d' ' -f1; }

# Only THIS release's changelog section goes into the notes. Sections look
# like "## <version> — <date>", so everything from the matching header up to
# the next one is this release; older releases stay in CHANGELOG.md, not
# pasted into every new release (notes used to grow longer every time).
# A GUI version without an entry (e.g. an emergency rebuild) gets a stub.
CHANGELOG_SECTION="$TMP/changelog-section.md"
awk -v ver="$GUI_VERSION" '
    $1 == "##" && $2 == ver { on = 1; next }
    on && $1 == "##"        { on = 0 }
    on                      { print }
' "$ROOT/CHANGELOG.md" > "$CHANGELOG_SECTION"
[ -s "$CHANGELOG_SECTION" ] \
    || { echo "error: CHANGELOG.md has no content for GUI ${GUI_VERSION}" >&2; exit 1; }
grep -qE '^[[:space:]]*-[[:space:]]+' "$CHANGELOG_SECTION" \
    || { echo "error: CHANGELOG.md section for GUI ${GUI_VERSION} has no bullets" >&2; exit 1; }
# drop the blank line under the header and any trailing blanks, so the
# section sits flush in the notes
sed -i -e '/./,$!d' -e :a -e '/^\n*$/{$d;N;ba' -e '}' "$CHANGELOG_SECTION"

OTHER_ROWS="$TMP/other-rows.md"
{
    printf '| `%s` | ARM64 AppImage | `%s` |\n' "$(basename "$ARM")" "$(sha256 "$ARM")"
    printf '| `%s` | Debian/Ubuntu amd64 | `%s` |\n' "$(basename "$DEB_AMD64")" "$(sha256 "$DEB_AMD64")"
    printf '| `%s` | Debian/Ubuntu arm64 | `%s` |\n' "$(basename "$DEB_ARM64")" "$(sha256 "$DEB_ARM64")"
    printf '| `%s` | Fedora/openSUSE x86_64 | `%s` |\n' "$(basename "$RPM_X86")" "$(sha256 "$RPM_X86")"
    printf '| `%s` | Flatpak x86_64 | `%s` |\n' "$(basename "$FLATPAK")" "$(sha256 "$FLATPAK")"
    printf '| `%s` | Arch Linux x86_64 | `%s` |\n' "$(basename "$ARCH_PKG")" "$(sha256 "$ARCH_PKG")"
} > "$OTHER_ROWS"

RENDERED="$TMP/rendered.md"
sed \
    -e "s|{{VERSION}}|${VERSION}|g" \
    -e "s|{{RELEASE_DATE}}|${RELEASE_DATE}|g" \
    -e "s|{{BUILD_DATE}}|$(date -u +%Y-%m-%d)|g" \
    -e "s|{{REPO}}|${REPO}|g" \
    -e "s|{{SHA256_X86_64}}|$(sha256 "$X86")|g" \
    -e "s|{{SHA512_LINUX_X64}}|${SHA512_X64}|g" \
    -e "s|{{X86_FILE}}|$(basename "$X86")|g" \
    -e "s|{{DEB_AMD64_FILE}}|$(basename "$DEB_AMD64")|g" \
    -e "s|{{RPM_X86_FILE}}|$(basename "$RPM_X86")|g" \
    -e "s|{{FLATPAK_FILE}}|$(basename "$FLATPAK")|g" \
    -e "s|{{ARCH_FILE}}|$(basename "$ARCH_PKG")|g" \
    -e "/{{OTHER_ARCH}}/r $OTHER_ROWS" \
    -e "/{{OTHER_ARCH}}/d" \
    -e "s|{{TAG}}|v${VERSION}-gui${GUI_VERSION}|g" \
    -e "s|{{GUI_VERSION}}|${GUI_VERSION}|g" \
    -e "s|{{PAGE_URL}}|${PAGE_URL}|g" \
    -e "/{{CHANGELOG}}/r $CHANGELOG_SECTION" \
    -e "/{{CHANGELOG}}/d" \
    "$TEMPLATE" > "$RENDERED"

# Fail loudly if a placeholder survived - a typo must not reach a release.
if grep -q '{{[A-Z_]*}}' "$RENDERED"; then
    echo "error: unresolved placeholder(s) in release notes:" >&2
    grep -o '{{[A-Z_]*}}' "$RENDERED" | sort -u >&2
    exit 1
fi

cat "$RENDERED"
