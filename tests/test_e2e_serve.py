from __future__ import annotations

import re
import socket
import subprocess
import sys
import time
from pathlib import Path

import pytest

from tests.e2e import serve

# 扮演「启动服务然后被杀掉的那个进程」（Playwright 结束时杀掉 `uv run`）。
WRAPPER = (
    "import subprocess, sys; "
    "p = subprocess.Popen([sys.executable, '-m', 'tests.e2e.serve', *sys.argv[1:]]); "
    "p.wait()"
)


def _free_port() -> int:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def _listening(port: int) -> bool:
    with socket.socket() as sock:
        sock.settimeout(0.5)
        return sock.connect_ex(("127.0.0.1", port)) == 0


def _wait_until(predicate, timeout: float) -> bool:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if predicate():
            return True
        time.sleep(0.1)
    return predicate()


def _kill_listener(port: int) -> None:
    found = subprocess.run(
        ["lsof", "-nP", f"-iTCP:{port}", "-sTCP:LISTEN", "-t"],
        capture_output=True,
        text=True,
        check=False,
    )
    for pid in found.stdout.split():
        subprocess.run(["kill", pid], check=False)


@pytest.mark.skipif(
    not (serve.REPO / "web" / "dist" / "index.html").is_file(),
    reason="web/dist is missing; run `pnpm build` in web/ first",
)
def test_server_stops_when_the_process_that_started_it_is_gone(tmp_path):
    port = _free_port()
    wrapper = subprocess.Popen(
        [sys.executable, "-c", WRAPPER, "--port", str(port), "--root", str(tmp_path / "root")],
        cwd=serve.REPO,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    try:
        assert _wait_until(lambda: _listening(port), 60.0), "server did not start"
        wrapper.kill()
        wrapper.wait()
        assert _wait_until(lambda: not _listening(port), 10.0), "server outlived the process that started it"
    finally:
        wrapper.kill()
        _kill_listener(port)


@pytest.mark.skipif(
    not (serve.REPO / "web" / "dist" / "index.html").is_file(),
    reason="web/dist is missing; run `pnpm build` in web/ first",
)
def test_the_temporary_data_root_is_removed_when_the_server_stops(tmp_path):
    port = _free_port()
    log = tmp_path / "serve.log"
    with log.open("w") as out:
        wrapper = subprocess.Popen(
            [sys.executable, "-c", WRAPPER, "--port", str(port)],
            cwd=serve.REPO,
            stdout=out,
            stderr=subprocess.STDOUT,
        )
        try:
            assert _wait_until(lambda: _listening(port), 60.0), "server did not start"
            started = re.search(r"e2e data root: (.+)", log.read_text())
            assert started, "the server did not say where its data lives"
            root = Path(started.group(1).strip())
            assert root.is_dir()

            wrapper.kill()
            wrapper.wait()

            assert _wait_until(lambda: not root.exists(), 10.0), "temporary data root was left behind"
        finally:
            wrapper.kill()
            _kill_listener(port)
