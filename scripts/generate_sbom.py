#!/usr/bin/env python3
"""
scripts/generate_sbom.py

Generates machine-readable Software Bill of Materials (SBOM) in:
- SPDX 2.3 JSON (ISO/IEC 5962:2021)
- CycloneDX 1.5 JSON (OWASP)

Extracts direct and transitive dependencies from:
- Cargo.lock (Rust: warptctl, tray/src-tauri)
- aggregator/pyproject.toml (Python: fleet aggregator)
- client/pyproject.toml (Python: client library)
- tray/package-lock.json (TypeScript: desktop frontend)

Uses Python 3.11+ standard library only (tomllib, json, uuid, datetime, hashlib, pathlib).
Zero external tool/pip dependencies required.
"""

from __future__ import annotations

import argparse
import datetime
import json
import re
import sys
import uuid
from pathlib import Path
from typing import Any, Dict, List

try:
    import tomllib
except ModuleNotFoundError:
    try:
        import tomli as tomllib
    except ModuleNotFoundError:
        tomllib = None


def parse_cargo_lock(lock_path: Path) -> List[Dict[str, Any]]:
    if not lock_path.exists():
        return []

    if tomllib is not None:
        with open(lock_path, "rb") as f:
            data = tomllib.load(f)
        packages = []
        for pkg in data.get("package", []):
            name = pkg.get("name")
            version = pkg.get("version")
            checksum = pkg.get("checksum")
            source = pkg.get("source", "")
            packages.append({
                "name": name,
                "version": version,
                "purl": f"pkg:cargo/{name}@{version}",
                "ecosystem": "cargo",
                "checksum": checksum,
                "is_root": not source,
            })
        return packages

    # Fallback line-by-line parser when tomllib is not available (Python < 3.11)
    packages = []
    current_pkg: Dict[str, Any] = {}
    with open(lock_path, "r", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if line == "[[package]]":
                if current_pkg.get("name") and current_pkg.get("version"):
                    packages.append(current_pkg)
                current_pkg = {"ecosystem": "cargo", "checksum": None, "is_root": True}
            elif "=" in line and current_pkg:
                key, val = line.split("=", 1)
                key = key.strip()
                val = val.strip().strip('"')
                if key == "name":
                    current_pkg["name"] = val
                elif key == "version":
                    current_pkg["version"] = val
                elif key == "checksum":
                    current_pkg["checksum"] = val
                elif key == "source":
                    current_pkg["is_root"] = not val
        if current_pkg.get("name") and current_pkg.get("version"):
            packages.append(current_pkg)

    for pkg in packages:
        pkg["purl"] = f"pkg:cargo/{pkg['name']}@{pkg['version']}"
    return packages


def parse_pyproject_dependencies(pyproject_path: Path, ecosystem_label: str) -> List[Dict[str, Any]]:
    if not pyproject_path.exists():
        return []

    deps: List[str] = []
    if tomllib is not None:
        with open(pyproject_path, "rb") as f:
            data = tomllib.load(f)
        project = data.get("project", {})
        deps = project.get("dependencies", [])
    else:
        # Fallback parser for dependencies list in pyproject.toml
        in_deps = False
        with open(pyproject_path, "r", encoding="utf-8") as f:
            for line in f:
                line = line.strip()
                if line.startswith("dependencies = ["):
                    in_deps = True
                    continue
                if in_deps:
                    if line.startswith("]"):
                        break
                    dep_str = line.strip(',"\' ')
                    if dep_str:
                        deps.append(dep_str)

    packages = []
    for dep in deps:
        # e.g. "fastapi>=0.115.0", "pydantic>=2.0"
        m = re.match(r"^([a-zA-Z0-9_\-\.]+)(.*)$", dep.strip())
        if m:
            name = m.group(1).lower()
            spec = m.group(2).strip() or "latest"
            clean_ver = re.sub(r"[^0-9\.]", "", spec) or "0.0.0"
            packages.append({
                "name": name,
                "version": clean_ver,
                "purl": f"pkg:pypi/{name}@{clean_ver}",
                "ecosystem": "pypi",
                "checksum": None,
                "is_root": False,
            })
    return packages


def parse_npm_lock(lock_path: Path) -> List[Dict[str, Any]]:
    if not lock_path.exists():
        return []
    try:
        with open(lock_path, "r", encoding="utf-8") as f:
            data = json.load(f)
    except Exception:
        return []

    packages = []
    packages_map = data.get("packages", {})
    for path, info in packages_map.items():
        if not path or path == "":
            continue
        name = path.replace("node_modules/", "")
        version = info.get("version", "0.0.0")
        integrity = info.get("integrity")
        packages.append({
            "name": name,
            "version": version,
            "purl": f"pkg:npm/{name}@{version}",
            "ecosystem": "npm",
            "checksum": integrity,
            "is_root": False,
        })
    return packages


def generate_spdx_json(
    document_name: str,
    version: str,
    packages: List[Dict[str, Any]],
) -> Dict[str, Any]:
    doc_uuid = str(uuid.uuid4())
    now_iso = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

    spdx_packages = []
    relationships = []
    root_spdx_id = "SPDXRef-Package-Root"

    # Root package
    spdx_packages.append({
        "SPDXID": root_spdx_id,
        "name": document_name,
        "versionInfo": version,
        "downloadLocation": "https://github.com/EarthFrame/warpt-daemon",
        "filesAnalyzed": False,
        "licenseConcluded": "MIT",
        "licenseDeclared": "MIT",
        "supplier": "Organization: EarthFrame Corporation",
    })
    relationships.append({
        "spdxElementId": "SPDXRef-DOCUMENT",
        "relatedSpdxElement": root_spdx_id,
        "relationshipType": "DESCRIBES",
    })

    for idx, pkg in enumerate(packages):
        safe_name = re.sub(r"[^a-zA-Z0-9_\-\.]", "-", pkg["name"])
        spdx_id = f"SPDXRef-Package-{pkg['ecosystem']}-{safe_name}-{idx}"
        entry: Dict[str, Any] = {
            "SPDXID": spdx_id,
            "name": pkg["name"],
            "versionInfo": pkg["version"],
            "downloadLocation": "NOASSERTION",
            "filesAnalyzed": False,
            "licenseConcluded": "NOASSERTION",
            "licenseDeclared": "NOASSERTION",
            "externalRefs": [
                {
                    "referenceCategory": "PACKAGE-MANAGER",
                    "referenceType": "purl",
                    "referenceLocator": pkg["purl"],
                }
            ],
        }
        if pkg.get("checksum") and pkg["ecosystem"] == "cargo":
            entry["checksums"] = [
                {
                    "algorithm": "SHA256",
                    "checksumValue": pkg["checksum"],
                }
            ]
        spdx_packages.append(entry)
        relationships.append({
            "spdxElementId": root_spdx_id,
            "relatedSpdxElement": spdx_id,
            "relationshipType": "DEPENDS_ON",
        })

    return {
        "spdxVersion": "SPDX-2.3",
        "dataLicense": "CC0-1.0",
        "SPDXID": "SPDXRef-DOCUMENT",
        "name": f"{document_name}-SBOM",
        "documentNamespace": f"https://github.com/EarthFrame/warpt-daemon/spdx/{document_name}-{doc_uuid}",
        "creationInfo": {
            "created": now_iso,
            "creators": [
                f"Tool: warpt-sbom-generator-{version}",
                "Organization: EarthFrame Corporation",
            ],
        },
        "packages": spdx_packages,
        "relationships": relationships,
    }


def generate_cyclonedx_json(
    document_name: str,
    version: str,
    packages: List[Dict[str, Any]],
) -> Dict[str, Any]:
    now_iso = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    bom_uuid = str(uuid.uuid4())

    components = []
    for pkg in packages:
        comp: Dict[str, Any] = {
            "type": "library",
            "name": pkg["name"],
            "version": pkg["version"],
            "purl": pkg["purl"],
        }
        if pkg.get("checksum") and pkg["ecosystem"] == "cargo":
            comp["hashes"] = [
                {
                    "alg": "SHA-256",
                    "content": pkg["checksum"],
                }
            ]
        components.append(comp)

    return {
        "bomFormat": "CycloneDX",
        "specVersion": "1.5",
        "serialNumber": f"urn:uuid:{bom_uuid}",
        "version": 1,
        "metadata": {
            "timestamp": now_iso,
            "tools": [
                {
                    "vendor": "EarthFrame Corporation",
                    "name": "warpt-sbom-generator",
                    "version": version,
                }
            ],
            "component": {
                "type": "application",
                "name": document_name,
                "version": version,
                "licenses": [{"license": {"id": "MIT"}}],
            },
        },
        "components": components,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Generate SPDX 2.3 and CycloneDX 1.5 SBOM files")
    parser.add_argument("--repo-root", default=str(Path(__file__).resolve().parent.parent), help="Repository root path")
    parser.add_argument("--out-dir", default="dist", help="Output directory for SBOM files")
    parser.add_argument("--version", default=None, help="Software release version (defaults to VERSION file)")
    args = parser.parse_args()

    root = Path(args.repo_root)
    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)

    version = args.version
    if not version:
        version_file = root / "VERSION"
        version = version_file.read_text(encoding="utf-8").strip() if version_file.is_file() else "0.2.0"

    cargo_lock = root / "Cargo.lock"
    agg_pyproject = root / "aggregator" / "pyproject.toml"
    client_pyproject = root / "client" / "pyproject.toml"
    npm_lock = root / "tray" / "package-lock.json"

    # 1. Rust dependencies (for warptctl)
    rust_pkgs = parse_cargo_lock(cargo_lock)
    # Exclude root workspace members
    rust_third_party = [p for p in rust_pkgs if not p.get("is_root")]

    # 2. All repository dependencies
    all_pkgs = list(rust_third_party)
    all_pkgs.extend(parse_pyproject_dependencies(agg_pyproject, "aggregator"))
    all_pkgs.extend(parse_pyproject_dependencies(client_pyproject, "client"))
    all_pkgs.extend(parse_npm_lock(npm_lock))

    # De-duplicate by purl
    seen_purls = set()
    deduped_all = []
    for p in all_pkgs:
        if p["purl"] not in seen_purls:
            seen_purls.add(p["purl"])
            deduped_all.append(p)

    # Generate Node Binary SBOMs (warptctl)
    warptctl_spdx = generate_spdx_json("warptctl", version, rust_third_party)
    warptctl_cdx = generate_cyclonedx_json("warptctl", version, rust_third_party)

    with open(out_dir / "warptctl.spdx.json", "w", encoding="utf-8") as f:
        json.dump(warptctl_spdx, f, indent=2)

    with open(out_dir / "warptctl.cdx.json", "w", encoding="utf-8") as f:
        json.dump(warptctl_cdx, f, indent=2)

    # Generate Full Repository SBOMs (warpt-full)
    full_spdx = generate_spdx_json("warpt-full", version, deduped_all)
    full_cdx = generate_cyclonedx_json("warpt-full", version, deduped_all)

    with open(out_dir / "warpt-full.spdx.json", "w", encoding="utf-8") as f:
        json.dump(full_spdx, f, indent=2)

    with open(out_dir / "warpt-full.cdx.json", "w", encoding="utf-8") as f:
        json.dump(full_cdx, f, indent=2)

    print(f"SBOM generation successful ({len(rust_third_party)} Rust crates, {len(deduped_all)} total components):")
    print(f"  - {out_dir / 'warptctl.cdx.json'} (CycloneDX 1.5 JSON)")
    print(f"  - {out_dir / 'warptctl.spdx.json'} (SPDX 2.3 JSON)")
    print(f"  - {out_dir / 'warpt-full.cdx.json'} (CycloneDX 1.5 JSON - Full Repository)")
    print(f"  - {out_dir / 'warpt-full.spdx.json'} (SPDX 2.3 JSON - Full Repository)")


if __name__ == "__main__":
    main()
