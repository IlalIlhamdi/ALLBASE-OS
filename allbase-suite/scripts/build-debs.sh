#!/bin/bash
set -euo pipefail

# Skrip packaging .deb otomatis untuk seluruh suite sistem ALLBASE OS (8 binary).
# Mendeteksi otomatis `cargo-deb` atau memakai `dpkg-deb --build --root-owner-group`.
# Opsi:
#   --skip-build     Gunakan binary target/release yang sudah terkompilasi
#   --sync-to-iso    Salin seluruh .deb ke ../allbase-iso/config/packages.chroot/

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SUITE_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
ISO_PKG_DIR="${SUITE_DIR}/../allbase-iso/config/packages.chroot"
DIST_DIR="${SUITE_DIR}/dist/debs"
STAGE_ROOT="${SUITE_DIR}/target/deb-staging"

VERSION="${ALLBASE_PKG_VERSION:-1.0.0~beta1}"
ARCH="${ALLBASE_PKG_ARCH:-amd64}"
SKIP_BUILD="0"
SYNC_TO_ISO="0"

BINARIES=(
    "allbase-setup"
    "allbase-adaptive"
    "allbase-control"
    "allbase-settings"
    "allbase-installer"
    "allbase-monitor"
    "allbase-update"
    "allbase-exe-helper"
)

for arg in "$@"; do
    case "$arg" in
        --skip-build)
            SKIP_BUILD="1"
            ;;
        --sync-to-iso)
            SYNC_TO_ISO="1"
            ;;
        -h|--help)
            echo "Penggunaan: ./scripts/build-debs.sh [--skip-build] [--sync-to-iso]"
            exit 0
            ;;
        *)
            echo "Argumen tidak dikenal: $arg" >&2
            exit 2
            ;;
    esac
done

cd "$SUITE_DIR"

if [ "$SKIP_BUILD" != "1" ]; then
    echo "==> Membangun seluruh binary rilis ALLBASE Suite (profile.release)..."
    cargo build --release \
        -p allbase-setup \
        -p allbase-adaptive \
        -p allbase-control \
        -p allbase-settings \
        -p allbase-installer \
        -p allbase-monitor \
        -p allbase-update \
        -p allbase-exe-helper \
        -p allbase-pkg-helper
fi

mkdir -p "$DIST_DIR"
rm -rf "$STAGE_ROOT"
mkdir -p "$STAGE_ROOT"

USE_CARGO_DEB="0"
if command -v cargo-deb >/dev/null 2>&1; then
    USE_CARGO_DEB="1"
    echo "==> Terdeteksi cargo-deb; memvalidasi ketersediaan dpkg-deb untuk bundel aset lengkap..."
fi

if ! command -v dpkg-deb >/dev/null 2>&1; then
    echo "GALAT: dpkg-deb tidak ditemukan. Jalankan skrip ini pada host Linux Debian/Ubuntu atau di dalam container Docker." >&2
    exit 1
fi

write_postinst() {
    local debian_dir="$1"
    cat <<'EOF' > "${debian_dir}/postinst"
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications || true
fi
if command -v update-mime-database >/dev/null 2>&1; then
    update-mime-database /usr/share/mime || true
fi
exit 0
EOF
    chmod 0755 "${debian_dir}/postinst"
}

package_description() {
    case "$1" in
        allbase-setup) echo "Asisten penyiapan awal 1-klik profil ALLBASE OS (Slint 1.19)" ;;
        allbase-adaptive) echo "Daemon pemantau memori adaptif ALLBASE OS (< 5 MB RAM)" ;;
        allbase-control) echo "Pusat Kontrol cepat bergaya iOS untuk ALLBASE OS" ;;
        allbase-settings) echo "Jendela Pengaturan terpadu 9 kategori untuk ALLBASE OS" ;;
        allbase-installer) echo "Pemasang aplikasi ramah awam (.deb & .AppImage) ALLBASE OS" ;;
        allbase-monitor) echo "Pemantau sistem & grafik performa 60 detik ALLBASE OS" ;;
        allbase-update) echo "Pembaruan keamanan, Timeshift, dan perbaikan otomatis ALLBASE OS" ;;
        allbase-exe-helper) echo "Asisten pintar berkas Windows (.exe) untuk ALLBASE OS" ;;
        *) echo "Utilitas sistem ALLBASE OS" ;;
    esac
}

package_depends() {
    case "$1" in
        allbase-setup) echo "libc6, polkitd, mate-polkit, apt" ;;
        allbase-adaptive) echo "libc6, picom, dbus" ;;
        allbase-control) echo "libc6, wireplumber | pulseaudio-utils, brightnessctl, dbus" ;;
        allbase-settings) echo "libc6, x11-xserver-utils, cups-client, network-manager" ;;
        allbase-installer) echo "libc6, polkitd, apt, dpkg, desktop-file-utils, shared-mime-info" ;;
        allbase-monitor) echo "libc6" ;;
        allbase-update) echo "libc6, polkitd, apt, dpkg, timeshift" ;;
        allbase-exe-helper) echo "libc6, polkitd, apt, desktop-file-utils, shared-mime-info" ;;
        *) echo "libc6" ;;
    esac
}

build_one_deb() {
    local pkg="$1"
    local bin_path="${SUITE_DIR}/target/release/${pkg}"

    if [ ! -f "$bin_path" ]; then
        echo "GALAT: Binary rilis tidak ditemukan: ${bin_path}" >&2
        exit 1
    fi

    # Jika cargo-deb terpasang dan crate sudah punya metadata [package.metadata.deb], pakai cargo-deb;
    # selain itu gunakan staging dpkg-deb deterministik agar seluruh aset (.desktop, Polkit, systemd, profiles) selalu ikut terpaket.
    if [ "$USE_CARGO_DEB" = "1" ] && grep -q '\[package\.metadata\.deb\]' "${SUITE_DIR}/crates/${pkg}/Cargo.toml"; then
        cargo deb -p "$pkg" --no-build --output "${DIST_DIR}/${pkg}_${VERSION}_${ARCH}.deb"
        return 0
    fi

    local stage="${STAGE_ROOT}/${pkg}"
    mkdir -p "${stage}/DEBIAN" "${stage}/usr/bin"
    install -m 0755 "$bin_path" "${stage}/usr/bin/${pkg}"

    # Paket spesifik aset & konfigurasi sistem
    case "$pkg" in
        allbase-setup)
            mkdir -p "${stage}/etc/xdg/autostart" "${stage}/usr/share/allbase/profiles"
            install -m 0644 "${SUITE_DIR}/packaging/allbase-setup.desktop" "${stage}/etc/xdg/autostart/allbase-setup.desktop"
            install -m 0644 "${SUITE_DIR}/profiles/"*.toml "${stage}/usr/share/allbase/profiles/"
            ;;
        allbase-adaptive)
            mkdir -p "${stage}/usr/lib/systemd/user/graphical-session.target.wants"
            install -m 0644 "${SUITE_DIR}/packaging/allbase-adaptive.service" "${stage}/usr/lib/systemd/user/allbase-adaptive.service"
            ln -sf "../allbase-adaptive.service" "${stage}/usr/lib/systemd/user/graphical-session.target.wants/allbase-adaptive.service"
            ;;
        allbase-control)
            mkdir -p "${stage}/usr/share/applications"
            install -m 0644 "${SUITE_DIR}/packaging/allbase-control.desktop" "${stage}/usr/share/applications/allbase-control.desktop"
            ;;
        allbase-settings)
            mkdir -p "${stage}/usr/share/applications"
            install -m 0644 "${SUITE_DIR}/packaging/allbase-settings.desktop" "${stage}/usr/share/applications/allbase-settings.desktop"
            ;;
        allbase-installer)
            mkdir -p "${stage}/usr/share/applications" "${stage}/usr/share/polkit-1/actions" "${stage}/usr/libexec/allbase"
            install -m 0644 "${SUITE_DIR}/packaging/allbase-installer.desktop" "${stage}/usr/share/applications/allbase-installer.desktop"
            install -m 0644 "${SUITE_DIR}/polkit/id.my.allbase.policy" "${stage}/usr/share/polkit-1/actions/id.my.allbase.policy"
            if [ -f "${SUITE_DIR}/target/release/allbase-pkg-helper" ]; then
                install -m 0755 "${SUITE_DIR}/target/release/allbase-pkg-helper" "${stage}/usr/libexec/allbase/allbase-pkg-helper"
            fi
            ;;
        allbase-monitor)
            mkdir -p "${stage}/usr/share/applications"
            install -m 0644 "${SUITE_DIR}/packaging/allbase-monitor.desktop" "${stage}/usr/share/applications/allbase-monitor.desktop"
            ;;
        allbase-update)
            mkdir -p "${stage}/usr/share/applications"
            install -m 0644 "${SUITE_DIR}/packaging/allbase-update.desktop" "${stage}/usr/share/applications/allbase-update.desktop"
            ;;
        allbase-exe-helper)
            mkdir -p "${stage}/usr/share/applications"
            install -m 0644 "${SUITE_DIR}/packaging/allbase-exe-helper.desktop" "${stage}/usr/share/applications/allbase-exe-helper.desktop"
            ;;
    esac

    local installed_kb
    installed_kb="$(du -sk "$stage" | awk '{print $1}')"

    cat <<EOF > "${stage}/DEBIAN/control"
Package: ${pkg}
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${ARCH}
Installed-Size: ${installed_kb}
Maintainer: ALLBASE OS Contributors <maintainers@allbase-os.org>
Depends: $(package_depends "$pkg")
Description: $(package_description "$pkg")
 Bagian dari suite sistem ALLBASE OS Lite berbasis Rust & Slint 1.19.
EOF
    chmod 0644 "${stage}/DEBIAN/control"

    write_postinst "${stage}/DEBIAN"

    local out_deb="${DIST_DIR}/${pkg}_${VERSION}_${ARCH}.deb"
    dpkg-deb --build --root-owner-group "$stage" "$out_deb" >/dev/null
    echo "  OK .deb: ${out_deb}"
}

echo "==> Mengemas ${#BINARIES[@]} paket .deb ALLBASE Suite..."
for bin in "${BINARIES[@]}"; do
    build_one_deb "$bin"
done

if [ "$SYNC_TO_ISO" = "1" ]; then
    echo "==> Menyinkronkan paket .deb ke ${ISO_PKG_DIR}..."
    mkdir -p "$ISO_PKG_DIR"
    rm -f "${ISO_PKG_DIR}"/allbase-*_"${ARCH}".deb
    cp -f "${DIST_DIR}"/allbase-*.deb "${ISO_PKG_DIR}/"
    ls -lh "${ISO_PKG_DIR}"/allbase-*.deb
fi

echo "==> Selesai. Seluruh paket .deb tersedia di ${DIST_DIR}."
