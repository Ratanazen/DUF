# DFU Studio — Open-Source Linux libimobiledevice Diagnostic Container (Fedora)
#
# Strictly open-source Linux tooling (Fedora + libimobiledevice / libirecovery / usbmuxd / usbutils).
# Does NOT contain macOS, Apple proprietary binaries, or Activation Lock bypass tools.
# Defaults to read-only diagnostics (`lsusb`, `irecovery -q`, `idevicerestore --version`).

FROM fedora:rawhide

RUN dnf -y install \
      idevicerestore \
      libirecovery \
      libimobiledevice-utils \
      usbmuxd \
      usbutils \
      iproute \
      && dnf clean all

WORKDIR /workspace

# Default entrypoint runs strictly read-only diagnostic inspection (never flashes or erases automatically)
CMD ["/bin/bash", "-c", "echo '=== DFU Studio Linux Diagnostic Container (Read-Only Default) ==='; lsusb | grep -i apple || echo 'No Apple USB device detected'; irecovery -q || echo 'No DFU/Recovery device responded to irecovery -q'; idevicerestore --version || true"]
