# SPDX-License-Identifier: GPL-2.0-only
{ OVMF
, sevenos
, qemu
, writeShellApplication
, zstd
, diskImg
}:
writeShellApplication {
  name = "run-sevenos-vm";
  runtimeInputs = [ qemu zstd ];
  text = ''
    QEMU_NET_OPTS="''${QEMU_NET_OPTS:-""}"
    SEVENOS_IMG="''${SEVENOS_IMG:-"./sevenos.img"}"

    if [ ! -f "$SEVENOS_IMG" ]; then
      # We need a decompressed the disk image
      zstd -d "$(readlink -f ${diskImg.images}/image.raw.zst)" -o "$SEVENOS_IMG"
    else
      echo "Re-use existing IMG file (./sevenos.img). Delete it to clean up the existing state."
    fi

    # According to the tmpfs documentation (see https://www.kernel.org/doc/Documentation/filesystems/tmpfs.txt),
    # the size of the tmpfs instance by default is half of a physical RAM without swap. Therefore,
    # in order to run a live SeVEnOS image with tmpfs root (volatileRoot) on QEMU and provide enough 
    # memory for root partition to start an Ubuntu guest VM, the RAM for QEMU was decided to be 12Gb.
    QEMU_RAM=12G 

    qemu-system-x86_64 \
      -nographic \
      -enable-kvm \
      -cpu host \
      -machine q35 \
      -netdev user,id=net0,"$QEMU_NET_OPTS" \
      -device virtio-net-pci,netdev=net0 \
      -drive if=pflash,format=raw,unit=0,readonly=on,file="${OVMF.fd}/FV/OVMF_CODE.fd" \
      -m "$QEMU_RAM" \
      -smp 4 \
      -boot order=d \
      -device qemu-xhci \
      -blockdev driver=raw,read-only=on,node-name=usbstick,file.driver=file,file.filename="$SEVENOS_IMG" \
      -device usb-storage,drive=usbstick \
  '';
}
