#!/bin/bash
set -euo pipefail

# Skrip build ISO ALLBASE Lite Alpha 0 (Debian 13.8 Trixie, amd64).
# Mendukung eksekusi langsung di dalam container Docker builder maupun dari host Linux/WSL2.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
IMAGE_NAME="${ALLBASE_BUILDER_IMAGE:-allbase-iso-builder:trixie}"
NO_CLEAN="${ALLBASE_NO_CLEAN:-0}"

print_usage() {
    cat <<'EOF'
Penggunaan: ./scripts/build.sh [--no-clean]

Opsi:
  --no-clean    Lewati `lb clean --purge` sebelum menjalankan build (untuk eksperimen cepat)
  -h, --help    Tampilkan bantuan ini

Catatan Lingkungan:
  - Di host Linux/WSL2, skrip akan menjalankan container Docker `--privileged`
    dengan me-mount direktori `allbase-iso/` secara aman ke `/build`.
  - Di WSL2, jalankan repository dari filesystem Linux native (mis. ~/allbase-os/allbase-iso),
    bukan `/mnt/c/...`, agar izin berkas chroot & performa squashfs tetap optimal.
EOF
}

for arg in "$@"; do
    case "$arg" in
        --no-clean)
            NO_CLEAN="1"
            ;;
        -h|--help)
            print_usage
            exit 0
            ;;
        *)
            echo "Argumen tidak dikenali: $arg" >&2
            print_usage >&2
            exit 2
            ;;
    esac
done

run_in_container() {
    cd "$REPO_DIR" || exit 1

    if [ "$(id -u)" -ne 0 ]; then
        echo "GALAT: live-build harus dijalankan sebagai root di dalam container Docker." >&2
        exit 1
    fi

    # Pastikan semua skrip & hook memiliki izin eksekusi (sangat penting saat source berasal dari Windows/WSL).
    chmod +x auto/config auto/build auto/clean scripts/*.sh
    find config/hooks -type f \( -name "*.hook.chroot" -o -name "*.hook.binary" \) -exec chmod +x {} +
    if [ -d config/includes.chroot/usr/local/bin ]; then
        chmod +x config/includes.chroot/usr/local/bin/*
    fi

    echo "==> Menjalankan validasi statis sebelum build..."
    ./scripts/check.sh

    if [ "$NO_CLEAN" != "1" ]; then
        echo "==> Membersihkan sisa build sebelumnya (lb clean --purge)..."
        lb clean --purge || true
    fi

    echo "==> Menyiapkan konfigurasi Debian 13.8 (Trixie, amd64) via auto/config..."
    lb config

    echo "==> Memulai build ISO ALLBASE Lite Alpha 0..."
    lb build

    echo "==> Ringkasan artefak output:"
    ls -lh output/allbase-lite-alpha0-amd64.iso output/allbase-lite-alpha0-amd64.iso.sha256
}

run_from_host() {
    if ! command -v docker >/dev/null 2>&1; then
        echo "GALAT: Docker tidak ditemukan di PATH. Pasang Docker Engine (Linux) atau Docker Desktop + WSL2." >&2
        exit 1
    fi

    if [ ! -f "${REPO_DIR}/Dockerfile" ] || [ ! -f "${REPO_DIR}/auto/config" ]; then
        echo "GALAT: Direktori build tidak valid (${REPO_DIR}). Pastikan dijalankan dari dalam allbase-iso/." >&2
        exit 1
    fi

    case "$REPO_DIR" in
        /mnt/[a-z]/*)
            echo "PERINGATAN WSL2: Direktori berada di mount Windows ($REPO_DIR)." >&2
            echo "Untuk performa terbaik dan stabilitas chroot live-build, salin proyek ke filesystem Linux WSL2 (mis. \$HOME/allbase-os)." >&2
            ;;
    esac

    if ! docker image inspect "$IMAGE_NAME" >/dev/null 2>&1; then
        echo "==> Image ${IMAGE_NAME} belum tersedia; membangun image Docker terlebih dahulu..."
        docker build -t "$IMAGE_NAME" -f "${REPO_DIR}/Dockerfile" "$REPO_DIR"
    fi

    mkdir -p "${REPO_DIR}/output"

    echo "==> Menjalankan container builder (--privileged) dengan mount aman: ${REPO_DIR} -> /build"
    docker run --rm --privileged \
        -e "ALLBASE_IN_DOCKER=1" \
        -e "ALLBASE_NO_CLEAN=${NO_CLEAN}" \
        -v "${REPO_DIR}:/build" \
        -w /build \
        "$IMAGE_NAME" \
        /bin/bash /build/scripts/build.sh
}

if [ -f "/.dockerenv" ] || [ "${ALLBASE_IN_DOCKER:-0}" = "1" ]; then
    run_in_container
else
    run_from_host
fi
