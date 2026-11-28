#!/usr/bin/env bash
# ==============================================================================
# Arch macOS Upgrade & Recovery Toolkit v2.0 - Isolated Dependency Builder
# ==============================================================================
# Builds only the scoped libimobiledevice stack in isolated builds/ directories
# WITHOUT root privileges. Records upstream URLs, commit hashes, and build logs.
set -euo pipefail

TOOLKIT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SRC_DIR="${TOOLKIT_ROOT}/builds/src"
PREFIX_DIR="${TOOLKIT_ROOT}/builds/prefix"
LOG_DIR="${TOOLKIT_ROOT}/logs"
REPORT_FILE="${TOOLKIT_ROOT}/reports/dependency_build_report.md"

UPSTREAM_ORG="https://github.com/libimobiledevice"
REPOS=(
  "libplist"
  "libimobiledevice-glue"
  "libtatsu"
  "libusbmuxd"
  "libimobiledevice"
  "libirecovery"
  "idevicerestore"
)

DRY_RUN="false"
while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run) DRY_RUN="true"; shift ;;
    -h|--help)
      echo "Usage: build_deps.sh [--dry-run]"
      exit 0
      ;;
    *)
      echo "[BLOCKED] Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

if [[ "${EUID}" -eq 0 ]]; then
  echo "[BLOCKED] Refusing to run source build as root. Run as a regular user." >&2
  exit 1
fi

mkdir -p "${SRC_DIR}" "${PREFIX_DIR}" "${LOG_DIR}" "${TOOLKIT_ROOT}/reports"
BUILD_LOG="${LOG_DIR}/build_deps_$(date '+%Y%m%d_%H%M%S').log"

if [[ "${DRY_RUN}" == "true" ]]; then
  echo "[DRY-RUN] Isolated prefix: ${PREFIX_DIR}"
  for repo in "${REPOS[@]}"; do
    echo "[DRY-RUN] Would clone/update ${UPSTREAM_ORG}/${repo}.git -> ${SRC_DIR}/${repo}"
    echo "[DRY-RUN] Would configure --prefix=${PREFIX_DIR} && make -j\$(nproc) && make install"
  done
  exit 0
fi

cat > "${REPORT_FILE}" <<EOF
# Dependency Build Report

- Generated: $(date -Iseconds)
- Prefix: \`${PREFIX_DIR}\`
- Build Log: \`${BUILD_LOG}\`

| Repository | Upstream URL | Commit | Status |
|---|---|---|---|
EOF

for repo in "${REPOS[@]}"; do
  url="${UPSTREAM_ORG}/${repo}.git"
  dir="${SRC_DIR}/${repo}"
  if [[ -d "${dir}/.git" ]]; then
    git -C "${dir}" fetch --depth 1 origin >> "${BUILD_LOG}" 2>&1
    git -C "${dir}" reset --hard FETCH_HEAD >> "${BUILD_LOG}" 2>&1
  else
    git clone --depth 1 "${url}" "${dir}" >> "${BUILD_LOG}" 2>&1
  fi
  commit="$(git -C "${dir}" rev-parse HEAD)"
  flags=("--prefix=${PREFIX_DIR}")
  [[ "${repo}" == "libplist" || "${repo}" == "libimobiledevice" ]] && flags+=("--without-cython")
  (
    cd "${dir}"
    PKG_CONFIG_PATH="${PREFIX_DIR}/lib/pkgconfig:${PREFIX_DIR}/lib64/pkgconfig:/usr/local/lib/pkgconfig:/usr/lib/pkgconfig" \
    CFLAGS="-I${PREFIX_DIR}/include" \
    LDFLAGS="-L${PREFIX_DIR}/lib -Wl,-rpath,${PREFIX_DIR}/lib" \
      ./autogen.sh "${flags[@]}"
    make -j"$(nproc)"
    make install
  ) >> "${BUILD_LOG}" 2>&1
  printf '| `%s` | `%s` | `%s` | Built |\n' "${repo}" "${url}" "${commit:0:12}" >> "${REPORT_FILE}"
done

echo "[VERIFIED] Isolated build complete. Report: ${REPORT_FILE} | Log: ${BUILD_LOG}"
