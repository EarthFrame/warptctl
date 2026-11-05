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

# 4. aggregator/aggregator/__init__.py
if [ -f "$REPO_ROOT/aggregator/aggregator/__init__.py" ]; then
    sed -i.bak "s/__version__ = \"[0-9]*\.[0-9]*\.[0-9]*\"/__version__ = \"$NEW_VERSION\"/" "$REPO_ROOT/aggregator/aggregator/__init__.py"
    rm -f "$REPO_ROOT/aggregator/aggregator/__init__.py.bak"
    echo "✓ Updated aggregator/aggregator/__init__.py"
fi

# 5. Homebrew formula tarball URLs
for formula in "$REPO_ROOT/deploy/homebrew/"*.rb; do
    if [ -f "$formula" ]; then
        sed -i.bak "s|/tags/v[0-9]*\.[0-9]*\.[0-9]*\.tar\.gz|/tags/v${NEW_VERSION}.tar.gz|" "$formula"
        rm -f "${formula}.bak"
        echo "✓ Updated $(basename "$formula")"
    fi
done

# 6. Debian changelog (debian/changelog)
if [ -f "$REPO_ROOT/debian/changelog" ]; then
    DATE_STR=$(date -R 2>/dev/null || date +"%a, %d %b %Y %H:%M:%S +0000")
    CHANGELOG_ENTRY="warptctl (${NEW_VERSION}-1) unstable; urgency=low\n\n  * Release v${NEW_VERSION}.\n\n -- EarthFrame Corporation <support@earthframe.com>  ${DATE_STR}\n"
    printf "%b\n%s" "$CHANGELOG_ENTRY" "$(cat "$REPO_ROOT/debian/changelog")" > "$REPO_ROOT/debian/changelog"
    echo "✓ Prepended v$NEW_VERSION to debian/changelog"
fi

# 7. README.md Debian package examples
if [ -f "$REPO_ROOT/README.md" ]; then
    sed -i.bak "s/warptctl_[0-9]*\.[0-9]*\.[0-9]*-1_/warptctl_${NEW_VERSION}-1_/g" "$REPO_ROOT/README.md"
    sed -i.bak "s/warpt-aggregator_[0-9]*\.[0-9]*\.[0-9]*-1_/warpt-aggregator_${NEW_VERSION}-1_/g" "$REPO_ROOT/README.md"
    rm -f "$REPO_ROOT/README.md.bak"
    echo "✓ Updated README.md deb package names"
fi

echo ""
echo "Version successfully bumped to $NEW_VERSION across all targets!"
