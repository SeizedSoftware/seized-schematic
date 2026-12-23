#!/bin/sh
# Shows that installed programs work, on Linux and macOS (ADR-0226): the window opens a sample
# project, and the server runs as a service and answers.
#
#   packaging/test/programs.sh <folder with seized-schematic, -cli and seized-server>
#
# Needs a display (Linux: run it under xvfb-run), curl and, for the service, passwordless sudo and
# a running service manager; without one (a container) the service is left out, and says so.
set -eu
bin=$1
# Not in the temporary folder: the service has one of its own, and would not see its data.
work=$(mktemp -d "$HOME/seized-schematic-test.XXXXXX")
trap 'rm -rf "$work"' EXIT
fail() {
    echo "FAILED: $*" >&2
    exit 1
}
# Waits until command $2… succeeds, at most $1 seconds.
within() {
    seconds=$1
    shift
    until "$@"; do
        seconds=$((seconds - 1))
        [ "$seconds" -gt 0 ] || return 1
        sleep 1
    done
}

echo "== Self-check"
"$bin/seized-schematic" --self-check

echo "== The window opens a sample project"
project=$("$bin/seized-schematic-cli" new "$work" Sample)
# While a project is open its user has an entry here.
is_open() { [ -n "$(ls "$work/Sample.sschdata/users" 2>/dev/null)" ]; }
if [ "$(uname)" = Darwin ]; then
    # As Finder does it: the file reaches the program through the system, not its command line.
    open -a "${bin%/Contents/MacOS}" "$project"
    within 90 is_open || fail "the project was not opened"
    pid=$(pgrep -x seized-schematic)
else
    "$bin/seized-schematic" "$project" >"$work/log" 2>&1 &
    pid=$!
    within 90 is_open || { cat "$work/log"; fail "the project was not opened"; }
fi
# The first frames are drawn after the project is open.
sleep 5
kill -0 "$pid" || fail "the program ended by itself"
if [ -n "${SCREENSHOT:-}" ]; then
    if [ "$(uname)" = Darwin ]; then screencapture -x "$SCREENSHOT" || true; else import -window root "$SCREENSHOT"; fi
fi
kill "$pid"

echo "== The server runs as a service"
if [ "$(uname)" = Linux ] && [ ! -d /run/systemd/system ]; then
    echo "SKIPPED: no systemd here"
    exit 0
fi
"$bin/seized-server" init --data "$work/data" --org Sample --admin admin@example.com >/dev/null
sudo "$bin/seized-server" service install --name seized-server-test --data "$work/data" --addr 127.0.0.1:8659
answers() { curl -fsS -o /dev/null http://127.0.0.1:8659/viewer 2>/dev/null; }
within 30 answers || {
    if [ "$(uname)" = Linux ]; then sudo journalctl --no-pager -n 30 -u seized-server-test; else cat "$work/data/service.log"; fi
    fail "the service does not answer"
}
sudo "$bin/seized-server" service uninstall --name seized-server-test
if answers; then fail "the service still answers"; fi
echo "== OK"
