#!/usr/bin/env python3
"""Reject incomplete or wrongly packaged Android split APKs."""
import argparse
import struct
import zipfile

# ELF class and e_machine (ARM, AArch64, x86-64).
ABI = {"armeabi-v7a": (1, 40), "arm64-v8a": (2, 183), "x86_64": (2, 62)}
REQUIRED = {
    "libfedi3_core.so", "libapp.so", "libflutter.so",
    "libjingle_peerconnection_so.so", "libmpv.so", "libmediakitandroidhelper.so",
    "libcnativeapi.so",
}


def verify(apk, abi):
    with zipfile.ZipFile(apk) as archive:
        libraries = [n for n in archive.namelist()
                     if n.startswith("lib/") and n.endswith(".so")]
        actual = {n.split("/")[1] for n in libraries}
        if actual != {abi}:
            raise ValueError(f"Native ABIs {actual}, expected only {abi}")
        missing = REQUIRED - {n.rsplit("/", 1)[-1] for n in libraries}
        if missing:
            raise ValueError(f"Missing native libraries: {sorted(missing)}")
        for name in libraries:
            with archive.open(name) as so:
                header = so.read(20)
            if (len(header) != 20 or header[:4] != b"\x7fELF"
                    or header[5] != 1
                    or (header[4], struct.unpack_from("<H", header, 18)[0]) != ABI[abi]):
                raise ValueError(f"Incorrect ELF architecture: {name}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("apk")
    parser.add_argument("abi", choices=ABI)
    args = parser.parse_args()
    verify(args.apk, args.abi)
    print(f"PASS: {args.apk} ({args.abi}) native libraries")
