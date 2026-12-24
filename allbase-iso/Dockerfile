# ALLBASE OS Lite Alpha 0 — Debian 13.8 (Trixie, amd64) ISO Builder Image
# Dijalankan dengan `--privileged` karena `live-build` memerlukan chroot, mount, dan loop device.

FROM debian:trixie

ENV DEBIAN_FRONTEND=noninteractive \
    LANG=C.UTF-8 \
    LC_ALL=C.UTF-8

RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        live-build \
        debootstrap \
        squashfs-tools \
        xorriso \
        isolinux \
        syslinux-common \
        grub-pc-bin \
        grub-efi-amd64-bin \
        mtools \
        dosfstools \
        ca-certificates \
        curl \
        python3 \
        libxml2-utils \
        shellcheck \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /build

CMD ["/bin/bash", "/build/scripts/build.sh"]
