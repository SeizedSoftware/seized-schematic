# Servers, virtual machines and remote sessions

Where Seized Schematic runs besides a workstation of one's own (SYS-010), and what is known about each.
"Tested" names what was run; "expected" was not run and says why it should work.

| Environment | State | Notes |
|---|---|---|
| Windows Server 2025 with Desktop Experience | Tested: the whole test suite, every night `main` changed, on a virtual machine | (1) (2) |
| Windows Server 2022 with Desktop Experience | Expected: the same Windows interfaces | (2) |
| Windows Server 2016 and 2019 | Hosting `seized-server` and project folders only; expected | (2) |
| Windows Server Core | Not supported: it has no desktop | |
| Linux virtual machine without a graphics card | Tested: the program on a virtual X screen, drawn by Mesa's software driver | (3) |
| Windows Remote Desktop | Expected, not tested | (3) (4) |
| Published desktops and applications (Citrix and the like) | Expected, not tested; no release of theirs is listed yet | (3) (4) |
| Virtual machines in a public cloud | Tested as in the first row (Microsoft Azure) | (3) |
| X11 over SSH | Not supported: the window needs a graphics driver on the side that draws | |

1. GitHub's hosted runner `windows-latest`. It runs the tests, not the window: drawing on a server is not covered.
2. Not the Core variant, for the program itself. `seized-server` needs no desktop.
3. Without a graphics card the processor draws. 3D layout spaces and the harness workspace are expected to get slow with
   their size; that was not measured. More processor cores help, and so does a virtual machine with a graphics card. If no usable driver is
   found, the program says so in a message and ends.
4. Taking a seat along (SYS-025) is not offered in a remote session, because the seat would stay on a computer the user
   leaves. The seat server itself and its client component are not supported on such farms.

The program asks Windows whether the session is a remote one. On Linux it goes by what SSH, xrdp, NX, X2Go and Chrome
Remote Desktop leave in the environment. VNC and macOS screen sharing show the local screen and cannot be told apart
from it. Crash reports name the answer.

Performance and functions may differ from a workstation because of the environment, mostly because of the machine's size
and the connection between it and the user. Both can usually be made up for by a larger virtual machine or a better
connection.
