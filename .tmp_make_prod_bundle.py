import os
import shutil
import zipfile
from pathlib import Path

ROOT = Path(r"C:\Users\CH\Desktop\实验室信息化系统源代码\实验室信息化系统源代码\teaching-screen-main")
OUT = ROOT.parent / "teaching-screen-main-prod-bundle"
ZIP = ROOT.parent / "teaching-screen-main-prod-bundle.zip"

KEEP_FILES = [
    (ROOT / "backend" / "package.json", OUT / "backend" / "package.json"),
    (ROOT / "backend" / "package-lock.json", OUT / "backend" / "package-lock.json"),
    (ROOT / "backend" / "screen-config.json", OUT / "backend" / "screen-config.json"),
    (ROOT / "教学屏幕应用使用说明.md", OUT / "教学屏幕应用使用说明.md"),
]
KEEP_DIRS = [
    (ROOT / "admin-frontend" / "dist", OUT / "admin-frontend" / "dist"),
    (ROOT / "big-screen-frontend" / "dist", OUT / "big-screen-frontend" / "dist"),
    (ROOT / "backend" / "dist", OUT / "backend" / "dist"),
]

if OUT.exists():
    shutil.rmtree(OUT)
OUT.mkdir(parents=True, exist_ok=True)

for src, dst in KEEP_FILES:
    dst.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(src, dst)

for src, dst in KEEP_DIRS:
    shutil.copytree(src, dst)

if ZIP.exists():
    ZIP.unlink()

with zipfile.ZipFile(ZIP, "w", zipfile.ZIP_DEFLATED) as zf:
    for path in OUT.rglob("*"):
        if path.is_file():
            zf.write(path, path.relative_to(OUT))

print(f"bundle_dir={OUT}")
print(f"bundle_zip={ZIP}")
