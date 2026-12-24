IMAGE_NAME ?= allbase-iso-builder:trixie
BOOT_MODE ?= bios
QEMU_RAM_MB ?= 2048
QEMU_VCPUS ?= 2

.PHONY: help check docker-build build clean qemu-test qemu-test-uefi

help:
	@echo "Target tersedia untuk ALLBASE Lite Alpha 0 (Debian 13.8 Trixie, amd64):"
	@echo "  make check          - Validasi statis skrip (bash -n, shellcheck), XML, JSON, & daftar paket"
	@echo "  make docker-build   - Bangun image Docker live-build berbasis debian:trixie"
	@echo "  make build          - Bangun ISO di dalam container Docker (--privileged)"
	@echo "  make clean          - Bersihkan cache live-build dan artefak output sementara"
	@echo "  make qemu-test      - Uji boot ISO di QEMU (RAM 2048 MB, 2 vCPU; BOOT_MODE=bios|uefi)"
	@echo "  make qemu-test-uefi - Uji boot ISO di QEMU mode UEFI (OVMF)"

check:
	./scripts/check.sh

docker-build:
	docker build -t $(IMAGE_NAME) -f Dockerfile .

build:
	ALLBASE_BUILDER_IMAGE=$(IMAGE_NAME) ./scripts/build.sh

clean:
	@if command -v docker >/dev/null 2>&1 && docker image inspect $(IMAGE_NAME) >/dev/null 2>&1; then \
		docker run --rm --privileged -v "$(CURDIR):/build" -w /build $(IMAGE_NAME) lb clean --purge; \
	else \
		rm -rf .build cache chroot binary live-image-* binary.* output/build.log; \
	fi
	@echo "Pembersihan selesai."

qemu-test:
	BOOT_MODE=$(BOOT_MODE) QEMU_RAM_MB=$(QEMU_RAM_MB) QEMU_VCPUS=$(QEMU_VCPUS) ./scripts/qemu-test.sh

qemu-test-uefi:
	BOOT_MODE=uefi QEMU_RAM_MB=$(QEMU_RAM_MB) QEMU_VCPUS=$(QEMU_VCPUS) ./scripts/qemu-test.sh
