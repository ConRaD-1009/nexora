"""Privileged Debian updater. Never let dpkg open a web-writable path."""

import json
import os
import re
import stat
import subprocess
import tempfile
import time
from pathlib import Path

PACKAGE = "nexora-workbench"
UNIT = PACKAGE + ".service"
KEYRING = "/etc/nexora-upgrade/trustedkeys.gpg"
STATE = Path("/var/lib/nexora-upgrade")
OPEN_DIR = os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC
VERSION = re.compile(r"(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)(?:-(?:0|[1-9][0-9]*))?", re.ASCII)


class Rejected(Exception):
    pass


def run(*args, **kwargs):
    return subprocess.run(args, check=False, stdin=subprocess.DEVNULL, **kwargs)


def installed_version():
    report = run(
        "/usr/bin/dpkg-query", "-W", "-f=${db:Status-Status}\n${Version}", PACKAGE,
        stdout=subprocess.PIPE, text=True
    )
    fields = report.stdout.splitlines()
    if report.returncode != 0 or len(fields) != 2 or fields[0] != "installed":
        return None
    return fields[1]


def copy_regular(inbox, name, dest, maximum):
    with os.fdopen(
        os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK | os.O_CLOEXEC, dir_fd=inbox),
        "rb"
    ) as source:
        info = os.fstat(source.fileno())
        if not stat.S_ISREG(info.st_mode) or not 0 < info.st_size <= maximum:
            raise Rejected("invalid input file")
        with open(dest, "xb") as output:
            # The service user may modify the original. Limit the actual bytes,
            # then verify and install the same copy in this root-owned directory.
            remaining = maximum + 1
            while remaining:
                block = source.read(min(remaining, 1024 * 1024))
                if not block:
                    return
                output.write(block)
                remaining -= len(block)
            raise Rejected("input file too large")


def publish(outcome, version):
    fd, file = tempfile.mkstemp(dir=STATE, prefix=".result-")
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as output:
            json.dump(dict(outcome=outcome, version=version, finished_at=int(time.time())), output)
            output.flush()
            os.fchmod(output.fileno(), 0o644)
            os.fsync(output.fileno())
        os.replace(file, STATE / "result.json")
    finally:
        if os.path.exists(file):
            os.unlink(file)


def install(inbox, directory):
    deb = directory / "package.deb"
    signature = directory / "package.sig"
    copy_regular(inbox, "package.deb", deb, 128 * 1024 * 1024)
    copy_regular(inbox, "package.sig", signature, 4096)
    parent = os.stat(Path(KEYRING).parent, follow_symlinks=False)
    info = os.stat(KEYRING, follow_symlinks=False)
    if (not stat.S_ISDIR(parent.st_mode) or parent.st_uid != 0 or parent.st_mode & 0o022
            or not stat.S_ISREG(info.st_mode) or info.st_uid != 0 or info.st_mode & 0o022):
        raise Rejected("keyring must be controlled by root")
    if run("/usr/bin/sqv", "--keyring", KEYRING, "--signature-file",
           str(signature), str(deb)).returncode:
        raise Rejected("signature verification failed")

    details = run("/usr/bin/dpkg-deb", "-f", str(deb), "Package", "Version", "Architecture",
                  stdout=subprocess.PIPE, text=True)
    fields = dict(line.split(": ", 1) for line in details.stdout.splitlines() if ": " in line)
    version = fields.get("Version", "")
    current = installed_version()
    if (details.returncode or fields.get("Package") != PACKAGE or fields.get("Architecture") != "amd64"
            or len(version) > 64 or not VERSION.fullmatch(version) or not current
            or run("/usr/bin/dpkg", "--compare-versions", version, "gt", current).returncode):
        raise Rejected("invalid package or not a newer version")

    active = run("/usr/bin/systemctl", "is-active", "--quiet", UNIT).returncode == 0
    completed = run(
        "/usr/bin/dpkg", "--force-confdef", "--force-confold", "--refuse-downgrade",
        "--skip-same-version", "-i", str(deb),
        env={**os.environ, "DEBIAN_FRONTEND": "noninteractive"}
    )
    if completed.returncode or installed_version() != version:
        if active and installed_version() == current:
            run("/usr/bin/systemctl", "start", UNIT)
        return "install_failed", version
    if active and run("/usr/bin/systemctl", "start", UNIT).returncode:
        return "restart_failed", version
    return "installed", version


def main():
    root = os.open("/var/lib/" + PACKAGE, OPEN_DIR)
    try:
        inbox = os.open("upgrade-inbox", OPEN_DIR, dir_fd=root)
    finally:
        os.close(root)
    result, version = "rejected", None
    try:
        with tempfile.TemporaryDirectory(dir=STATE, prefix=".package-") as directory:
            result, version = install(inbox, Path(directory))
    except (OSError, ValueError, Rejected) as error:
        print("Nexora updater refused the request:", error, flush=True)
    finally:
        try:
            publish(result, version)
        finally:
            for name in ("package.deb", "package.sig", "request"):
                try:
                    os.unlink(name, dir_fd=inbox)
                except FileNotFoundError:
                    pass
            os.close(inbox)


if __name__ == "__main__":
    main()
