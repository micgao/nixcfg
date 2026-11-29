"""Collect house facts for goodfellow: write a JSON state file.

Usage: house-metrics [OUTPUT]  (default /var/lib/house/state.json)

Deliberately dumb: gather facts, write JSON, exit. Everything
interesting (what the facts mean) happens on the desktop. Written
for the Pi's retired NixOS config; kept as a standalone tool.
"""

import json
import os
import socket
import sys
import tempfile
from datetime import datetime, timezone

TEMP = "/sys/class/thermal/thermal_zone0/temp"


def meminfo():
    values = {}
    with open("/proc/meminfo") as f:
        for line in f:
            key, _, rest = line.partition(":")
            values[key] = int(rest.split()[0])
    return values


def collect():
    with open("/proc/uptime") as f:
        uptime_s = int(float(f.read().split()[0]))
    with open("/proc/loadavg") as f:
        load = [float(x) for x in f.read().split()[:3]]
    facts = {
        "generated": datetime.now(timezone.utc).strftime(
            "%Y-%m-%dT%H:%M:%SZ"),
        "hostname": socket.gethostname(),
        "uptime_s": uptime_s,
        "load": load,
    }
    if os.access(TEMP, os.R_OK):
        with open(TEMP) as f:
            facts["temp_c"] = int(f.read().strip()) // 1000
    mem = meminfo()
    facts["mem"] = {
        "total_kb": mem["MemTotal"],
        "available_kb": mem["MemAvailable"],
    }
    st = os.statvfs("/var/lib/house")
    facts["disk"] = {
        "total_kb": st.f_blocks * st.f_frsize // 1024,
        "used_kb": (st.f_blocks - st.f_bfree) * st.f_frsize // 1024,
    }
    return facts


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    out = argv[0] if argv else "/var/lib/house/state.json"
    os.makedirs(os.path.dirname(out), exist_ok=True)
    fd, tmp = tempfile.mkstemp(dir=os.path.dirname(out))
    try:
        os.write(fd, (json.dumps(collect(), indent=2) + "\n").encode())
    finally:
        os.close(fd)
    os.replace(tmp, out)
    return 0


if __name__ == "__main__":
    sys.exit(main())
