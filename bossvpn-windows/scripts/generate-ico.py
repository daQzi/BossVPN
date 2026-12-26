#!/usr/bin/env python3
"""Pack macOS AppIcon.iconset PNGs into multi-resolution Windows AppIcon.ico + Tauri PNGs."""
import shutil
import struct
import subprocess
import tempfile
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
WIN_DIR = SCRIPT_DIR.parent
REPO_ROOT = WIN_DIR.parent
ICONSET_DIR = REPO_ROOT / "bossvpn-macos" / "BossVPNApp" / "Resources" / "AppIcon.iconset"
OUT_DIR = WIN_DIR / "src-tauri" / "icons"
OUT_DIR.mkdir(parents=True, exist_ok=True)


def make_png(size: int, dst: Path) -> None:
    exact = ICONSET_DIR / f"icon_{size}x{size}.png"
    retina_half = ICONSET_DIR / f"icon_{size // 2}x{size // 2}@2x.png"
    if exact.exists():
        shutil.copyfile(exact, dst)
        return
    if size % 2 == 0 and retina_half.exists():
        shutil.copyfile(retina_half, dst)
        return
    src = ICONSET_DIR / "icon_512x512@2x.png"
    subprocess.run(
        ["sips", "-z", str(size), str(size), str(src), "--out", str(dst)],
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def write_ico(entries: list[tuple[int, bytes]], dst: Path) -> None:
    header = struct.pack("<HHH", 0, 1, len(entries))
    offset = 6 + 16 * len(entries)
    dir_entries = bytearray()
    payload = bytearray()
    for size, data in entries:
        dim = 0 if size >= 256 else size
        dir_entries.extend(
            struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(data), offset)
        )
        payload.extend(data)
        offset += len(data)
    dst.write_bytes(header + bytes(dir_entries) + bytes(payload))


def main() -> None:
    if not ICONSET_DIR.is_dir():
        raise SystemExit(f"Iconset not found: {ICONSET_DIR}")

    sizes = [16, 32, 48, 64, 128, 256]
    ico_entries: list[tuple[int, bytes]] = []
    with tempfile.TemporaryDirectory() as tmp:
        tmp_path = Path(tmp)
        for sz in sizes:
            png_path = tmp_path / f"icon_{sz}.png"
            make_png(sz, png_path)
            ico_entries.append((sz, png_path.read_bytes()))

        write_ico(ico_entries, OUT_DIR / "AppIcon.ico")
        make_png(32, OUT_DIR / "32x32.png")
        make_png(128, OUT_DIR / "128x128.png")
        make_png(256, OUT_DIR / "128x128@2x.png")
        make_png(512, OUT_DIR / "icon.png")

    print(f"Generated Windows icons in {OUT_DIR}")


if __name__ == "__main__":
    main()
