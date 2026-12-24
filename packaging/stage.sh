#!/bin/sh
# Copies what every package holds into one folder: the three programs, the sample startup file,
# the compatibility table, the schema of the configurator's forms and the licences (ADR-0226).
#
#   packaging/stage.sh <folder with the built programs> <target folder> [.exe]
set -eu
cd "$(dirname "$0")/.."
bin=$1 to=$2 exe=${3:-}

mkdir -p "$to"
for program in seized-schematic seized-schematic-cli seized-server; do
    cp "$bin/$program$exe" "$to/"
done
# Crash reports name functions (docs/release.md): from the programs' own symbol tables, on Windows
# from these files, which are found beside the programs under the names the linker gave them.
if [ -n "$exe" ]; then
    cp "$bin/seized_schematic.pdb" "$bin/seized_schematic_cli.pdb" "$bin/seized_server.pdb" "$to/"
fi
cp crates/seized-schematic/seized-schematic.ini.sample "$to/"
cp crates/seized-core/defs/compatibility.toml CHANGELOG.md "$to/"
# For other XML editors (ECU-001).
cp crates/seized-io/schemas/formui.xsd "$to/"
# Written by `cargo about` (docs/release.md); a package without the notices is not made.
cp target/packaging/THIRD-PARTY-LICENSES.html "$to/"
cp crates/seized-schematic/icons/LICENSE-tabler.txt "$to/LICENSE-icons-tabler.txt"
# There is no licence file until the owner has chosen one; publishing needs it (release.yml).
if [ -f LICENSE ]; then cp LICENSE "$to/"; fi
