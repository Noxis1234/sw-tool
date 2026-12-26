#!/usr/bin/env python3
# Adds the certificate of the Summoners War Exporter to the Proton environment
# (Wine prefix) of Summoners War, so that the game trusts the exporter.
# It is written to the user certificate store "Root" (user.reg).

import base64
import glob
import hashlib
import os
import re
import shutil
import sys
import time

HOME = os.path.expanduser("~")
CERT = os.path.join(HOME, ".config", "Summoners War Exporter", "swcerts", "certs", "ca.pem")
STEAM_DIRS = [
    os.path.join(HOME, ".local", "share", "Steam"),
    os.path.join(HOME, ".steam", "steam"),
    os.path.join(HOME, ".var", "app", "com.valvesoftware.Steam", ".local", "share", "Steam"),
]


def fail(message):
    print("ERROR: " + message)
    sys.exit(1)


def load_certificate():
    if not os.path.isfile(CERT):
        fail("Certificate not found: " + CERT + "\nStart the proxy in the exporter once, then try again.")
    with open(CERT, "r", encoding="ascii") as f:
        pem = f.read()
    m = re.search(r"-----BEGIN CERTIFICATE-----(.+?)-----END CERTIFICATE-----", pem, re.S)
    if not m:
        fail("ca.pem does not contain a certificate.")
    return base64.b64decode("".join(m.group(1).split()))


def steam_libraries():
    libraries = set()
    for steam in STEAM_DIRS:
        if not os.path.isdir(steam):
            continue
        libraries.add(os.path.realpath(steam))
        vdf = os.path.join(steam, "steamapps", "libraryfolders.vdf")
        if os.path.isfile(vdf):
            with open(vdf, "r", encoding="utf-8", errors="replace") as f:
                for wine_path in re.findall(r'"path"\s+"([^"]+)"', f.read()):
                    libraries.add(os.path.realpath(wine_path.replace("\\\\", "\\")))
    return sorted(libraries)


def find_prefix():
    for library in steam_libraries():
        for manifest in glob.glob(os.path.join(library, "steamapps", "appmanifest_*.acf")):
            with open(manifest, "r", encoding="utf-8", errors="replace") as f:
                content = f.read()
            name = re.search(r'"name"\s+"([^"]+)"', content)
            appid = re.search(r'"appid"\s+"(\d+)"', content)
            if name and appid and "summoners war" in name.group(1).lower():
                prefix = os.path.join(library, "steamapps", "compatdata", appid.group(1), "pfx")
                print("Game found: %s (AppID %s)" % (name.group(1), appid.group(1)))
                if not os.path.isfile(os.path.join(prefix, "user.reg")):
                    fail("Proton folder is missing: %s\nPlease start the game once and close it again." % prefix)
                return prefix
    fail("Summoners War was not found in any Steam library.")


def wine_running(prefix):
    # Only a wineserver that belongs to exactly this prefix counts (not Bottles, for example)
    target = os.path.realpath(prefix)
    for proc in glob.glob("/proc/[0-9]*"):
        try:
            with open(os.path.join(proc, "comm"), "r") as f:
                if not f.read().strip().startswith("wineserver"):
                    continue
            with open(os.path.join(proc, "environ"), "rb") as f:
                environment = f.read().split(b"\0")
        except OSError:
            continue
        for entry in environment:
            if entry.startswith(b"WINEPREFIX="):
                wine_path = entry[len(b"WINEPREFIX="):].decode("utf-8", "replace")
                if os.path.realpath(wine_path) == target:
                    return True
    return False


def main():
    der = load_certificate()
    sha1 = hashlib.sha1(der).hexdigest().upper()
    prefix = find_prefix()
    user_reg = os.path.join(prefix, "user.reg")

    if wine_running(prefix):
        fail("Proton is still running. Please close Summoners War completely, wait 10 seconds and try again.")

    backup = user_reg + ".swex-backup"
    if not os.path.exists(backup):
        shutil.copy2(user_reg, backup)
        print("Backup created: " + backup)

    with open(user_reg, "r", encoding="utf-8", errors="surrogateescape") as f:
        content = f.read()

    # Remove an existing entry for the same certificate
    key = "[Software\\\\Microsoft\\\\SystemCertificates\\\\Root\\\\Certificates\\\\%s]" % sha1
    content = re.sub(r"\n" + re.escape(key) + r".*?(?=\n\[|\Z)", "", content, flags=re.S)

    # Serialized certificate: property 32 (CERT_CERT_PROP_ID), 1, length, DER data
    blob = (32).to_bytes(4, "little") + (1).to_bytes(4, "little") + len(der).to_bytes(4, "little") + der
    hex_values = ",".join("%02x" % b for b in blob)

    entry = "\n%s %d\n\"Blob\"=hex:%s\n" % (key, int(time.time()), hex_values)
    with open(user_reg, "w", encoding="utf-8", errors="surrogateescape") as f:
        f.write(content.rstrip("\n") + "\n" + entry)

    print("Certificate added (SHA1 %s)." % sha1)
    print("Done. Now start the proxy in Steam Mode, then start the game.")


if __name__ == "__main__":
    main()
