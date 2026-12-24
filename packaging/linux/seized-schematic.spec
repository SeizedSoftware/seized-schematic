# The tree is built and staged by build.sh; this only packs it.
%global debug_package %{nil}
%global __os_install_post %{nil}
# The build host's glibc requirement is found by rpm; build ids of stripped programs are not
# registered, so that two versions can be unpacked side by side.
%global _build_id_links none

Name:           seized-schematic
Version:        %{product_version}
Release:        1
Summary:        %{product_summary}
License:        See /opt/seized-schematic
URL:            https://seizedsoftware.com/p/seized-schematic
BuildArch:      x86_64
# Loaded at run time, so rpm does not see them in the programs.
Requires:       (libxkbcommon.so.0()(64bit) and libxkbcommon-x11.so.0()(64bit))
Requires:       libwayland-client.so.0()(64bit)
Requires:       (libX11.so.6()(64bit) and libXcursor.so.1()(64bit) and libXi.so.6()(64bit))
Requires:       (libGL.so.1()(64bit) or libvulkan.so.1()(64bit))
# The certificates servers are checked against are those of the system.
Requires:       ca-certificates
Recommends:     mesa-vulkan-drivers xdg-desktop-portal xdg-utils fontconfig

%description
Seized Schematic, its command-line tool and its server. Runs offline, without
activation.

%install
cp -a %{tree}/. %{buildroot}/

%files
/opt/seized-schematic
/usr/bin/seized-schematic
/usr/bin/seized-schematic-cli
/usr/bin/seized-server
/usr/share/applications/seized-schematic.desktop
/usr/share/mime/packages/seized-schematic.xml
/usr/share/icons/hicolor/*/apps/seized-schematic.*
