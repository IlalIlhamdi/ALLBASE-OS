#!/bin/bash
set -euo pipefail

# Validasi statis skrip shell, hook live-build, XML, JSON, line-ending LF, dan daftar paket Trixie.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
cd "$REPO_DIR" || exit 1

echo "=== [1/5] Validasi sintaks Bash (bash -n) ==="
SHELL_TARGETS=()
while IFS= read -r -d '' file; do
    SHELL_TARGETS+=("$file")
done < <(find auto scripts config/hooks config/includes.chroot/usr/local/bin -type f -print0 2>/dev/null)

for script in "${SHELL_TARGETS[@]}"; do
    bash -n "$script"
    echo "  OK bash -n: $script"
done

echo "=== [2/5] Pemeriksaan line-ending LF (anti CRLF) ==="
for script in "${SHELL_TARGETS[@]}"; do
    if grep -q $'\r' "$script"; then
        echo "  GALAT CRLF ditemukan pada: $script" >&2
        exit 1
    fi
done
echo "  OK: Seluruh skrip dan hook menggunakan LF bersih."

echo "=== [3/5] Analisis statis shellcheck (jika terpasang) ==="
if command -v shellcheck >/dev/null 2>&1; then
    shellcheck -S warning "${SHELL_TARGETS[@]}"
    echo "  OK: shellcheck lulus tanpa warning."
else
    echo "  INFO: shellcheck tidak terpasang di host; dilewati."
fi

echo "=== [4/5] Validasi berkas JSON & XML/SVG ==="
if command -v python3 >/dev/null 2>&1; then
    while IFS= read -r -d '' jf; do
        python3 -m json.tool "$jf" >/dev/null
        echo "  OK JSON: $jf"
    done < <(find config -type f -name "*.json" -print0)
else
    echo "  PERINGATAN: python3 tidak ditemukan untuk validasi JSON." >&2
    exit 1
fi

if command -v xmllint >/dev/null 2>&1; then
    while IFS= read -r -d '' xf; do
        xmllint --noout "$xf"
        echo "  OK XML/SVG (xmllint): $xf"
    done < <(find config -type f \( -name "*.xml" -o -name "*.svg" \) -print0)
else
    python3 -c '
import pathlib, sys, xml.etree.ElementTree as ET
root = pathlib.Path("config")
files = sorted(list(root.rglob("*.xml")) + list(root.rglob("*.svg")))
for f in files:
    ET.parse(f)
    print(f"  OK XML/SVG (python3): {f.as_posix()}")
'
fi

echo "=== [5/5] Audit daftar paket ALLBASE Lite Alpha 0 ==="
PKG_LIST="config/package-lists/allbase.list.chroot"
if [ ! -f "$PKG_LIST" ]; then
    echo "  GALAT: $PKG_LIST tidak ditemukan." >&2
    exit 1
fi

if grep -nE '^[[:space:]]*(abiword|gnumeric|mpv|xfce4-goodies|policykit-1-gnome)[[:space:]]*$' "$PKG_LIST"; then
    echo "  GALAT: Ditemukan paket terlarang atau sudah dihapus di Debian Trixie pada $PKG_LIST." >&2
    exit 1
fi

for required in \
    xfce4 \
    xfce4-whiskermenu-plugin \
    picom \
    lightdm \
    slick-greeter \
    mate-polkit \
    firefox-esr \
    libreoffice-writer \
    libreoffice-calc \
    libreoffice-impress \
    celluloid \
    atril \
    zram-tools \
    timeshift \
    calamares \
    calamares-settings-debian \
    ufw \
    fonts-inter
do
    if ! grep -qE "^[[:space:]]*${required}[[:space:]]*$" "$PKG_LIST"; then
        echo "  GALAT: Paket wajib '${required}' tidak ditemukan pada $PKG_LIST." >&2
        exit 1
    fi
done

echo "  OK: Daftar paket mematuhi spesifikasi ALLBASE Lite Alpha 0 (Debian 13.8 Trixie)."
