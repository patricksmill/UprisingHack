#!/usr/bin/env python3
"""Measures the release programs on this computer, over loopback and TLS.

    cargo build --release --locked
    python deploy/measure.py <empty folder>

Everybody is made up, and so is the traffic: nobody has recorded what the game sends.
"""

import ctypes
import os
import subprocess
import sys
import time
from pathlib import Path

ONLINE = Path(__file__).resolve().parent.parent
END = ".exe" if os.name == "nt" else ""
FOLDER = Path(sys.argv[1]).resolve()
RELAY_ONLY = """
[status]
listen = "127.0.0.1:24931"
[[room]]
name = "One"
port = 24932
password = "synthetic-one"
[[room]]
name = "Two"
port = 24933
password = "synthetic-two"
"""


class Memory(ctypes.Structure):
    _fields_ = [("size", ctypes.c_uint32), ("faults", ctypes.c_uint32), ("most", ctypes.c_size_t)]
    _fields_ += [("now", ctypes.c_size_t)] + [(f"other{at}", ctypes.c_size_t) for at in range(6)]


def memory(process):
    """MiB in memory now."""
    if os.name == "nt":
        found = Memory(size=ctypes.sizeof(Memory))
        get = ctypes.windll.kernel32.K32GetProcessMemoryInfo
        assert get(ctypes.c_void_p(int(process._handle)), ctypes.byref(found), found.size)
        return found.now / 2**20
    pages = Path(f"/proc/{process.pid}/statm").read_text().split()[1]
    return int(pages) * os.sysconf("SC_PAGE_SIZE") / 2**20


def processor(process):
    """Seconds of processor used so far."""
    if os.name == "nt":
        times = [ctypes.c_uint64() for _ in range(4)]
        get = ctypes.windll.kernel32.GetProcessTimes
        assert get(ctypes.c_void_p(int(process._handle)), *map(ctypes.byref, times))
        return (times[2].value + times[3].value) / 1e7
    fields = Path(f"/proc/{process.pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


def program(name):
    return str(ONLINE / "target" / "release" / (name + END))


def start(name, *arguments):
    log = open(FOLDER / f"{name}.log", "a", encoding="utf-8")
    return subprocess.Popen([program(name), *map(str, arguments)], stdout=log, stderr=log)


def ask(name, config, what="--health"):
    asked = subprocess.run([program(name), "--config", str(config), what], capture_output=True, text=True)
    return asked.stdout if asked.returncode == 0 else None


def ready(name, config, text="ok"):
    for _ in range(100):
        if text in (ask(name, config) or ""):
            return
        time.sleep(0.1)
    sys.exit(f"{name} did not start, see {FOLDER / name}.log")


def numbers(name, config):
    lines = ask(name, config, "--metrics").splitlines()
    return dict(line.rsplit(" ", 1) for line in lines if not line.startswith("#"))


def stop(process):
    process.terminate()
    process.wait()


def check(*arguments):
    command = [program("uprising-check"), "--url", "https://localhost:24910", "--root", FOLDER / "root.pem"]
    return [*map(str, command), *map(str, arguments)]


def measured(what, processes, relay_config, *arguments):
    """Runs a check and says what it took of the programs meanwhile."""
    before = numbers("uprising-relay", relay_config)
    cpu = {name: processor(process) for name, process in processes.items()}
    began = time.monotonic()
    run = subprocess.Popen(check(*arguments), stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    most = dict.fromkeys(processes, 0)
    while run.poll() is None:
        for name, process in processes.items():
            most[name] = max(most[name], memory(process))
        time.sleep(0.1)
    took = time.monotonic() - began
    after = numbers("uprising-relay", relay_config)
    print(f"\n## {what}\n{run.stdout.read().strip()}")
    for name, process in processes.items():
        used = processor(process) - cpu[name]
        print(f"{name}: {most[name]:.1f} MiB at most, {used:.2f} s of processor in {took:.1f} s")
    for way in ("received", "sent"):
        key = f"uprising_relay_{way}_bytes_total"
        print(f"{way} by the relay: {(float(after[key]) - float(before[key])) / 1e6:.1f} MB")
    if run.returncode:
        sys.exit("the check failed")


def outage(what, stop_it, start_it):
    """Plays while a program is killed, without a chance to say goodbye, and started again."""
    run = subprocess.Popen(check(what), stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    lines = []
    for line in run.stdout:
        lines.append(line)
        if line.strip() == "ready":
            stop_it()
            time.sleep(3)
            start_it()
    print(f"\n## {what}\n{''.join(lines).strip()}")
    if run.wait():
        sys.exit("the check failed")


def main():
    sys.stdout.reconfigure(line_buffering=True)
    FOLDER.mkdir(parents=True, exist_ok=True)
    if any(FOLDER.iterdir()):
        sys.exit(f"{FOLDER} is not empty")
    subprocess.run([program("uprising-check"), "certificates", FOLDER, "localhost"], check=True)
    tls = 'certificate_file = "certificate.pem"\nkey_file = "key.pem"\n'
    for name in ("service-local.toml", "relay-service.toml", "synthetic-discord-secret.txt"):
        text = (ONLINE / "config" / name).read_text(encoding="utf-8")
        text = text.replace("http://127.0.0.1:24910", "https://localhost:24910").replace('"../data', '"data')
        text = text.replace('# server_name = "relay.example"', 'server_name = "localhost"')
        if name == "service-local.toml":
            text += f"\n[tls]\n{tls}"
        elif name == "relay-service.toml":
            text = text.replace("[status]", f'ca_file = "root.pem"\n\n[service.tls]\n{tls}\n[status]')
        (FOLDER / name).write_text(text, encoding="utf-8")
    alone = FOLDER / "relay-only.toml"
    alone.write_text(RELAY_ONLY, encoding="utf-8")
    service_config, relay_config = FOLDER / "service-local.toml", FOLDER / "relay-service.toml"

    running = {"providers": start("uprising-test-providers")}
    watched = {}

    def begin(name, config):
        running[name] = start(name, "--config", config)
        ready(name, config)
        watched[name] = running[name]

    try:
        begin("uprising-service", service_config)
        begin("uprising-relay", relay_config)
        ready("uprising-relay", relay_config, "service answers")
        for name, process in watched.items():
            print(f"{name}: {memory(process):.1f} MiB with nobody there")
        few, many = ("--seconds", 6, "--bytes", 256), ("--seconds", 6, "--bytes", 1478)
        measured("one room of six, 256 bytes", watched, relay_config, *few, "--rooms", 1, "players")
        measured("one room of six, the largest packets", watched, relay_config, *many, "--rooms", 1, "players")
        measured("four rooms of six, the largest packets", watched, relay_config, *many, "--rooms", 4, "players")

        exact = ("--exact", "--rooms", 1)
        measured("latency, a relay with TLS", watched, relay_config, *few, *exact, "players")
        outage("outage-service", lambda: stop(running["uprising-service"]), lambda: begin("uprising-service", service_config))
        outage("outage-relay", lambda: stop(running["uprising-relay"]), lambda: begin("uprising-relay", relay_config))

        # the relay loses the service for good, then a relay that never had one
        stop(running["uprising-service"])
        time.sleep(12)
        print("\n## the relay without the service\n" + ask("uprising-relay", relay_config).strip())
        stop(running["uprising-relay"])
        begin("uprising-relay", alone)
        rooms = ("fixed", "127.0.0.1:24932", "synthetic-one", "127.0.0.1:24933", "synthetic-two")
        only = {"uprising-relay": watched["uprising-relay"]}
        measured("fixed rooms without a service, plain TCP", only, alone, *many, *rooms)
        measured("latency, a relay with plain TCP", only, alone, *few, *exact, *rooms[:3])
        for size in ((*few, *exact), many):
            game = subprocess.run(check(*size, "lan"), capture_output=True, text=True, check=True)
            print(f"\n## for comparison, the game's own room without a relay, plain TCP\n{game.stdout.strip()}")
    finally:
        for process in running.values():
            process.terminate()


main()
