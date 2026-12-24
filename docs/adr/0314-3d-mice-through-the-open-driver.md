# ADR-0314: 3D mice through the open driver

**Status:** accepted (2026-12-24) · **Spec:** HLIB-047, HLIB-040, HPRJ-024, HDOC-064 (T14.23) · **Builds on:**
ADR-0169 (scopes of keys), ADR-0223 (waking the window)

## Context

A 3D mouse is a knob pushed and turned in six directions, with buttons. The maker's driver is reached through a
development kit under a licence of its own, which an AGPL program cannot carry. The project spacenavd is a free driver
for the same devices on Linux, BSD and macOS. It hands its reports to every program that connects to its socket.

## Decision

* **The socket is read directly**, without the driver's C library: a report is eight numbers of 32 bits, in the
  protocol the driver speaks to every program that asks for nothing else. A thread reads it and wakes the window. A
  driver that is not running is looked for again every five seconds.
* **Windows is left out.** spacenavd does not run there, and nothing else open does.
* **The knob moves the object, not the camera**, along and about the axes of the screen; the horizon tilts with it. The
  scene is shown without perspective, so pulling the knob zooms.
* **The view under the mouse pointer follows, or the last one that was**, in every window: the 3D views, pages and
  drawings, and the harness library's part windows. The other hand may have the pointer on a command meanwhile. Pages
  move and zoom and do not turn.
* **The centre is the middle of the selected objects**, or of all when none is selected. While the knob turns the view
  a black dot marks it, drawn over the scene.
* **A button is a shortcut**, `Button0`, `Button1` and so on as the driver counts them. So every command that can have
  a shortcut can have a button, and scopes, conflicts, the list of shortcuts and its export hold for buttons as well.
  Unlike a key a button also works while a field is typed in, since it types nothing.
* **Sensitivity and swapped axes belong to the driver**, which has settings for them.
* What the device does while another program is worked in is ignored: the driver tells every program.

## Alternatives considered

* **The maker's development kit**: its licence, and one more library to ship on each system.
* **Reading the device itself** (USB HID): works on Windows too, but needs each model's report format, and on Linux
  rights the user does not have by default. It takes the device from the driver other programs use.

## Consequences

The protocol was taken from the driver's source and is tested against a socket that speaks it. No device was at hand,
so the speeds at full deflection are chosen, not tried.
