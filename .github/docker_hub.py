"""Puts README.md on the page of the image on Docker Hub.

Run it with a tag or branch, which the links go to. With --print it only shows the text.
"""

import json
import os
import re
import sys
import urllib.request
from pathlib import Path

REPOSITORY = "timvisee/wobbo"
SHORT = "A todo app for yourself, your household or your team, that you host yourself."
LIMIT = 25_000


def page(ref: str) -> str:
    text = (Path(__file__).parent.parent / "README.md").read_text()
    raw = f"https://raw.githubusercontent.com/{REPOSITORY}/{ref}/"
    blob = f"https://github.com/{REPOSITORY}/blob/{ref}/"
    # It doesn't choose between a light and a dark picture.
    text = re.sub(r"<source [^>]*>|</?picture>", "", text)
    text = re.sub(r'(<img [^>]*src=")(?!https?:)', rf"\g<1>{raw}", text)
    text = re.sub(r"(!\[[^\]]*\]\()(?!https?:)", rf"\g<1>{raw}", text)
    # Links within the page stay as they are.
    text = re.sub(r"((?<!!)\[[^\]]*\]\()(?!https?:|#|mailto:)", rf"\g<1>{blob}", text)
    if len(text.encode()) > LIMIT:
        sys.exit(f"::error::README.md is too long for Docker Hub, which takes {LIMIT} bytes")
    return text


def ask(method: str, path: str, body: dict, token: str | None = None) -> dict:
    headers = {"Content-Type": "application/json"}
    if token:
        headers["Authorization"] = f"Bearer {token}"
    request = urllib.request.Request(
        f"https://hub.docker.com/v2/{path}", json.dumps(body).encode(), headers, method=method
    )
    with urllib.request.urlopen(request, timeout=30) as response:
        return json.load(response)


if __name__ == "__main__":
    text = page(sys.argv[1])
    if "--print" in sys.argv:
        print(text)
        sys.exit()
    account = {"identifier": os.environ["DOCKERHUB_USERNAME"], "secret": os.environ["DOCKERHUB_TOKEN"]}
    token = ask("POST", "auth/token", account)["access_token"]
    ask("PATCH", f"repositories/{REPOSITORY}/", {"description": SHORT, "full_description": text}, token)
