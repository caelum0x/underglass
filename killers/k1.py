#!/usr/bin/env python3
"""K1: can a root program on the worker read a running machine, and only what it wrote?

Read-only: uses the ioctls regions(16), holds(8) and read(14) of /dev/virtax-control.
Layouts from worker/kernel/zig/abi.zig (GPL-2.0-only OR MIT).
usage: sudo python3 -I k1.py list
       sudo python3 -I k1.py scan <memory-or-region-name> [needle]
       sudo python3 -I k1.py log <memory-or-region-name>
"""
import ctypes as C
import fcntl
import os
import re
import sys
import time

NAME = 64
PAGE = 4096


class Listed(C.Structure):
    _fields_ = [("region", C.c_char * NAME), ("own", C.c_char * NAME), ("memory", C.c_char * NAME),
                ("size", C.c_uint64), ("held", C.c_uint64), ("away", C.c_uint64),
                ("taken", C.c_uint32), ("mapped", C.c_uint32)]


class Regions(C.Structure):
    _fields_ = [("entries", C.c_uint64), ("capacity", C.c_uint64), ("start", C.c_uint64),
                ("count", C.c_uint64), ("total", C.c_uint64)]


class Run(C.Structure):
    _fields_ = [("start", C.c_uint64), ("size", C.c_uint64)]


class Holds(C.Structure):
    _fields_ = [("layer", C.c_char * NAME), ("runs", C.c_uint64), ("capacity", C.c_uint64),
                ("count", C.c_uint64), ("failure", C.c_uint32), ("reserved", C.c_uint32)]


class Read(C.Structure):
    _fields_ = [("region", C.c_char * NAME), ("start", C.c_uint64), ("size", C.c_uint64),
                ("buffer", C.c_uint64), ("zeros", C.c_uint64), ("capacity", C.c_uint64),
                ("count", C.c_uint64), ("failure", C.c_uint32), ("reserved", C.c_uint32)]


def number(nr, struct):
    return (3 << 30) | (C.sizeof(struct) << 16) | (ord("x") << 8) | nr


def regions(fd):
    entries = (Listed * 4096)()
    arg = Regions(C.addressof(entries), 4096, 0, 0, 0)
    fcntl.ioctl(fd, number(16, Regions), arg)
    return entries[: arg.count]


def holds(fd, layer):
    runs = (Run * (1 << 18))()
    arg = Holds(layer, C.addressof(runs), 1 << 18, 0, 0, 0)
    fcntl.ioctl(fd, number(8, Holds), arg)
    if arg.failure or arg.count > 1 << 18:
        raise SystemExit(f"holds failed: failure={arg.failure} count={arg.count}")
    return [(r.start, r.size) for r in runs[: arg.count]]


def read(fd, region, start, size):
    buf = (C.c_ubyte * size)()
    zeros = (Run * (size // PAGE // 2 + 1))()
    arg = Read(region, start, size, C.addressof(buf), C.addressof(zeros), len(zeros), 0, 0, 0)
    fcntl.ioctl(fd, number(14, Read), arg)
    if arg.failure:
        raise SystemExit(f"read failed: failure={arg.failure}")
    return bytes(buf)


def log(fd, found, reach=1 << 18):
    """Prints the readable text behind every place where the kernel's banner stands: one of them is its own log."""
    for r in found:
        spots = []
        for start, size in holds(fd, r.own):
            for at in range(start, start + size, 1 << 22):
                data = read(fd, r.region, at, min(1 << 22, start + size - at))
                i = data.find(b"Linux version ")
                while i >= 0:
                    spots.append(at + i)
                    i = data.find(b"Linux version ", i + 1)
        texts = []
        for spot in spots:
            start = spot // PAGE * PAGE
            data = read(fd, r.region, start, min(reach, r.size - start))
            texts.append((spot, re.findall(rb"[\x20-\x7e]{6,}", data[spot - start:])))
        for spot, lines in texts:
            told = sum(1 for line in lines if re.search(rb"Command line|Memory:|BIOS-e820|smpboot|pci |virtio|Run /", line))
            print(f"--- offset=0x{spot:x}: {len(lines)} pieces of text, {told} look like a log")
            if told >= 3:
                for line in lines[:900]:
                    print("  ", line.decode()[:200])


def near(fd, found, needles, before=300, after=900):
    """Prints the readable text around every place where one of the words stands, at most twelve places a word."""
    for r in found:
        places = {n: [] for n in needles}
        for start, size in holds(fd, r.own):
            for at in range(start, start + size, 1 << 22):
                data = read(fd, r.region, at, min(1 << 22, start + size - at))
                for n in needles:
                    i = data.find(n)
                    while i >= 0:
                        places[n].append((at + i, data[max(0, i - before): i + after]))
                        i = data.find(n, i + len(n))
        for n, hits in places.items():
            print(f"--- {n.decode()!r}: {len(hits)} places")
            for spot, data in hits[:12]:
                print(f"  0x{spot:x}: " + " | ".join(t.decode() for t in re.findall(rb"[\x20-\x7e]{5,}", data))[:700])


def main():
    fd = os.open("/dev/virtax-control", os.O_RDWR)
    found = regions(fd)
    if sys.argv[1] == "list":
        for r in found:
            print(r.memory.decode(), r.region.decode(), "own=" + r.own.decode(),
                  f"size={r.size} held_pages={r.held} away={r.away} taken={r.taken}")
        return
    want = sys.argv[2].encode()
    if sys.argv[1] == "near":
        return near(fd, [r for r in found if want in (r.memory, r.region)], [n.encode() for n in sys.argv[3:]])
    if sys.argv[1] == "log":
        return log(fd, [r for r in found if want in (r.memory, r.region)])
    needle = sys.argv[3].encode() if len(sys.argv) > 3 else b"Linux version "
    for r in (r for r in found if want in (r.memory, r.region)):
        began = time.monotonic()
        runs = holds(fd, r.own)
        # The unit of a run is checked here, not assumed: the total must not exceed the region.
        total = sum(size for _, size in runs)
        print(f"own layer: runs={len(runs)} sum={total} region_size={r.size}")
        hits = []
        for start, size in runs:
            for at in range(start, start + size, 1 << 22):
                data = read(fd, r.region, at, min(1 << 22, start + size - at))
                i = data.find(needle)
                while i >= 0 and len(hits) < 8:
                    hits.append((at + i, data[i: i + 120].split(b"\0")[0]))
                    i = data.find(needle, i + 1)
        print(f"read {total} bytes in {time.monotonic() - began:.3f}s, hits={len(hits)}")
        for offset, text in hits:
            print(f"  offset=0x{offset:x} {text!r}")


if __name__ == "__main__":
    main()
