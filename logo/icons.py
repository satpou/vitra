"""App, Dock and menu bar icons from the chosen vector mark. Run after make.py.

Writes only inside app/icons.
"""
import pathlib, subprocess

root = pathlib.Path(__file__).resolve().parent.parent
icons = root / "icons"
iconset = icons / "vitra.iconset"
iconset.mkdir(parents=True, exist_ok=True)


def run(*args):
    subprocess.run([str(a) for a in args], check=True, capture_output=True)


def resize(size, dest):
    run("sips", "-z", size, size, icons / "icon.png", "--out", dest)


run("sips", "-s", "format", "png", root / "logo" / "app-icon.svg", "--out", icons / "icon.png")
for s in (16, 32, 128, 256, 512):
    resize(s, iconset / f"icon_{s}x{s}.png")
    resize(s * 2, iconset / f"icon_{s}x{s}@2x.png")
resize(32, icons / "32x32.png")
resize(128, icons / "128x128.png")
run("iconutil", "-c", "icns", iconset, "-o", icons / "icon.icns")
run("sips", "-s", "format", "png", root / "logo" / "tray.svg", "--out", icons / "tray.png")
run("sips", "-z", 44, 44, icons / "tray.png")
print(sorted(p.name for p in icons.iterdir()))
