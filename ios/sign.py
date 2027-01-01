#!/usr/bin/env python3
"""Gets what Xcode needs to sign the iOS app for TestFlight, see docs/ios.md.

Xcode can do this itself, but not with a key for an app that shares a group with its widgets: Apple refuses to tell it about groups.

Makes a certificate in the developer account when there is none for APPLE_SIGNING_KEY, and new profiles every time. Needs
APPLE_API_KEY, APPLE_API_KEY_ID, APPLE_API_ISSUER and APPLE_TEAM_ID too. Leaves signing.p12 and options.plist in the given folder.
"""

import base64, json, os, plistlib, subprocess, sys, tempfile, time
import urllib.error, urllib.parse, urllib.request
from pathlib import Path

API = os.environ.get("APPLE_API", "https://api.appstoreconnect.apple.com")
# The one of the system, as macOS can't read what newer ones make.
OPENSSL = "/usr/bin/openssl"
APP = "com.timvisee.wobbo"
GROUP = f"group.{APP}"
PROFILES = Path.home() / "Library/Developer/Xcode/UserData/Provisioning Profiles"


def secret(name: str) -> str:
    return os.environ[name].strip()


def openssl(*args, data: bytes = b"") -> bytes:
    return subprocess.run([OPENSSL, *args], input=data, stdout=subprocess.PIPE, check=True).stdout


def encode(data: bytes) -> str:
    return base64.urlsafe_b64encode(data).rstrip(b"=").decode()


def token(key: Path) -> str:
    """Proves who is asking, for 15 minutes."""
    now = int(time.time())
    head = {"alg": "ES256", "kid": secret("APPLE_API_KEY_ID"), "typ": "JWT"}
    body = {"iss": secret("APPLE_API_ISSUER"), "iat": now, "exp": now + 900, "aud": "appstoreconnect-v1"}
    text = ".".join(encode(json.dumps(part).encode()) for part in (head, body))
    der = openssl("dgst", "-sha256", "-sign", key, data=text.encode())
    # Two numbers, which Apple wants without what's around them.
    at, numbers = 2, b""
    for _ in range(2):
        size = der[at + 1]
        numbers += der[at + 2:at + 2 + size].lstrip(b"\0").rjust(32, b"\0")
        at += 2 + size
    return f"{text}.{encode(numbers)}"


def call(method: str, path: str, data=None):
    request = urllib.request.Request(API + path, method=method, data=data and json.dumps({"data": data}).encode())
    request.add_header("Authorization", f"Bearer {TOKEN}")
    request.add_header("Content-Type", "application/json")
    try:
        with urllib.request.urlopen(request, timeout=60) as response:
            return json.loads(response.read() or b"{}").get("data")
    except urllib.error.HTTPError as error:
        try:
            problems = [problem.get("detail") or problem["title"] for problem in json.loads(error.read())["errors"]]
        except (ValueError, KeyError):
            problems = ["no explanation"]
        sys.exit(f"::error::{method} {path.split('?')[0]} gave {error.code}: {'; '.join(problems)}")


def certificate(key: Path) -> tuple[str, bytes]:
    """The one that belongs to our key."""
    ours = openssl("pkey", "-in", key, "-pubout")
    for item in call("GET", "/v1/certificates?filter[certificateType]=DISTRIBUTION&limit=200"):
        pem = openssl("x509", "-inform", "DER", data=base64.b64decode(item["attributes"]["certificateContent"]))
        valid = subprocess.run([OPENSSL, "x509", "-noout", "-checkend", "86400"], input=pem, stdout=subprocess.DEVNULL).returncode == 0
        if valid and openssl("x509", "-noout", "-pubkey", data=pem) == ours:
            print("Using the certificate that is there")
            return item["id"], pem
    print("Making a certificate, which is valid for a year")
    request = openssl("req", "-new", "-key", key, "-subj", "/CN=Wobbo").decode()
    item = call("POST", "/v1/certificates", {"type": "certificates", "attributes": {"certificateType": "DISTRIBUTION", "csrContent": request}})
    return item["id"], openssl("x509", "-inform", "DER", data=base64.b64decode(item["attributes"]["certificateContent"]))


def profile(bundle: str, certificate_id: str) -> str:
    """Makes the profile of one part of the app again, as it has to know the current certificate and groups."""
    name = f"GitHub {bundle}"
    for item in call("GET", f"/v1/profiles?filter[name]={urllib.parse.quote(name)}&limit=200"):
        if item["attributes"]["name"] == name:
            call("DELETE", f"/v1/profiles/{item['id']}")
    known = call("GET", f"/v1/bundleIds?filter[identifier]={bundle}&limit=200")
    parent = next((item["id"] for item in known if item["attributes"]["identifier"] == bundle), None)
    if not parent:
        sys.exit(f"::error::{bundle} isn't registered with Apple")
    item = call("POST", "/v1/profiles", {
        "type": "profiles", "attributes": {"name": name, "profileType": "IOS_APP_STORE"},
        "relationships": {
            "bundleId": {"data": {"type": "bundleIds", "id": parent}},
            "certificates": {"data": [{"type": "certificates", "id": certificate_id}]},
        },
    })
    data = base64.b64decode(item["attributes"]["profileContent"])
    # It's signed, with a property list inside.
    inside = plistlib.loads(data[data.index(b"<?xml"):data.index(b"</plist>") + 8])
    if GROUP not in inside["Entitlements"].get("com.apple.security.application-groups", []):
        sys.exit(f"::error::{bundle} isn't in {GROUP}. Choose it under App Groups, where the app ID is registered")
    PROFILES.mkdir(parents=True, exist_ok=True)
    (PROFILES / f"{inside['UUID']}.mobileprovision").write_bytes(data)
    return name


def main(folder: Path):
    global TOKEN
    os.umask(0o077)
    with tempfile.TemporaryDirectory() as private:
        api, key, pem = (Path(private, name) for name in ("api.p8", "key.pem", "certificate.pem"))
        api.write_text(secret("APPLE_API_KEY") + "\n")
        key.write_text(secret("APPLE_SIGNING_KEY") + "\n")
        TOKEN = token(api)
        certificate_id, content = certificate(key)
        pem.write_bytes(content)
        openssl("pkcs12", "-export", "-inkey", key, "-in", pem, "-out", folder / "signing.p12", "-passout", "pass:wobbo")
    options = {
        "method": "app-store-connect", "destination": "upload", "teamID": secret("APPLE_TEAM_ID"), "manageAppVersionAndBuildNumber": False,
        "signingStyle": "manual", "signingCertificate": "Apple Distribution",
        "provisioningProfiles": {bundle: profile(bundle, certificate_id) for bundle in (APP, f"{APP}.widgets", f"{APP}.share")},
    }
    (folder / "options.plist").write_bytes(plistlib.dumps(options))
    print("Ready to sign")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
