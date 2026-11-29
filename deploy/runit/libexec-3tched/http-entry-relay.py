#!/usr/bin/env python3
"""Plain-HTTP browser entry for 10.0.0.2:8080.

Handoff order (hackathon / kiroween, owner 2026-11-29): the container's Axum
UI door is the only Axum service browsers use. Every request goes to the door:

  browser  --HTTP-->  10.0.0.2:8080  (this process)
                 `--> HTTPS 10.0.0.2:8090  (door tunnel, CA-verified)
                        |-- /compliance*  --> door compliance handler (+ Cozo API)
                        `-- everything else --> container UI door Axum app
                                                (the one 127.0.0.1:8443 serves)

op-web (127.0.0.1:8081) is retired as a browser serving path; it stays
installed for its other host functions but nothing here routes to it.

This is NOT the SNI push path (OP_BROWSER_INGRESS_LISTEN / ReceiveBrowser /
container 127.0.0.1:8443), which reaches the same container app over TLS. Do
not bind 0.0.0.0. If browser-ingress already owns 10.0.0.2:8080, move that
listen to the WARP VIP (e.g. 100.96.0.5:8080).

Env:
  LISTEN_HOST     default 10.0.0.2
  LISTEN_PORT     default 8080
  DOOR_HOST       default 10.0.0.2
  DOOR_PORT       default 8090
  DOOR_CA_FILE    default /run/opdbus/ct/3tchedChatbot/door.crt
"""
from __future__ import annotations

import asyncio
import os
import ssl
import sys

LISTEN_HOST = os.environ.get("LISTEN_HOST", "10.0.0.2").strip()
LISTEN_PORT = int(os.environ.get("LISTEN_PORT", "8080"))
DOOR_HOST = os.environ.get("DOOR_HOST", "10.0.0.2").strip()
DOOR_PORT = int(os.environ.get("DOOR_PORT", "8090"))
DOOR_CA_FILE = os.environ.get(
    "DOOR_CA_FILE", "/run/opdbus/ct/3tchedChatbot/door.crt"
).strip()

MAX_HEADER_BYTES = 64 * 1024


def _refuse_wildcard(host: str) -> None:
    if host in ("0.0.0.0", "::", "[::]", "*"):
        print(f"http-entry-relay: refusing wildcard listen {host!r}", file=sys.stderr)
        raise SystemExit(78)


async def _read_headers(reader: asyncio.StreamReader) -> bytes:
    buf = bytearray()
    while b"\r\n\r\n" not in buf:
        chunk = await reader.read(4096)
        if not chunk:
            break
        buf.extend(chunk)
        if len(buf) > MAX_HEADER_BYTES:
            raise ValueError("HTTP headers too large")
    return bytes(buf)


def _request_target(header_block: bytes) -> str:
    first = header_block.split(b"\r\n", 1)[0]
    parts = first.split(b" ")
    if len(parts) < 2:
        return "/"
    return parts[1].decode("latin-1", errors="replace")


def _content_length(header_block: bytes) -> int | None:
    for line in header_block.split(b"\r\n")[1:]:
        if not line:
            break
        name, sep, value = line.partition(b":")
        if sep and name.strip().lower() == b"content-length":
            try:
                return int(value.strip())
            except ValueError:
                return None
    return None


def _is_chunked(header_block: bytes) -> bool:
    for line in header_block.split(b"\r\n")[1:]:
        if not line:
            break
        name, sep, value = line.partition(b":")
        if sep and name.strip().lower() == b"transfer-encoding":
            return b"chunked" in value.lower()
    return False


def _rewrite_host(header_block: bytes, host: str, port: int) -> bytes:
    lines = header_block.split(b"\r\n")
    out = [lines[0]]
    host_value = f"{host}:{port}".encode("ascii")
    saw_host = False
    for line in lines[1:]:
        if not line:
            break
        name, sep, _ = line.partition(b":")
        if sep and name.strip().lower() == b"host":
            out.append(b"Host: " + host_value)
            saw_host = True
        else:
            out.append(line)
    if not saw_host:
        out.append(b"Host: " + host_value)
    # Drop hop-by-hop Connection: keep-alive preferences; we close after one.
    filtered = []
    for line in out:
        name, sep, _ = line.partition(b":")
        if sep and name.strip().lower() in (b"connection", b"proxy-connection", b"keep-alive"):
            continue
        filtered.append(line)
    filtered.append(b"Connection: close")
    filtered.append(b"")
    filtered.append(b"")
    return b"\r\n".join(filtered)


async def _read_body(reader: asyncio.StreamReader, header_block: bytes) -> bytes:
    header_end = header_block.find(b"\r\n\r\n")
    preface = header_block[header_end + 4 :] if header_end >= 0 else b""
    if _is_chunked(header_block):
        body = bytearray(preface)
        while True:
            line = await reader.readline()
            if not line:
                break
            body.extend(line)
            try:
                size = int(line.strip().split(b";")[0], 16)
            except ValueError:
                break
            if size == 0:
                while True:
                    trail = await reader.readline()
                    body.extend(trail)
                    if trail in (b"\r\n", b""):
                        break
                break
            chunk = await reader.readexactly(size + 2)
            body.extend(chunk)
        return bytes(body)
    length = _content_length(header_block)
    if length is None:
        return preface
    if len(preface) >= length:
        return preface[:length]
    rest = await reader.readexactly(length - len(preface))
    return preface + rest


async def _pipe_response(backend_r: asyncio.StreamReader, client_w: asyncio.StreamWriter) -> None:
    try:
        while True:
            data = await backend_r.read(65536)
            if not data:
                break
            client_w.write(data)
            await client_w.drain()
    except Exception:
        pass


def _door_ssl() -> ssl.SSLContext:
    ctx = ssl.create_default_context(purpose=ssl.Purpose.SERVER_AUTH)
    if DOOR_CA_FILE and os.path.isfile(DOOR_CA_FILE):
        ctx.load_verify_locations(cafile=DOOR_CA_FILE)
        return ctx
    print(
        f"http-entry-relay: door CA missing at {DOOR_CA_FILE}; "
        "door proxy uses unverified TLS until the export appears",
        flush=True,
    )
    ctx.check_hostname = False
    ctx.verify_mode = ssl.CERT_NONE
    return ctx


async def _open_backend(path: str):
    # One backend for every path: the door splits /compliance* from the
    # container UI app itself (op-grpc-bridge server.rs / route_from_door).
    ctx = _door_ssl()
    reader, writer = await asyncio.open_connection(
        DOOR_HOST, DOOR_PORT, ssl=ctx, server_hostname=DOOR_HOST
    )
    return reader, writer, DOOR_HOST, DOOR_PORT, "https"


async def handle(client_r: asyncio.StreamReader, client_w: asyncio.StreamWriter) -> None:
    backend_w = None
    try:
        header_block = await _read_headers(client_r)
        if not header_block:
            return
        path = _request_target(header_block)
        # Strip absolute-form / query for routing only; forward original target.
        route_path = path.split("?", 1)[0]
        body = await _read_body(client_r, header_block)
        try:
            backend_r, backend_w, host, port, _scheme = await _open_backend(route_path)
        except Exception as exc:
            msg = f"backend unavailable: {exc}".encode("utf-8", errors="replace")
            client_w.write(
                b"HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\n"
                b"Content-Type: text/plain\r\nContent-Length: "
                + str(len(msg)).encode("ascii")
                + b"\r\n\r\n"
                + msg
            )
            await client_w.drain()
            return
        forwarded = _rewrite_host(header_block, host, port)
        # Re-attach body after rewritten headers.
        header_end = forwarded.find(b"\r\n\r\n")
        request_bytes = forwarded[: header_end + 4] + body
        backend_w.write(request_bytes)
        await backend_w.drain()
        await _pipe_response(backend_r, client_w)
    except Exception as exc:
        print(f"http-entry-relay: request failed: {exc}", flush=True)
    finally:
        if backend_w is not None:
            try:
                backend_w.close()
                await backend_w.wait_closed()
            except Exception:
                pass
        try:
            client_w.close()
            await client_w.wait_closed()
        except Exception:
            pass


async def main() -> None:
    _refuse_wildcard(LISTEN_HOST)
    server = await asyncio.start_server(handle, LISTEN_HOST, LISTEN_PORT, reuse_address=True)
    print(
        f"http-entry-relay: http://{LISTEN_HOST}:{LISTEN_PORT} "
        f"-> https://{DOOR_HOST}:{DOOR_PORT} (ca={DOOR_CA_FILE}); "
        "door serves /compliance*, container UI door serves the rest",
        flush=True,
    )
    async with server:
        await server.serve_forever()


if __name__ == "__main__":
    try:
        asyncio.run(main())
    except KeyboardInterrupt:
        pass
