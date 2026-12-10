#!/usr/bin/env bash
# Install the curated OpenCode skills for this repo.
#
#   bash scripts/opencode-skills.sh          # install/update
#   bash scripts/opencode-skills.sh --check  # preflight; exit 1 if incomplete
#
# Repos are shallow, sparse clones pinned in scripts/opencode-skills.json.
# Everything lands in .opencode/skills-vendor/ (gitignored), so a fresh clone
# needs one run before OpenCode sees the skills.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MANIFEST="$ROOT/scripts/opencode-skills.json"
VENDOR="$ROOT/.opencode/skills-vendor"
REPOS="$VENDOR/repos"
LINKS="$VENDOR/skills"
MODE=install

case "${1:-}" in
  "" | install) ;;
  --check) MODE=check ;;
  -h | --help)
    sed -n '2,8p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
    exit 0
    ;;
  *)
    echo "opencode-skills: unknown option: $1 (use --check or --help)" >&2
    exit 2
    ;;
esac

die() {
  printf 'opencode-skills: %s\n' "$*" >&2
  exit 1
}

command -v git >/dev/null 2>&1 || die "git is required"
command -v python3 >/dev/null 2>&1 || die "python3 is required"
[ -f "$MANIFEST" ] || die "missing manifest: $MANIFEST"

mapfile -t PLAN < <(python3 - "$MANIFEST" <<'PY'
import json
import sys

with open(sys.argv[1], encoding="utf-8") as f:
    manifest = json.load(f)
for repo in manifest["repos"]:
    print("\t".join([repo["name"], repo["url"], repo["rev"], " ".join(repo["paths"])]))
PY
)

skill_id() {
  local path="${1%/}"
  if [ "$path" = "." ]; then
    echo "$2"
  else
    echo "${path##*/}"
  fi
}

install_repo() {
  local name="$1" url="$2" rev="$3" paths="$4" dir="$REPOS/$1"

  if [ -d "$dir/.git" ] && [ "$(git -C "$dir" rev-parse HEAD 2>/dev/null || true)" = "$rev" ]; then
    return 0
  fi

  rm -rf "$dir"
  mkdir -p "$dir"
  git -C "$dir" init -q
  git -C "$dir" remote add origin "$url"
  git -C "$dir" fetch -q --depth 1 --filter=blob:none origin "$rev"

  if [ "$paths" = "." ]; then
    git -C "$dir" checkout -q FETCH_HEAD
  else
    git -C "$dir" sparse-checkout init --cone
    # shellcheck disable=SC2086 # paths are space-separated in the manifest
    git -C "$dir" sparse-checkout set $paths
    git -C "$dir" checkout -q FETCH_HEAD
  fi
}

check_repo() {
  local name="$1" rev="$2" paths="$3" dir="$REPOS/$1"
  local path id link status=0

  [ -d "$dir/.git" ] || {
    echo "missing repo: $name"
    return 1
  }
  [ "$(git -C "$dir" rev-parse HEAD 2>/dev/null || true)" = "$rev" ] || {
    echo "wrong revision: $name"
    return 1
  }

  for path in $paths; do
    [ -f "$dir/$path/SKILL.md" ] || {
      echo "missing skill: $name/$path"
      status=1
    }
    id="$(skill_id "$path" "$name")"
    link="$LINKS/$id"
    [ -f "$link/SKILL.md" ] || {
      echo "missing installed skill: $id"
      status=1
    }
  done
  return "$status"
}

if [ "$MODE" = check ]; then
  missing=0
  grep -q 'skills-vendor/skills' "$ROOT/.opencode/opencode.json" 2>/dev/null || {
    echo "missing skills source in .opencode/opencode.json"
    missing=1
  }
  for line in "${PLAN[@]}"; do
    IFS=$'\t' read -r name _url rev paths <<<"$line"
    check_repo "$name" "$rev" "$paths" || missing=1
  done
  if [ "$missing" = 1 ]; then
    echo "run from the repo root: bash scripts/opencode-skills.sh" >&2
    exit 1
  fi
  echo "opencode-skills: ${#PLAN[@]} repos OK"
  exit 0
fi

mkdir -p "$REPOS"
rm -rf "$LINKS"
mkdir -p "$LINKS"

for line in "${PLAN[@]}"; do
  IFS=$'\t' read -r name url rev paths <<<"$line"
  install_repo "$name" "$url" "$rev" "$paths"

  for path in $paths; do
    id="$(skill_id "$path" "$name")"
    target="$REPOS/$name/$path"
    [ "$path" = "." ] && target="$REPOS/$name"
    rm -rf "${LINKS:?}/${id:?}"
    mkdir -p "$LINKS/$id"
    cp -a "$target/." "$LINKS/$id/"
    rm -rf "${LINKS:?}/${id:?}/.git"
    [ -f "$LINKS/$id/SKILL.md" ] || die "installed skill has no SKILL.md: $id"
  done
done

echo "opencode-skills: ${#PLAN[@]} repos, $(find "$LINKS" -mindepth 1 -maxdepth 1 -type d | wc -l) skills installed in .opencode/skills-vendor"
