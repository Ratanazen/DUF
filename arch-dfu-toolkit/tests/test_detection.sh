#!/usr/bin/env bash
# ==============================================================================
# Arch Linux DFU Restore Toolkit v1.0 - Automated Verification Test Suite
# ==============================================================================
# Tests all core modules safely without touching any real Mac hardware.
set -euo pipefail

TOOLKIT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=../lib/safety.sh
source "${TOOLKIT_ROOT}/lib/safety.sh"

PASS_COUNT=0
FAIL_COUNT=0
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "${TMP_DIR}"' EXIT

pass() {
  PASS_COUNT=$((PASS_COUNT + 1))
  printf '[PASS] %s\n' "$1"
}

fail() {
  FAIL_COUNT=$((FAIL_COUNT + 1))
  printf '[FAIL] %s\n' "$1" >&2
}

assert_eq() {
  local expected="$1"
  local actual="$2"
  local desc="$3"
  if [[ "${expected}" == "${actual}" ]]; then
    pass "${desc}"
  else
    fail "${desc} (expected='${expected}', actual='${actual}')"
  fi
}

log_section "RUNNING AUTOMATED TEST SUITE (HARDWARE-FREE)"

# ------------------------------------------------------------------------------
# Test 1: Arch Linux Detection
# ------------------------------------------------------------------------------
cat > "${TMP_DIR}/os_arch" <<'EOF'
NAME="Arch Linux"
ID=arch
EOF
cat > "${TMP_DIR}/os_ubuntu" <<'EOF'
NAME="Ubuntu"
ID=ubuntu
EOF

if is_arch_linux "${TMP_DIR}/os_arch"; then
  pass "Arch Linux detection succeeds on ID=arch"
else
  fail "Arch Linux detection failed on ID=arch"
fi

if ! is_arch_linux "${TMP_DIR}/os_ubuntu"; then
  pass "Arch Linux detection rejects non-Arch ID=ubuntu"
else
  fail "Arch Linux detection falsely accepted ID=ubuntu"
fi

# ------------------------------------------------------------------------------
# Test 2: Dependency Detection
# ------------------------------------------------------------------------------
if has_cmd bash && has_cmd python3 && has_cmd git; then
  pass "Core dependency detection (bash, python3, git)"
else
  fail "Core dependency detection failed"
fi

if ! has_cmd "__nonexistent_toolkit_binary_xyz__"; then
  pass "Missing dependency correctly detected"
else
  fail "Missing dependency falsely reported present"
fi

# ------------------------------------------------------------------------------
# Test 3: USB Detection (Mocked Fixtures)
# ------------------------------------------------------------------------------
cat > "${TMP_DIR}/lsusb_none" <<'EOF'
Bus 001 Device 001: ID 1d6b:0002 Linux Foundation 2.0 root hub
EOF

cat > "${TMP_DIR}/lsusb_dfu" <<'EOF'
Bus 001 Device 001: ID 1d6b:0002 Linux Foundation 2.0 root hub
Bus 002 Device 007: ID 05ac:1227 Apple, Inc. Mobile Device (DFU Mode)
EOF

rc=0
TOOLKIT_LSUSB_FIXTURE="${TMP_DIR}/lsusb_none" "${TOOLKIT_ROOT}/scripts/detect_usb.sh" >/dev/null 2>&1 || rc=$?
assert_eq "2" "${rc}" "USB detection returns ERR_USB_001 (exit 2) when no Apple device present"

rc=0
TOOLKIT_LSUSB_FIXTURE="${TMP_DIR}/lsusb_dfu" "${TOOLKIT_ROOT}/scripts/detect_usb.sh" >/dev/null 2>&1 || rc=$?
assert_eq "0" "${rc}" "USB detection succeeds when Apple DFU device (05ac:1227) is present"

# ------------------------------------------------------------------------------
# Test 4: DFU Detection & Unsupported Hardware Rejection
# ------------------------------------------------------------------------------
cat > "${TMP_DIR}/irec_macmini" <<'EOF'
CPID: 0x8103
BDID: 0x22
ECID: 0x0011223344556677
PRODUCT: Macmini9,1
NAME: Mac mini (M1, 2020)
MODE: DFU
EOF

cat > "${TMP_DIR}/irec_iphone" <<'EOF'
CPID: 0x8110
BDID: 0x0e
ECID: 0x0099887766554433
PRODUCT: iPhone14,5
NAME: iPhone 13
MODE: DFU
EOF

rc=0
out="$(TOOLKIT_LSUSB_FIXTURE="${TMP_DIR}/lsusb_dfu" TOOLKIT_IRECOVERY_FIXTURE="${TMP_DIR}/irec_macmini" \
  "${TOOLKIT_ROOT}/scripts/detect_dfu.sh" 2>&1)" || rc=$?
assert_eq "0" "${rc}" "DFU detection verifies exact Macmini9,1 target"

rc=0
out_iphone="$(TOOLKIT_LSUSB_FIXTURE="${TMP_DIR}/lsusb_dfu" TOOLKIT_IRECOVERY_FIXTURE="${TMP_DIR}/irec_iphone" \
  "${TOOLKIT_ROOT}/scripts/detect_dfu.sh" 2>&1)" || rc=$?
assert_eq "4" "${rc}" "DFU detection rejects unsupported hardware (iPhone14,5) with exit 4"

if printf '%s' "${out_iphone}" | grep -q "ERR_TARGET_001"; then
  pass "Unsupported hardware emits structured error code ERR_TARGET_001"
else
  fail "Unsupported hardware did not emit ERR_TARGET_001"
fi

# ------------------------------------------------------------------------------
# Test 5: IPSW Validation (Valid Mock, Mismatched Model, Corrupt File, Missing)
# ------------------------------------------------------------------------------
python3 - "${TMP_DIR}" <<'PYEOF'
import os, plistlib, sys, zipfile

tmp = sys.argv[1]

# Valid Macmini9,1 mock IPSW
valid_manifest = {
    "ProductVersion": "15.1",
    "ProductBuildVersion": "24B83",
    "SupportedProductTypes": ["Macmini9,1", "MacBookPro17,1"],
    "BuildIdentities": [
        {"Info": {"DeviceClass": "j274ap", "RestoreBehavior": "Erase"}}
    ],
}
with zipfile.ZipFile(os.path.join(tmp, "valid_macmini.ipsw"), "w") as zf:
    zf.writestr("BuildManifest.plist", plistlib.dumps(valid_manifest))

# Mismatched iPhone-only mock IPSW
wrong_manifest = {
    "ProductVersion": "18.1",
    "ProductBuildVersion": "22B83",
    "SupportedProductTypes": ["iPhone16,1"],
    "BuildIdentities": [
        {"Info": {"DeviceClass": "d83ap", "RestoreBehavior": "Erase"}}
    ],
}
with zipfile.ZipFile(os.path.join(tmp, "wrong_iphone.ipsw"), "w") as zf:
    zf.writestr("BuildManifest.plist", plistlib.dumps(wrong_manifest))

# Corrupt / non-zip file named .ipsw (filename spoofing test)
with open(os.path.join(tmp, "UniversalMac_15.1_fake.ipsw"), "wb") as f:
    f.write(b"NOT A REAL ZIP ARCHIVE")
PYEOF

rc=0
"${TOOLKIT_ROOT}/scripts/validate_ipsw.sh" --allow-small-test "${TMP_DIR}/valid_macmini.ipsw" >/dev/null 2>&1 || rc=$?
assert_eq "0" "${rc}" "IPSW validation accepts valid Macmini9,1 BuildManifest.plist"

rc=0
"${TOOLKIT_ROOT}/scripts/validate_ipsw.sh" --allow-small-test "${TMP_DIR}/wrong_iphone.ipsw" >/dev/null 2>&1 || rc=$?
assert_eq "2" "${rc}" "IPSW validation rejects non-Macmini9,1 IPSW (exit 2)"

rc=0
"${TOOLKIT_ROOT}/scripts/validate_ipsw.sh" --allow-small-test "${TMP_DIR}/UniversalMac_15.1_fake.ipsw" >/dev/null 2>&1 || rc=$?
assert_eq "1" "${rc}" "IPSW validation rejects corrupt/spoofed filename IPSW (exit 1)"

rc=0
"${TOOLKIT_ROOT}/scripts/validate_ipsw.sh" "${TMP_DIR}/does_not_exist.ipsw" >/dev/null 2>&1 || rc=$?
assert_eq "1" "${rc}" "IPSW validation rejects missing file (exit 1)"

# ------------------------------------------------------------------------------
# Test 6: Restore Confirmation & 6-Gate Safety Enforcement
# ------------------------------------------------------------------------------
if verify_restore_confirmation_phrase "ERASE AND RESTORE MAC"; then
  pass "Restore confirmation accepts exact phrase 'ERASE AND RESTORE MAC'"
else
  fail "Restore confirmation rejected valid exact phrase"
fi

if ! verify_restore_confirmation_phrase "erase and restore mac"; then
  pass "Restore confirmation rejects lowercase phrase"
else
  fail "Restore confirmation falsely accepted lowercase phrase"
fi

if ! verify_restore_confirmation_phrase "yes"; then
  pass "Restore confirmation rejects weak 'yes' confirmation"
else
  fail "Restore confirmation falsely accepted 'yes'"
fi

rc=0
evaluate_restore_gates "Macmini9,1" "true" "true" "true" "true" "ERASE AND RESTORE MAC" >/dev/null 2>&1 || rc=$?
assert_eq "0" "${rc}" "All 6 restore safety gates pass when every requirement is satisfied"

rc=0
evaluate_restore_gates "iPhone14,5" "true" "true" "true" "true" "ERASE AND RESTORE MAC" >/dev/null 2>&1 || rc=$?
assert_eq "1" "${rc}" "Restore safety gate blocks mismatched model"

rc=0
evaluate_restore_gates "Macmini9,1" "false" "true" "true" "true" "ERASE AND RESTORE MAC" >/dev/null 2>&1 || rc=$?
assert_eq "1" "${rc}" "Restore safety gate blocks when upstream support is unverified"

rc=0
evaluate_restore_gates "Macmini9,1" "true" "true" "true" "false" "ERASE AND RESTORE MAC" >/dev/null 2>&1 || rc=$?
assert_eq "1" "${rc}" "Restore safety gate blocks when user backup is not confirmed"

# ------------------------------------------------------------------------------
# Test 7: Structured Error Handling Format
# ------------------------------------------------------------------------------
err_out="$(report_error "ERR_TEST_001" "Synthetic failure" "echo test" "Run recovery" 2>&1)"
if printf '%s' "${err_out}" | grep -q "ERR_TEST_001" \
  && printf '%s' "${err_out}" | grep -q "Cause:" \
  && printf '%s' "${err_out}" | grep -q "Diagnostic Command:" \
  && printf '%s' "${err_out}" | grep -q "Safe Recovery:"; then
  pass "Structured error handler includes Code, Cause, Diagnostic Command, and Safe Recovery"
else
  fail "Structured error handler output missing required fields"
fi

# ------------------------------------------------------------------------------
# Test 8: Dry-Run Mode on Launcher & Build Script
# ------------------------------------------------------------------------------
rc=0
"${TOOLKIT_ROOT}/toolkit.sh" --dry-run --non-interactive --action 3 >/dev/null 2>&1 || rc=$?
assert_eq "0" "${rc}" "toolkit.sh --dry-run --action 3 completes safely without modifying system"

printf '\n============================================================\n'
printf ' TEST SUMMARY: %d passed, %d failed\n' "${PASS_COUNT}" "${FAIL_COUNT}"
printf '============================================================\n'

if (( FAIL_COUNT > 0 )); then
  exit 1
fi
exit 0
