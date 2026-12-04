"""Publish one verified identity's guest-local UI listener. Host root only."""
import ipaddress
import os
from pathlib import Path
import sys
import tempfile
import uuid


def publish(path, text, mode):
    fd, tmp = tempfile.mkstemp(dir=path.parent)
    try:
        with os.fdopen(fd, 'w') as f:
            f.write(text + '\n')
            os.fchmod(f.fileno(), mode)
            f.flush()
            os.fsync(f.fileno())
        os.replace(tmp, path)
        directory = os.open(path.parent, os.O_RDONLY | os.O_DIRECTORY)
        try:
            os.fsync(directory)
        finally:
            os.close(directory)
    finally:
        Path(tmp).unlink(missing_ok=True)


def assign(session, target, volume):
    if os.geteuid() != 0 or str(uuid.UUID(session)) != session:
        raise ValueError('host root and a canonical session id required')
    sled = Path(volume).resolve(strict=True)
    allowed = [Path('/var/lib', runtime, 'storage-pools', pool, 'custom', 'default_identity-' + session)
               for runtime, pool in [('incus', '3tched-pool'), ('lxd', 'lxd-pool')]]
    if sled not in allowed or (sled / 'session_id').read_text().strip() != session:
        raise ValueError('unexpected host identity volume')
    host, port = target.rsplit(':', 1)
    addr = ipaddress.ip_address(host.strip('[]'))
    if not 0 < int(port) < 65536 or not (addr.is_loopback or str(addr) == '10.0.0.2'):
        raise ValueError('expected a guest-local UI listener')
    target = f'[{addr}]:{int(port)}' if addr.version == 6 else f'{addr}:{int(port)}'
    # The browser reaches this identity only through the shared :8080 ingress
    # (SNI label -> lungs ReceiveBrowser push). No per-identity port is assigned.
    publish(sled / 'OP_UI_LISTEN', target, 0o644)
    (sled / 'browser_port').unlink(missing_ok=True)
    return target


if __name__ == '__main__':
    print(assign(*sys.argv[1:]))
