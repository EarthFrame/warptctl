#!/usr/bin/env bash
# scripts/bump_version.sh - Updates warptctl and warpt-aggregator version across configurations
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(dirname "$SCRIPT_DIR")"

if [ $# -ne 1 ]; then
    echo "Usage: $0 <new-version>"
    echo "Example: $0 0.3.0"
    exit 1
fi

NEW_VERSION="$1"

# Validate semver pattern (X.Y.Z)
if ! [[ "$NEW_VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "Error: Version '$NEW_VERSION' does not conform to semantic versioning (X.Y.Z)"
    exit 1
fi

echo "=== Bumping Warpt Version to $NEW_VERSION ==="

# 1. Root VERSION file
echo "$NEW_VERSION" > "$REPO_ROOT/VERSION"
echo "✓ Updated VERSION"

# 2. warptctl/Cargo.toml
if [ -f "$REPO_ROOT/warptctl/Cargo.toml" ]; then
    sed -i.bak "s/^version = \"[0-9]*\.[0-9]*\.[0-9]*\"/version = \"$NEW_VERSION\"/" "$REPO_ROOT/warptctl/Cargo.toml"
    rm -f "$REPO_ROOT/warptctl/Cargo.toml.bak"
    echo "✓ Updated warptctl/Cargo.toml"
fi

# 3. aggregator/pyproject.toml
if [ -f "$REPO_ROOT/aggregator/pyproject.toml" ]; then
    sed -i.bak "s/^version = \"[0-9]*\.[0-9]*\.[0-9]*\"/version = \"$NEW_VERSION\"/" "$REPO_ROOT/aggregator/pyproject.toml"
    rm -f "$REPO_ROOT/aggregator/pyproject.toml.bak"
    echo "✓ Updated aggregator/pyproject.toml"
fi

# 4. Debian changelog (debian/changelog)
if [ -f "$REPO_ROOT/debian/changelog" ]; then
    DATE_STR=$(date -R 2>/dev/null || date +"%a, %d %b %Y %H:%M:%S +0000")
    CHANGELOG_ENTRY="warptctl (${NEW_VERSION}-1) unstable; urgency=low\n\n  * Release v${NEW_VERSION}.\n\n -- EarthFrame Corporation <support@earthframe.com>  ${DATE_STR}\n"
    printf "%b\n%s" "$CHANGELOG_ENTRY" "$(cat "$REPO_ROOT/debian/changelog")" > "$REPO_ROOT/debian/changelog"
    echo "✓ Prepended v$NEW_VERSION to debian/changelog"
fi

echo ""
echo "Version successfully bumped to $NEW_VERSION across all targets!"
