#!/usr/bin/env bash
# ==============================================================================
# Arch Linux DFU Restore Toolkit v1.0 - IPSW Validator (Read-Only)
# ==============================================================================
# Validates existence, file size, ZIP integrity, BuildManifest.plist metadata,
# ProductVersion, ProductBuildVersion, and target compatibility (Macmini9,1).
# Never modifies IPSW files and never accepts an IPSW based on filename alone.
set -euo pipefail

TOOLKIT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=../lib/functions.sh
source "${TOOLKIT_ROOT}/lib/functions.sh"

ensure_toolkit_dirs

TARGET_MODEL="${TARGET_PRODUCT_TYPE}"
TARGET_BOARD="${TARGET_BOARD_CONFIG}"
MIN_SIZE="${MIN_IPSW_SIZE_BYTES}"
SKIP_SIZE_CHECK="false"

usage() {
  cat <<'EOF'
Usage: validate_ipsw.sh [OPTIONS] <path_to_ipsw>

Options:
  --target MODEL      Override target product type (default: Macmini9,1)
  --board BOARD       Override target board config (default: j274ap)
  --allow-small-test  Skip the 5 GiB minimum size threshold (for synthetic unit tests only)
  -h, --help          Show this help message.
EOF
}

IPSW_PATH=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --target)
      TARGET_MODEL="${2:?Missing model argument}"
      shift 2
      ;;
    --board)
      TARGET_BOARD="${2:?Missing board argument}"
      shift 2
      ;;
    --allow-small-test)
      SKIP_SIZE_CHECK="true"
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    -*)
      report_error "ERR_ARG_003" "Unknown option: $1" "validate_ipsw.sh --help" "Pass valid options."
      exit 1
      ;;
    *)
      IPSW_PATH="$1"
      shift
      ;;
  esac
done

main() {
  log_section "IPSW FILE VALIDATION (READ-ONLY)"

  if [[ -z "${IPSW_PATH}" ]]; then
    report_error \
      "ERR_IPSW_001" \
      "No IPSW file path supplied." \
      "\"${TOOLKIT_ROOT}/scripts/validate_ipsw.sh\" /path/to/UniversalMac_*.ipsw" \
      "Provide the path to a downloaded Apple macOS Universal IPSW file."
    exit 1
  fi

  if [[ ! -f "${IPSW_PATH}" || ! -r "${IPSW_PATH}" ]]; then
    report_error \
      "ERR_IPSW_002" \
      "IPSW file does not exist or is not readable: ${IPSW_PATH}" \
      "ls -la \"${IPSW_PATH}\"" \
      "Verify the file path and read permissions."
    exit 1
  fi

  local fsize
  fsize="$(stat -c%s "${IPSW_PATH}")"
  log_info "File: ${IPSW_PATH}"
  log_info "Size: ${fsize} bytes ($(format_bytes "${fsize}"))"

  if (( fsize == 0 )); then
    report_error \
      "ERR_IPSW_003" \
      "IPSW file is empty (0 bytes) — incomplete or failed download." \
      "stat \"${IPSW_PATH}\"" \
      "Re-download the official macOS Universal IPSW from Apple's CDN."
    exit 1
  fi

  if [[ "${SKIP_SIZE_CHECK}" != "true" ]] && (( fsize < MIN_SIZE )); then
    report_error \
      "ERR_IPSW_004" \
      "IPSW file size ($(format_bytes "${fsize}")) is below minimum expected macOS Universal IPSW threshold ($(format_bytes "${MIN_SIZE}")). Likely truncated or non-macOS IPSW." \
      "ls -lh \"${IPSW_PATH}\"" \
      "Verify the download completed fully and that this is a macOS Universal IPSW, not an iOS IPSW or partial download."
    exit 1
  fi

  if ! has_cmd python3; then
    report_error \
      "ERR_DEP_004" \
      "python3 is required for safe, read-only IPSW ZIP & plist inspection." \
      "command -v python3" \
      "Install python via scripts/install_dependencies.sh."
    exit 1
  fi

  log_info "Inspecting ZIP archive integrity and BuildManifest.plist (read-only)..."

  local py_rc=0
  python3 - "${IPSW_PATH}" "${TARGET_MODEL}" "${TARGET_BOARD}" <<'PYEOF' || py_rc=$?
import plistlib
import sys
import zipfile

ipsw_path = sys.argv[1]
target_model = sys.argv[2]
target_board = sys.argv[3]

if not zipfile.is_zipfile(ipsw_path):
    print("FAIL:NOT_ZIP:File is not a valid ZIP/IPSW archive.", file=sys.stderr)
    sys.exit(10)

try:
    with zipfile.ZipFile(ipsw_path, "r") as zf:
        bad_member = zf.testzip()
        if bad_member is not None:
            print(f"FAIL:CORRUPT_ZIP:CRC/archive corruption detected in member '{bad_member}'.", file=sys.stderr)
            sys.exit(11)

        names = set(zf.namelist())
        if "BuildManifest.plist" not in names:
            print("FAIL:NO_MANIFEST:BuildManifest.plist missing from IPSW archive.", file=sys.stderr)
            sys.exit(12)

        with zf.open("BuildManifest.plist", "r") as mf:
            manifest = plistlib.load(mf)
except zipfile.BadZipFile as exc:
    print(f"FAIL:BAD_ZIP:{exc}", file=sys.stderr)
    sys.exit(10)
except Exception as exc:
    print(f"FAIL:PLIST_PARSE:{exc}", file=sys.stderr)
    sys.exit(13)

product_version = manifest.get("ProductVersion", "UNKNOWN")
build_version = manifest.get("ProductBuildVersion", "UNKNOWN")
supported_types = manifest.get("SupportedProductTypes", [])
identities = manifest.get("BuildIdentities", [])

board_configs = set()
restore_behaviors = set()
for ident in identities:
    info = ident.get("Info", {})
    bc = info.get("DeviceClass")
    if bc:
        board_configs.add(bc)
    rb = info.get("RestoreBehavior")
    if rb:
        restore_behaviors.add(rb)

print(f"ProductVersion        : {product_version}")
print(f"ProductBuildVersion   : {build_version}")
print(f"SupportedProductTypes : {', '.join(supported_types) if supported_types else 'NONE'}")
print(f"BoardConfigs Found    : {', '.join(sorted(board_configs)) if board_configs else 'NONE'}")
print(f"RestoreBehaviors      : {', '.join(sorted(restore_behaviors)) if restore_behaviors else 'NONE'}")

model_match = target_model in supported_types
board_match = (not board_configs) or (target_board in board_configs)

if not model_match:
    print(
        f"FAIL:MODEL_MISMATCH:Target '{target_model}' not listed in SupportedProductTypes.",
        file=sys.stderr,
    )
    sys.exit(20)

if not board_match:
    print(
        f"FAIL:BOARD_MISMATCH:Target board '{target_board}' not found in BuildIdentities.",
        file=sys.stderr,
    )
    sys.exit(21)

print("VALIDATION_RESULT=COMPATIBLE")
PYEOF

  case "${py_rc}" in
    0)
      log_ok "IPSW archive integrity and ${TARGET_MODEL} (${TARGET_BOARD}) compatibility VERIFIED."
      ;;
    10|11)
      report_error \
        "ERR_IPSW_005" \
        "IPSW archive is corrupt, truncated, or not a valid ZIP file." \
        "unzip -t \"${IPSW_PATH}\"" \
        "Re-download the IPSW file completely and verify its SHA-256 checksum."
      exit 1
      ;;
    12|13)
      report_error \
        "ERR_IPSW_006" \
        "IPSW is missing a valid BuildManifest.plist." \
        "unzip -l \"${IPSW_PATH}\" | grep BuildManifest.plist" \
        "Ensure the file is an authentic Apple macOS Universal IPSW (not a .pkg or .dmg renamed to .ipsw)."
      exit 1
      ;;
    20|21)
      report_error \
        "ERR_IPSW_007" \
        "IPSW is NOT compatible with target ${TARGET_MODEL} (${TARGET_BOARD})." \
        "\"${TOOLKIT_ROOT}/scripts/validate_ipsw.sh\" \"${IPSW_PATH}\"" \
        "Download an official Apple Silicon UniversalMac IPSW that explicitly lists ${TARGET_MODEL}."
      exit 2
      ;;
    *)
      report_error \
        "ERR_IPSW_099" \
        "Unexpected error during IPSW validation (exit code ${py_rc})." \
        "unzip -t \"${IPSW_PATH}\"" \
        "Inspect ${TOOLKIT_LOG_FILE} for details."
      exit 1
      ;;
  esac
}

main
