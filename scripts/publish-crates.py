#!/usr/bin/env python3
"""Publish the workspace's crates to crates.io, one by one, and resumably.

Run by `.github/workflows/crates.yml` on a tag, after
`scripts/vendor-crates.py`. Crates go in dependency order; a crate whose
version is already on crates.io is skipped, so a run that stopped (a rate
limit, a network error) is finished by running it again. crates.io limits
how many *new* crates an account publishes in a short time; when it answers
"try again after <time>", the script waits until then and goes on.

    scripts/publish-crates.py [--dry-run]

The token: crates.io's trusted publishing in GitHub Actions (the job has
`id-token: write`, and each crate trusts `crates.yml` in the environment
`crates`). The script exchanges the job's OIDC token for a crates.io token,
which lives about 30 minutes, so it asks for a fresh one when the one it
holds is 20 minutes old (before each crate, after each rate-limit wait) and
revokes each one it no longer needs, the last at the end. Outside Actions,
CARGO_REGISTRY_TOKEN in the environment is used instead (not needed for
--dry-run).
"""

import datetime
import email.utils
import json
import os
import re
import subprocess
import sys
import time
import urllib.request

AGENT = "qedra-publish (https://github.com/Alter-Ego-Eng/qedra)"
SKIP = {"qedra-bench"}
TOKENS = "https://crates.io/api/v1/trusted_publishing/tokens"
# crates.io's trusted-publishing tokens live about 30 minutes.
RENEW_AFTER = 20 * 60


def request(url, method="GET", headers=None, body=None):
    data = None if body is None else json.dumps(body).encode()
    h = {"User-Agent": AGENT, **(headers or {})}
    if data is not None:
        h["Content-Type"] = "application/json"
    req = urllib.request.Request(url, data=data, headers=h, method=method)
    with urllib.request.urlopen(req, timeout=30) as r:
        text = r.read().decode()
        return json.loads(text) if text else None


class Token:
    """The crates.io token: renewed through trusted publishing before it
    expires, or CARGO_REGISTRY_TOKEN when that is given."""

    def __init__(self):
        self.fixed = os.environ.get("CARGO_REGISTRY_TOKEN") or None
        self.value, self.since = None, 0.0

    def trusted(self):
        return self.fixed is None and "ACTIONS_ID_TOKEN_REQUEST_URL" in os.environ

    def current(self):
        if self.fixed is not None or not self.trusted():
            return self.fixed
        if self.value is None or time.monotonic() - self.since > RENEW_AFTER:
            old = self.value
            jwt = request(
                os.environ["ACTIONS_ID_TOKEN_REQUEST_URL"] + "&audience=crates.io",
                headers={"Authorization": "bearer " + os.environ["ACTIONS_ID_TOKEN_REQUEST_TOKEN"]},
            )["value"]
            self.value = request(TOKENS, method="POST", body={"jwt": jwt})["token"]
            # Masked in the job's log from here on.
            print(f"::add-mask::{self.value}", flush=True)
            self.since = time.monotonic()
            print("crates.io token: a fresh one from trusted publishing", flush=True)
            if old is not None:
                self.revoke(old)
        return self.value

    def revoke(self, value):
        try:
            request(TOKENS, method="DELETE", headers={"Authorization": "Bearer " + value})
        except urllib.error.HTTPError as e:
            # An expired token is no risk; anything else is reported.
            print(f"crates.io token: not revoked ({e.code})", flush=True)

    def close(self):
        if self.value is not None:
            self.revoke(self.value)
            self.value = None


def metadata():
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    return json.loads(out)["packages"]


def order(packages):
    """The packages to publish, each after the workspace packages it needs
    (dev-dependencies excluded: cargo leaves them out of the package)."""
    # `publish = false` in a manifest is an empty list of registries here.
    mine = {p["name"]: p for p in packages if p["name"] not in SKIP and p["publish"] != []}
    done, out = set(), []

    def visit(name, path=()):
        if name in done:
            return
        if name in path:
            sys.exit(f"a cycle of dependencies through {name}")
        for d in mine[name]["dependencies"]:
            if d["name"] in mine and d.get("kind") != "dev":
                visit(d["name"], path + (name,))
        done.add(name)
        out.append(mine[name])

    for name in sorted(mine):
        visit(name)
    return out


def published(name, version):
    req = urllib.request.Request(
        f"https://crates.io/api/v1/crates/{name}/{version}",
        headers={"User-Agent": AGENT},
    )
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            return r.status == 200
    except urllib.error.HTTPError as e:
        if e.code == 404:
            return False
        raise


def wait_until(text):
    """The time in crates.io's "try again after <time>", if any."""
    m = re.search(r"try again after ([^.]+GMT)", text)
    if not m:
        return None
    return email.utils.parsedate_to_datetime(m.group(1))


def main():
    dry = "--dry-run" in sys.argv[1:]
    token = Token()
    if not dry and token.fixed is None and not token.trusted():
        sys.exit("no token: run in GitHub Actions with id-token: write, or set CARGO_REGISTRY_TOKEN")
    try:
        publish_all(dry, token)
    finally:
        token.close()


def publish_all(dry, token):
    for p in order(metadata()):
        name, version = p["name"], p["version"]
        if published(name, version):
            print(f"{name} {version}: already on crates.io", flush=True)
            continue
        while True:
            cmd = ["cargo", "publish", "-p", name, "--locked", "--allow-dirty", "--no-verify"]
            if dry:
                cmd.append("--dry-run")
            print(f"{name} {version}: publishing", flush=True)
            env = dict(os.environ)
            if not dry:
                env["CARGO_REGISTRY_TOKEN"] = token.current()
            r = subprocess.run(cmd, capture_output=True, text=True, env=env)
            if not dry:
                sys.stderr.write(r.stderr)
            if r.returncode == 0:
                break
            if dry and "no matching package named" in r.stderr:
                # A dry run publishes nothing, so a crate that needs one
                # it would have published cannot be packaged yet.
                print(f"{name}: would follow its dependencies", flush=True)
                break
            until = wait_until(r.stderr)
            if until is None:
                sys.exit(f"{name}: cargo publish failed")
            now = datetime.datetime.now(datetime.timezone.utc)
            pause = max(0, (until - now).total_seconds()) + 10
            print(f"{name}: rate limited, waiting {int(pause)} s", flush=True)
            time.sleep(pause)
    print("every crate is on crates.io")


if __name__ == "__main__":
    main()
