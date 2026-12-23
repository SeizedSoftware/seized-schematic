#!/usr/bin/env bash
# Audits the dependencies against deny.toml (ADR-0312): tools/audit.sh [check...], by default
# all of advisories, bans, licenses and sources.
set -euo pipefail
cd "$(dirname "$0")/.."
version=0.22.3
if [ "$(cargo deny --version 2>/dev/null)" != "cargo-deny $version" ]; then
    cargo install --locked cargo-deny --version "$version"
fi
cargo deny check "$@"
