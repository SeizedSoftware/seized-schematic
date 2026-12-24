#!/bin/sh
# Builds the Linux packages from built programs: a .deb, a .rpm and a .tar.gz (ADR-0226).
#
#   packaging/linux/build.sh <version> <folder with the built programs> <output folder>
#
# Needs dpkg-deb, dpkg-shlibdeps and rpmbuild.
set -eu
cd "$(dirname "$0")/../.."
version=$1
mkdir -p "$3"
bin=$(realpath "$2") out=$(realpath "$3")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
umask 022

# A pre-release sorts before its release in both package formats when written with a tilde.
package_version=$(echo "$version" | tr - '~')
summary="Electrical CAD: schematics, panel layouts, wire harnesses and reports"

# The archive: one folder that runs from anywhere, several versions side by side.
folder=seized-schematic-$version-linux-x86_64
packaging/stage.sh "$bin" "$work/$folder"
tar -C "$work" --owner=0 --group=0 -czf "$out/$folder.tar.gz" "$folder"

# The installed tree: everything in one folder, links to the programs on the PATH.
root=$work/root
packaging/stage.sh "$bin" "$root/opt/seized-schematic"
mkdir -p "$root/usr/bin" "$root/usr/share/applications" "$root/usr/share/mime/packages"
for program in seized-schematic seized-schematic-cli seized-server; do
    ln -s "/opt/seized-schematic/$program" "$root/usr/bin/$program"
done
cp packaging/linux/seized-schematic.desktop "$root/usr/share/applications/"
cp packaging/linux/seized-schematic.xml "$root/usr/share/mime/packages/"
for size in 16 32 48 64 128 256 512; do
    icons=$root/usr/share/icons/hicolor/${size}x$size/apps
    mkdir -p "$icons"
    cp "packaging/icons/$size.png" "$icons/seized-schematic.png"
done
mkdir -p "$root/usr/share/icons/hicolor/scalable/apps"
cp packaging/icons/seized-schematic.svg "$root/usr/share/icons/hicolor/scalable/apps/"

# The libraries the programs are linked with, from the symbols they use. The window system,
# graphics driver and file dialogs are loaded at run time, which no tool can see: named here.
mkdir -p "$work/shlib/debian"
printf 'Source: seized-schematic\nPackage: seized-schematic\nArchitecture: amd64\n' >"$work/shlib/debian/control"
depends=$(cd "$work/shlib" && dpkg-shlibdeps -O "$bin/seized-schematic" "$bin/seized-schematic-cli" \
    "$bin/seized-server" | sed -n 's/^shlibs:Depends=//p')
mkdir -p "$root/DEBIAN"
cat >"$root/DEBIAN/control" <<CONTROL
Package: seized-schematic
Version: $package_version
Architecture: amd64
Maintainer: Seized Software (https://seizedsoftware.com)
Homepage: https://seizedsoftware.com/p/seized-schematic
Section: electronics
Priority: optional
Installed-Size: $(du -sk --exclude=DEBIAN "$root" | cut -f1)
Depends: $depends, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libx11-6, libxcursor1, libxi6, libgl1 | libvulkan1, ca-certificates
Recommends: mesa-vulkan-drivers | vulkan-icd, xdg-desktop-portal, xdg-utils, fontconfig
Suggests: libwebkit2gtk-4.1-0
Description: $summary
 Seized Schematic, its command-line tool and its server. Runs offline, without
 activation.
CONTROL
dpkg-deb --root-owner-group -Zxz --build "$root" "$out/seized-schematic_${package_version}_amd64.deb"
rm -r "$root/DEBIAN"

rpmbuild -bb --quiet \
    --define "_topdir $work/rpm" --define "_rpmdir $out" --define "tree $root" \
    --define "product_version $package_version" --define "product_summary $summary" \
    --define "_rpmfilename seized-schematic-$package_version-1.x86_64.rpm" \
    packaging/linux/seized-schematic.spec
