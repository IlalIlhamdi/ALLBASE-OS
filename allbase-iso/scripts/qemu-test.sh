#!/bin/bash
set -euo pipefail

# Skrip uji boot QEMU untuk ALLBASE Lite Alpha 0 (RAM 2048 MB, 2 vCPU, Legacy BIOS atau UEFI).

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
ISO_PATH="${ALLBASE_ISO:-${REPO_DIR}/output/allbase-lite-alpha0-amd64.iso}"
BOOT_MODE="${BOOT_MODE:-bios}"
RAM_MB="${QEMU_RAM_MB:-2048}"
VCPUS="${QEMU_VCPUS:-2}"
DISK_PATH="${QEMU_DISK:-/tmp/allbase-lite-alpha0-${BOOT_MODE}.qcow2}"

if ! command -v qemu-system-x86_64 >/dev/null 2>&1; then
    echo "GALAT: qemu-system-x86_64 tidak ditemukan. Pasang paket qemu-system-x86 (dan ovmf untuk mode UEFI)." >&2
    exit 1
fi

if [ ! -f "$ISO_PATH" ]; then
    echo "GALAT: Berkas ISO tidak ditemukan di: $ISO_PATH" >&2
    echo "Jalankan 'make build' terlebih dahulu untuk menghasilkan ISO." >&2
    exit 1
fi

if [ ! -f "$DISK_PATH" ]; then
    echo "==> Membuat disk virtual uji 20 GB: $DISK_PATH"
    qemu-img create -f qcow2 "$DISK_PATH" 20G
fi

ACCEL_ARGS=("-cpu" "qemu64")
if [ -r /dev/kvm ] && [ -w /dev/kvm ]; then
    ACCEL_ARGS=("-enable-kvm" "-cpu" "host")
else
    echo "INFO: /dev/kvm tidak tersedia; menggunakan emulasi CPU standar (-cpu qemu64)."
fi

UEFI_ARGS=()
if [ "$BOOT_MODE" = "uefi" ]; then
    OVMF_CODE=""
    OVMF_VARS_SRC=""

    for candidate in \
        "/usr/share/OVMF/OVMF_CODE_4M.fd" \
        "/usr/share/OVMF/OVMF_CODE.fd" \
        "/usr/share/edk2/ovmf/OVMF_CODE.fd"
    do
        if [ -f "$candidate" ]; then
            OVMF_CODE="$candidate"
            break
        fi
    done

    for candidate in \
        "/usr/share/OVMF/OVMF_VARS_4M.fd" \
        "/usr/share/OVMF/OVMF_VARS.fd" \
        "/usr/share/edk2/ovmf/OVMF_VARS.fd"
    do
        if [ -f "$candidate" ]; then
            OVMF_VARS_SRC="$candidate"
            break
        fi
    done

    if [ -z "$OVMF_CODE" ] || [ -z "$OVMF_VARS_SRC" ]; then
        echo "GALAT: Firmware UEFI OVMF tidak ditemukan. Pasang paket 'ovmf'." >&2
        exit 1
    fi

    OVMF_VARS_COPY="/tmp/allbase-lite-alpha0-ovmf-vars.fd"
    cp -f "$OVMF_VARS_SRC" "$OVMF_VARS_COPY"

    UEFI_ARGS=(
        "-machine" "q35"
        "-drive" "if=pflash,format=raw,readonly=on,file=${OVMF_CODE}"
        "-drive" "if=pflash,format=raw,file=${OVMF_VARS_COPY}"
    )
elif [ "$BOOT_MODE" != "bios" ]; then
    echo "GALAT: BOOT_MODE harus 'bios' atau 'uefi' (nilai diterima: ${BOOT_MODE})." >&2
    exit 2
fi

echo "==> Menjalankan QEMU (mode=${BOOT_MODE}, RAM=${RAM_MB} MB, vCPU=${VCPUS})..."
exec qemu-system-x86_64 \
    -name "ALLBASE-Lite-Alpha0-${BOOT_MODE}" \
    -m "$RAM_MB" \
    -smp "$VCPUS" \
    "${ACCEL_ARGS[@]}" \
    "${UEFI_ARGS[@]}" \
    -cdrom "$ISO_PATH" \
    -drive "file=${DISK_PATH},format=qcow2,if=virtio" \
    -boot order=dc,menu=on \
    -vga virtio \
    -display default,show-cursor=on \
    -nic user,model=virtio-net-pci
