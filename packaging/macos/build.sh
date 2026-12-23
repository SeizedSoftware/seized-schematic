#!/bin/sh
# Builds the macOS disk image from built programs (ADR-0226): the application bundle, signed,
# and notarized when the credentials are there.
#
#   packaging/macos/build.sh <version> <folder with the built programs> <output folder>
#
# APPLE_SIGNING_IDENTITY   "Developer ID Application: …", its certificate in the keychain.
#                          Without it the bundle gets an ad-hoc signature, which runs on Apple
#                          silicon but which Gatekeeper refuses until the user allows it.
# APPLE_API_KEY, APPLE_API_KEY_ID, APPLE_API_ISSUER
#                          The App Store Connect key file, its id and issuer, for notarizing.
set -eu
cd "$(dirname "$0")/../.."
version=$1
mkdir -p "$3"
bin=$(cd "$2" && pwd) out=$(cd "$3" && pwd)
: "${MACOSX_DEPLOYMENT_TARGET:?set it to what the programs were built for}"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

app="$work/image/Seized Schematic.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
packaging/stage.sh "$bin" "$app/Contents/Resources"
# Code belongs in MacOS: a program among the resources breaks the signature.
for program in seized-schematic seized-schematic-cli seized-server; do
    mv "$app/Contents/Resources/$program" "$app/Contents/MacOS/"
done
cp packaging/icons/seized-schematic.icns "$app/Contents/Resources/"
# The bundle's version is numbers only: a pre-release carries its release's.
sed -e "s/@CORE@/${version%%-*}/" -e "s/@MINIMUM@/$MACOSX_DEPLOYMENT_TARGET/" \
    packaging/macos/Info.plist >"$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
ln -s /Applications "$work/image/Applications"

identity=${APPLE_SIGNING_IDENTITY:-}
sign() {
    if [ -n "$identity" ]; then
        codesign --force --options runtime --timestamp --sign "$identity" "$@"
    else
        codesign --force --sign - "$@"
    fi
}
# Inside out: the tools first, then the bundle with its main program.
sign "$app/Contents/MacOS/seized-schematic-cli" "$app/Contents/MacOS/seized-server"
sign "$app"
codesign --verify --deep --strict "$app"

arch=$(uname -m | sed 's/arm64/aarch64/')
image="$out/seized-schematic-$version-macos-$arch.dmg"
hdiutil create -volname "Seized Schematic $version" -srcfolder "$work/image" -format UDZO -ov "$image"
if [ -n "$identity" ]; then sign "$image"; fi
if [ -n "$identity" ] && [ -n "${APPLE_API_KEY:-}" ]; then
    xcrun notarytool submit "$image" --wait \
        --key "$APPLE_API_KEY" --key-id "$APPLE_API_KEY_ID" --issuer "$APPLE_API_ISSUER"
    xcrun stapler staple "$image"
fi
