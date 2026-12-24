#!/usr/bin/env python3
"""Signs in to seized-server with an account of a real OpenID Connect provider (T14.30,
ADR-0302): Keycloak with the realm of openid-realm.json, at --issuer.

    openid.py --server target/debug/seized-server --issuer http://localhost:8080/realms/seized
"""

import argparse
import contextlib
import html
import http.cookiejar
import json
import pathlib
import re
import sqlite3
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request

ADDRESS = "127.0.0.1:8650"
API = f"http://{ADDRESS}/api/v1"
SECRET = "only-for-tests"


class Browser:
    """What a browser does here: it keeps cookies, follows redirects and sends forms."""

    def __init__(self):
        # As browsers do, secure cookies are also sent to this computer itself.
        policy = http.cookiejar.DefaultCookiePolicy(secure_protocols=("http", "https"))
        jar = http.cookiejar.CookieJar(policy)
        # Nothing here leaves the computer, whatever proxy is configured.
        self.opener = urllib.request.build_opener(
            urllib.request.ProxyHandler({}), urllib.request.HTTPCookieProcessor(jar)
        )

    def api(self, method, path, body=None):
        request = urllib.request.Request(API + path, method=method)
        request.add_header("seized-page", "1")
        if body is not None:
            request.add_header("Content-Type", "application/json")
            request.data = json.dumps(body).encode()
        with self.opener.open(request, timeout=30) as answer:
            text = answer.read()
        return json.loads(text) if text else None

    def at_provider(self, purpose, password=SECRET):
        """Goes to the provider for `purpose` and signs in there: the address it ends at."""
        url = self.api("POST", "/identity/external", {"provider": "own", "purpose": purpose})["url"]
        with self.opener.open(url, timeout=30) as answer:
            page = answer.read().decode()
        form = re.search(r'<form[^>]*action="([^"]+)"', page)
        assert form, f"{purpose}: the provider shows no form to sign in: {page[:2000]}"
        fields = {"username": "ada", "password": password}
        data = urllib.parse.urlencode(fields).encode()
        with self.opener.open(html.unescape(form[1]), data, timeout=30) as answer:
            return answer.geturl()


def check(data):
    ada = Browser()
    end = ada.at_provider("SignIn", "wrong")
    assert "/realms/" in end, f"a wrong password leads to {end}"
    end = ada.at_provider("SignIn")
    assert end == f"http://{ADDRESS}/account/#home", f"signing in ends at {end}"
    me = ada.api("GET", "/identity")
    assert me["identity"]["email"] == "ada@example.com", me
    assert me["identity"]["external"][0]["provider"] == "own", me
    print("signed in as", me["identity"]["name"])

    # As if she had signed in long ago. The provider remembers her, but a proof (CLD-010)
    # makes it ask again.
    with contextlib.closing(sqlite3.connect(data / "server.db")) as db, db:
        db.execute("UPDATE sessions SET proved = 0")
    assert not ada.api("GET", "/identity")["proved"]
    end = ada.at_provider("Prove")
    assert "error" not in end, f"the proof ends at {end}"
    assert ada.api("GET", "/identity")["proved"], "the proof does not count"
    print("proved, by a sign-in the provider dates")

    # Another browser gets nothing with the way back of this one.
    url = ada.api("POST", "/identity/external", {"provider": "own", "purpose": "SignIn"})["url"]
    state = urllib.parse.parse_qs(urllib.parse.urlparse(url).query)["state"][0]
    eve = Browser()
    query = urllib.parse.urlencode({"state": state, "code": "x"})
    with eve.opener.open(f"{API}/identity/external/callback?{query}", timeout=30) as answer:
        assert "#error=" in answer.geturl(), answer.geturl()
    try:
        eve.api("GET", "/identity")
        raise AssertionError("another browser is signed in")
    except urllib.error.HTTPError as e:
        assert e.code == 401, e
    print("another browser is refused")


def wait_for(url, seconds):
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    end = time.monotonic() + seconds
    while True:
        try:
            return opener.open(url, timeout=5).read()
        except OSError:
            if time.monotonic() > end:
                raise
            time.sleep(1)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--server", required=True, help="the seized-server program")
    p.add_argument("--issuer", required=True)
    a = p.parse_args()
    wait_for(a.issuer + "/.well-known/openid-configuration", 120)
    with tempfile.TemporaryDirectory() as folder:
        data = pathlib.Path(folder) / "data"
        secret = pathlib.Path(folder) / "secret"
        secret.write_text(SECRET)

        def run(*args):
            subprocess.run([a.server, *args], check=True, stdout=subprocess.DEVNULL)

        run("init", "--data", data, "--org", "Plant", "--admin", "ada@example.com")
        run("provider", "--data", data, "--key", "own", "--kind", "openid", "--name", "Own",
            "--issuer", a.issuer, "--client", "seized-server", "--secret-file", secret)
        server = subprocess.Popen(
            [a.server, "serve", "--data", data, "--addr", ADDRESS, "--url", f"http://{ADDRESS}"],
            stdout=subprocess.DEVNULL,
        )
        try:
            wait_for(API + "/identity/entrance", 20)
            check(data)
        finally:
            server.terminate()
            server.wait()
    print("OpenID Connect works with", a.issuer)


if __name__ == "__main__":
    sys.exit(main())
