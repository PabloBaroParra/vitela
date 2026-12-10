"""Regenerates the Windows shell's multi-size .ico from the launcher tile.

    python scripts/windows-app-icon.py

Reuses the rasteriser of scripts/windows-store-images.py (Microsoft Edge renders
apps/linux-gtk/package/org.vitela.Pdf.svg; Pillow scales), so the exe icon, the
title bar icon, the MSIX tiles and the Linux launcher icon are one image. Output:

    apps/windows/Pdf.Windows/vitela.ico   16, 20, 24, 32, 40, 48, 64, 256 px

An .ico carries no theme variant; the tile brings its own navy background, so
it reads on a light and a dark taskbar alike.
"""

from __future__ import annotations

import importlib.util
import tempfile
from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent
SIZES = [16, 20, 24, 32, 40, 48, 64, 256]
OUT = HERE.parent / "apps" / "windows" / "Pdf.Windows" / "vitela.ico"


def load_store_images():
    spec = importlib.util.spec_from_file_location("windows_store_images", HERE / "windows-store-images.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def main() -> None:
    store = load_store_images()
    edge = next((path for path in store.EDGE_CANDIDATES if path.exists()), None)
    if edge is None:
        raise SystemExit("Microsoft Edge not found; it rasterises the SVG")
    with tempfile.TemporaryDirectory() as tmp:
        tile = store.render_master(edge, Path(tmp), store.TILE)
    frames: list[Image.Image] = [store.compose(tile, size, size, 1.0) for size in SIZES]
    frames[-1].save(OUT, format="ICO", sizes=[(size, size) for size in SIZES], append_images=frames[:-1])
    print(f"wrote {OUT} ({OUT.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
