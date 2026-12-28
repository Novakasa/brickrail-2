"""Compiles the hub programs and writes what the core carries of them.

    just hub-programs

A program's build digest is the digest of its compiled form with the digest
inside it set to zero. The compiled programs are checked in, so building the
core needs none of this; a test in the core fails when they are older than the
sources.
"""
import asyncio
from pathlib import Path

from pybricksdev.compile import compile_multi_file

HERE = Path(__file__).parent
OUT = HERE / "build"
GENERATED = HERE.parent / "src" / "hardware" / "programs" / "generated.rs"
PROGRAMS = ["puppet_hub", "pilot_hub"]
MPY_ABI = 6


def fnv1a(data: bytes, bits: int) -> int:
    offset, prime = {
        32: (0x811C9DC5, 0x01000193),
        64: (0xCBF29CE484222325, 0x100000001B3),
    }[bits]
    value = offset
    for byte in data:
        value = ((value ^ byte) * prime) & ((1 << bits) - 1)
    return value


def sources() -> list[Path]:
    return sorted(p for p in HERE.glob("*.py") if p.name not in ("build.py", "_build.py"))


def sources_digest() -> int:
    """Over each source's name and text, as the core's test computes it."""
    data = b""
    for path in sources():
        data += path.name.encode() + b"\0" + path.read_bytes() + b"\0"
    return fnv1a(data, 64)


async def compile_with_build_digest(name: str, build_digest: int) -> bytes:
    (HERE / "_build.py").write_text(f"BUILD = {build_digest.to_bytes(4, 'little')!r}\n")
    return await compile_multi_file(str(HERE / f"{name}.py"), MPY_ABI)


async def main():
    OUT.mkdir(exist_ok=True)
    lines = [
        "//! Written by hub-programs/build.py (`just hub-programs`). Do not edit.",
        "",
        "use super::HubProgram;",
        "",
        f"pub const SOURCES_DIGEST: u64 = {sources_digest():#018x};",
    ]
    try:
        for name in PROGRAMS:
            build_digest = fnv1a(await compile_with_build_digest(name, 0), 32)
            blob = await compile_with_build_digest(name, build_digest)
            (OUT / f"{name}.mpy").write_bytes(blob)
            lines += [
                "",
                f"pub const {name.upper()}: HubProgram = HubProgram {{",
                f'    name: "{name}",',
                f'    blob: include_bytes!("../../../hub-programs/build/{name}.mpy"),',
                f"    build_digest: {build_digest:#010x},",
                "};",
            ]
            print(f"{name}: {len(blob)} bytes, build digest {build_digest:08x}")
    finally:
        (HERE / "_build.py").unlink(missing_ok=True)
    GENERATED.parent.mkdir(parents=True, exist_ok=True)
    GENERATED.write_text("\n".join(lines) + "\n")


asyncio.run(main())
