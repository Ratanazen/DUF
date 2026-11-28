# Arch Linux DFU Restore Toolkit — Diagnostic Report

- **Generated**: 2026-11-28T15:06:40+07:00
- **Toolkit Version**: 1.0.0
- **Target**: Apple Silicon Mac mini M1 (2020) (`Macmini9,1`)
- **Log File**: `/home/reny/DUF mac/arch-dfu-toolkit/logs/toolkit_20261128_150640.log`

## 1. System Diagnostics
```text

============================================================
 SYSTEM DIAGNOSTICS (READ-ONLY)
============================================================
[INFO]  Kernel: Linux Reny 7.2.15-arch1-1 #1 SMP PREEMPT_DYNAMIC Tue, 03 Nov 2026 12:37:21 +0000 x86_64 GNU/Linux
[INFO]  Distribution: Arch Linux
[OK]    Verified Arch Linux host environment.
[OK]    CPU Architecture: x86_64

============================================================
 TOOLCHAIN & DEPENDENCY STATUS
============================================================
  bash           [OK]      /usr/bin/bash (GNU bash, version 5.3.20(1)-release (x86_64-pc-linux-gnu))
  python3        [OK]      /usr/bin/python3 (Python 3.14.10)
  git            [OK]      /usr/bin/git (git version 2.56.1)
  gcc            [OK]      /usr/bin/gcc (gcc (GCC) 16.2.1 20260810)
  clang          [OK]      /usr/bin/clang (clang version 23.1.5)
  cmake          [OK]      /usr/bin/cmake (cmake version 4.5.1)
  meson          [OK]      /usr/bin/meson (1.12.1)
  ninja          [OK]      /usr/bin/ninja (1.13.2)
  pkg-config     [OK]      /usr/bin/pkg-config (3.0.11)
  autoconf       [OK]      /usr/bin/autoconf (autoconf (GNU Autoconf) 2.73)
  automake       [OK]      /usr/bin/automake (automake (GNU automake) 1.20)
  libtool        [OK]      /usr/bin/libtool (libtool (GNU libtool) 2.6.2)
  bsdtar         [OK]      /usr/bin/bsdtar (bsdtar 3.8.11 - libarchive 3.8.11 zlib/1.4 liblzma/5.8.4 bz2lib/1.0.8 liblz4/1.11.1 libzstd/1.6.0 libxml2/2.15.4 openssl/4.1.0 libb2/bundled libacl/2.4.0 )
  unzip          [OK]      /usr/bin/unzip (installed)
  lsusb          [OK]      /usr/bin/lsusb (lsusb (usbutils) 020)
  lsblk          [OK]      /usr/bin/lsblk (lsblk from util-linux 2.42.4)
  df             [OK]      /usr/bin/df (df (GNU coreutils) 9.12)
  curl           [OK]      /usr/bin/curl (curl 8.23.0 (x86_64-pc-linux-gnu) libcurl/8.23.0 OpenSSL/4.1.0 zlib/1.4 brotli/1.2.1 zstd/1.6.0 libidn2/2.3.8 libpsl/0.21.5 libssh2/1.11.1 nghttp2/1.71.0 ngtcp2/1.26.0 nghttp3/1.19.0 mit-krb5/1.22.2)

============================================================
 DFU / LIBIMOBILEDEVICE STACK
============================================================
  plistutil        [OK]      /usr/local/bin/plistutil (plistutil 2.8.1)
  irecovery        [OK]      /usr/local/bin/irecovery (irecovery 1.4.0-git-4b50afb (readline))
  idevicerestore   [OK]      /usr/local/bin/idevicerestore (idevicerestore 1.0.0-git-5815eed (libirecovery 1.4.0-git-4b50afb, libtatsu 1.1.1))
[INFO]  Checking pkg-config libraries:
  libplist-2.0               [OK]      v2.8.1
  libimobiledevice-glue-1.0  [OK]      v1.3.3
  libtatsu-1.0               [OK]      v1.1.1
  libusbmuxd-2.0             [OK]      v2.1.1
  libimobiledevice-1.0       [OK]      v1.4.0
  libirecovery-1.0           [OK]      v1.4.0-git-4b50afb
  libusb-1.0                 [OK]      v1.0.30

============================================================
 STORAGE & DISK SPACE (READ-ONLY)
============================================================
Filesystem      Size  Used Avail Use% Mounted on
/dev/nvme0n1p2   46G   31G   14G  70% /
/dev/nvme0n1p4  381G  308G   55G  86% /home
[OK]    Disk space check passed: 55 GiB available (>= 20 GiB required) at /home/reny/DUF mac/arch-dfu-toolkit

============================================================
 LOCAL IPSW DISCOVERY (/home/reny/DUF mac/arch-dfu-toolkit/downloads)
============================================================
[INFO]  No .ipsw files found in /home/reny/DUF mac/arch-dfu-toolkit/downloads.
[OK]    System diagnostics completed (read-only). Log: /home/reny/DUF mac/arch-dfu-toolkit/logs/toolkit_20261128_150640.log
```

## 2. USB Device Detection
```text

============================================================
 USB CONTROLLER & DEVICE DETECTION (READ-ONLY)
============================================================
[INFO]  Connected USB devices:
Bus 001 Device 001: ID 1d6b:0002 Linux Foundation 2.0 root hub
Bus 001 Device 002: ID 05e3:0610 Genesys Logic, Inc. Hub
Bus 001 Device 003: ID 1c7a:0586 LighTuning Technology Inc. ETU905A88-E
Bus 001 Device 004: ID 13d3:3579 IMC Networks Wireless_Device
Bus 002 Device 001: ID 1d6b:0003 Linux Foundation 3.0 root hub
Bus 003 Device 001: ID 1d6b:0002 Linux Foundation 2.0 root hub
Bus 004 Device 001: ID 1d6b:0003 Linux Foundation 3.0 root hub
Bus 005 Device 001: ID 1d6b:0002 Linux Foundation 2.0 root hub
Bus 005 Device 002: ID 13d3:54a1 IMC Networks USB2.0 HD UVC WebCam

============================================================
 USB TOPOLOGY (lsusb -t)
============================================================
/:  Bus 001.Port 001: Dev 001, Class=root_hub, Driver=xhci_hcd/2p, 480M
    |__ Port 002: Dev 002, If 0, Class=Hub, Driver=hub/4p, 480M
        |__ Port 003: Dev 003, If 0, Class=Vendor Specific Class, Driver=[none], 480M
        |__ Port 004: Dev 004, If 0, Class=Wireless, Driver=btusb, 480M
        |__ Port 004: Dev 004, If 1, Class=Wireless, Driver=btusb, 480M
        |__ Port 004: Dev 004, If 2, Class=Wireless, Driver=[none], 480M
/:  Bus 002.Port 001: Dev 001, Class=root_hub, Driver=xhci_hcd/1p, 10000M
/:  Bus 003.Port 001: Dev 001, Class=root_hub, Driver=xhci_hcd/3p, 480M
/:  Bus 004.Port 001: Dev 001, Class=root_hub, Driver=xhci_hcd/2p, 10000M
/:  Bus 005.Port 001: Dev 001, Class=root_hub, Driver=xhci_hcd/1p, 480M
    |__ Port 001: Dev 002, If 0, Class=Video, Driver=uvcvideo, 480M
    |__ Port 001: Dev 002, If 1, Class=Video, Driver=uvcvideo, 480M
    |__ Port 001: Dev 002, If 2, Class=Application Specific Interface, Driver=[none], 480M

============================================================
 APPLE USB DEVICE FILTER (Vendor ID 05ac)
============================================================

[ERROR ERR_USB_001]
  Cause:               No Apple USB devices (Vendor ID 05ac) detected.
  Diagnostic Command:  lsusb | grep -i 05ac
  Safe Recovery:       Connect the Mac mini M1 using a verified data-capable USB-C cable into the leftmost Thunderbolt/USB-C port (nearest Ethernet).

```

## 3. DFU Device Detection
```text

============================================================
 DFU DEVICE DETECTION & MODEL VERIFICATION (READ-ONLY)
============================================================

[ERROR ERR_DFU_001]
  Cause:               No Apple DFU Mode device (05ac:1227) detected on USB.
  Diagnostic Command:  lsusb | grep -i 05ac:1227
  Safe Recovery:       Verify data-capable USB-C cable is plugged into the Mac mini M1 leftmost USB-C port (nearest Ethernet) and enter DFU mode.

```

## 4. Compatibility Check
```text

============================================================
 RESTORE COMPATIBILITY & READINESS CHECK (READ-ONLY)
============================================================
  Host OS                : VERIFIED (Arch Linux x86_64)
  Target Hardware        : Apple Silicon Mac mini M1 (2020) (Macmini9,1 / j274ap / CPID 0x8103)
  idevicerestore         : idevicerestore 1.0.0-git-5815eed (libirecovery 1.4.0-git-4b50afb, libtatsu 1.1.1)
  irecovery              : irecovery 1.4.0-git-4b50afb (readline)
  plistutil              : plistutil 2.8.1
  Macmini9,1 Table Check : VERIFIED IN LIBIRECOVERY (/usr/local/lib/libirecovery-1.0.so)
  DFU USB Device         : NOT CONNECTED
  Available Disk Space   : 55 GiB
  IPSWs in downloads/    : 0
  Mode C (Restore)       : false (safe default: disabled)
[OK]    Compatibility report written to: /home/reny/DUF mac/arch-dfu-toolkit/reports/compatibility_report.md

------------------------------------------------------------
 ACTIVATION LOCK POLICY
 DFU Restore reinstalls firmware and macOS. It does not remove server-side Find My Activation Lock.
 Legitimate recovery options:
  - Previous owner removes the Mac from Find My.
  - Previous owner authenticates with their Apple Account.
  - Apple Support reviews original proof of purchase.
------------------------------------------------------------
```

## 5. Activation Lock Policy

> DFU Restore reinstalls firmware and macOS. It does not remove server-side Find My Activation Lock.

