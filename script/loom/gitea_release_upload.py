#!/usr/bin/env python3
"""Create/update a Gitea release and upload build artifacts as release assets."""

from __future__ import annotations

import argparse
import json
import mimetypes
import os
from pathlib import Path
import ssl
import sys
from urllib import error, parse, request
import uuid


def api_request(
    method: str,
    url: str,
    token: str,
    *,
    data: bytes | None = None,
    content_type: str | None = None,
    context: ssl.SSLContext | None = None,
) -> tuple[int, bytes]:
    headers = {
        "Accept": "application/json",
        "Authorization": f"token {token}",
    }
    if content_type:
        headers["Content-Type"] = content_type

    req = request.Request(url, data=data, headers=headers, method=method)
    try:
        with request.urlopen(req, context=context) as response:
            return response.status, response.read()
    except error.HTTPError as exc:
        body = exc.read()
        return exc.code, body


def request_json(
    method: str,
    url: str,
    token: str,
    *,
    payload: dict[str, object] | None = None,
    ok: set[int] | None = None,
    context: ssl.SSLContext | None = None,
) -> tuple[int, object | None]:
    data = None
    content_type = None
    if payload is not None:
        data = json.dumps(payload).encode("utf-8")
        content_type = "application/json"

    status, body = api_request(
        method, url, token, data=data, content_type=content_type, context=context
    )
    if ok is not None and status not in ok:
        preview = body.decode("utf-8", errors="replace")[:1000]
        raise RuntimeError(f"{method} {url} returned HTTP {status}: {preview}")

    if not body:
        return status, None
    return status, json.loads(body.decode("utf-8"))


def multipart_file(field_name: str, path: Path) -> tuple[bytes, str]:
    boundary = f"----loom-gitea-{uuid.uuid4().hex}"
    mime_type = mimetypes.guess_type(path.name)[0] or "application/octet-stream"
    header = (
        f"--{boundary}\r\n"
        f'Content-Disposition: form-data; name="{field_name}"; filename="{path.name}"\r\n'
        f"Content-Type: {mime_type}\r\n\r\n"
    ).encode("utf-8")
    footer = f"\r\n--{boundary}--\r\n".encode("utf-8")
    return header + path.read_bytes() + footer, f"multipart/form-data; boundary={boundary}"


def release_assets(release: object) -> list[dict[str, object]]:
    if not isinstance(release, dict):
        return []
    assets = release.get("assets")
    if not isinstance(assets, list):
        assets = release.get("attachments")
    if not isinstance(assets, list):
        return []
    return [asset for asset in assets if isinstance(asset, dict)]


def get_or_create_release(
    args: argparse.Namespace, api_base: str, token: str, context: ssl.SSLContext | None
) -> dict[str, object]:
    release_url = f"{api_base}/repos/{args.repo}/releases/tags/{parse.quote(args.tag, safe='')}"
    status, release = request_json("GET", release_url, token, context=context)
    if status == 200 and isinstance(release, dict):
        print(f"Using existing Gitea release {args.tag}.")
        return release
    if status != 404:
        raise RuntimeError(f"GET {release_url} returned HTTP {status}")

    create_url = f"{api_base}/repos/{args.repo}/releases"
    payload = {
        "tag_name": args.tag,
        "target_commitish": args.sha,
        "name": f"Loom {args.tag} ({args.channel})",
        "body": f"Loom {args.tag} {args.channel} build artifacts.",
        "draft": False,
        "prerelease": args.channel != "oss",
    }
    status, created = request_json(
        "POST", create_url, token, payload=payload, ok={201, 409}, context=context
    )
    if status == 409:
        _, release = request_json("GET", release_url, token, ok={200}, context=context)
        if not isinstance(release, dict):
            raise RuntimeError("Gitea release lookup after create conflict was not an object")
        print(f"Using existing Gitea release {args.tag}.")
        return release
    if not isinstance(created, dict):
        raise RuntimeError("Gitea release create response was not an object")
    print(f"Created Gitea release {args.tag}.")
    return created


def upload_asset(
    api_base: str,
    repo: str,
    release_id: object,
    token: str,
    path: Path,
    context: ssl.SSLContext | None,
) -> None:
    upload_url = (
        f"{api_base}/repos/{repo}/releases/{release_id}/assets?"
        f"name={parse.quote(path.name)}"
    )
    body, content_type = multipart_file("attachment", path)
    status, response_body = api_request(
        "POST", upload_url, token, data=body, content_type=content_type, context=context
    )
    if status not in {200, 201}:
        preview = response_body.decode("utf-8", errors="replace")[:1000]
        raise RuntimeError(f"Upload {path} returned HTTP {status}: {preview}")
    print(f"Uploaded {path.name}.")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--server", default=os.environ.get("GITHUB_SERVER_URL"))
    parser.add_argument("--repo", default=os.environ.get("GITHUB_REPOSITORY"))
    parser.add_argument("--token", default=os.environ.get("GITHUB_TOKEN"))
    parser.add_argument("--tag", default=os.environ.get("GIT_RELEASE_TAG"))
    parser.add_argument("--sha", default=os.environ.get("GITHUB_SHA"))
    parser.add_argument("--channel", default=os.environ.get("LOOM_RELEASE_CHANNEL", "oss"))
    parser.add_argument("--artifact-dir", required=True)
    parser.add_argument(
        "--insecure-tls",
        action="store_true",
        default=os.environ.get("LOOM_GITEA_INSECURE_TLS", "").lower() in {"1", "true", "yes"},
        help="Disable TLS certificate verification for internal self-hosted Gitea uploads.",
    )
    args = parser.parse_args()

    missing = [
        name
        for name in ("server", "repo", "token", "tag", "sha")
        if not getattr(args, name)
    ]
    if missing:
        raise RuntimeError(f"Missing required release upload values: {', '.join(missing)}")

    artifact_dir = Path(args.artifact_dir)
    files = sorted(path for path in artifact_dir.rglob("*") if path.is_file())
    if not files:
        raise RuntimeError(f"No files found under artifact directory: {artifact_dir}")
    seen_names: set[str] = set()
    duplicate_names: set[str] = set()
    for path in files:
        if path.name in seen_names:
            duplicate_names.add(path.name)
        seen_names.add(path.name)
    if duplicate_names:
        raise RuntimeError(
            "Release artifact filenames must be unique before upload: "
            + ", ".join(sorted(duplicate_names))
        )

    api_base = args.server.rstrip("/") + "/api/v1"
    context = ssl._create_unverified_context() if args.insecure_tls else None
    release = get_or_create_release(args, api_base, args.token, context)
    release_id = release.get("id")
    if release_id is None:
        raise RuntimeError("Gitea release response did not include an id")

    existing = {
        str(asset.get("name")): asset.get("id")
        for asset in release_assets(release)
        if asset.get("name") and asset.get("id") is not None
    }

    for path in files:
        existing_asset_id = existing.get(path.name)
        if existing_asset_id is not None:
            delete_url = (
                f"{api_base}/repos/{args.repo}/releases/{release_id}/assets/"
                f"{existing_asset_id}"
            )
            status, body = api_request("DELETE", delete_url, args.token, context=context)
            if status not in {204, 404}:
                preview = body.decode("utf-8", errors="replace")[:1000]
                raise RuntimeError(
                    f"Delete existing asset {path.name} returned HTTP {status}: {preview}"
                )
            print(f"Replaced existing asset {path.name}.")
        upload_asset(api_base, args.repo, release_id, args.token, path, context)

    print(f"Published {len(files)} artifact(s) to Gitea release {args.tag}.")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Exception as exc:
        print(f"error: {exc}", file=sys.stderr)
        raise SystemExit(1)
