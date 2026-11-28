#!/usr/bin/env bash
# ==============================================================================
# Arch Linux DFU Restore Toolkit v1.0 - Upstream Source Stack Builder
# ==============================================================================
# Clones verified upstream libimobiledevice repositories into builds/src/
# and builds them in an isolated prefix (builds/prefix) WITHOUT using sudo.
set -euo pipefail

TOOLKIT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=../lib/safety.sh
source "${TOOLKIT_ROOT}/lib/safety.sh"

ensure_toolkit_dirs
configure_build_env

CHECK_ONLY="false"
CLEAN_BUILD="false"

usage() {
  cat <<'EOF'
Usage: build_stack.sh [--check] [--dry-run] [--clean]

Options:
  --check     Verify installed stack and upstream compatibility without building.
  --dry-run   Print clone/configure/make steps without executing them.
  --clean     Remove existing builds/src and builds/prefix before building.
  -h, --help  Show this help message.
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --check)   CHECK_ONLY="true"; shift ;;
    --dry-run) DRY_RUN="true"; shift ;;
    --clean)   CLEAN_BUILD="true"; shift ;;
    -h|--help) usage; exit 0 ;;
    *)
      report_error "ERR_ARG_002" "Unknown argument: $1" "build_stack.sh --help" "Use supported flags only."
      exit 1
      ;;
  esac
done

SRC_DIR="${TOOLKIT_ROOT}/builds/src"
PREFIX_DIR="${TOOLKIT_ROOT}/builds/prefix"
DEP_REPORT="${TOOLKIT_ROOT}/reports/dependency_report.md"

verify_existing_stack() {
  log_section "VERIFYING DFU / LIBIMOBILEDEVICE STACK"
  configure_build_env

  local all_ok=0
  local bin path
  for bin in plistutil irecovery idevicerestore; do
    path="$(find_stack_binary "${bin}")"
    if [[ -n "${path}" ]]; then
      log_ok "Found ${bin}: ${path}"
    else
      log_warn "Missing binary: ${bin}"
      all_ok=1
    fi
  done

  local irec_lib=""
  if irec_lib="$(verify_libirecovery_target_support "${TARGET_PRODUCT_TYPE}")"; then
    log_ok "Verified ${TARGET_PRODUCT_TYPE} (${TARGET_BOARD_CONFIG}) table entry in ${irec_lib}"
  else
    report_error \
      "ERR_BUILD_001" \
      "Could not verify ${TARGET_PRODUCT_TYPE} support in installed libirecovery shared library." \
      "strings /usr/local/lib/libirecovery*.so | grep ${TARGET_PRODUCT_TYPE}" \
      "Run scripts/build_stack.sh to build latest upstream libirecovery and idevicerestore."
    all_ok=1
  fi

  return "${all_ok}"
}

build_autotools_repo() {
  local repo="$1"
  local repo_url="${UPSTREAM_ORG_URL}/${repo}.git"
  local repo_dir="${SRC_DIR}/${repo}"

  log_info "Preparing ${repo} from ${repo_url}"

  if [[ "${DRY_RUN}" == "true" ]]; then
    log_info "[DRY-RUN] Would clone/update ${repo_url} -> ${repo_dir}"
    log_info "[DRY-RUN] Would run ./autogen.sh --prefix=\"${PREFIX_DIR}\" --without-cython && make -j\$(nproc) && make install"
    return 0
  fi

  if [[ -d "${repo_dir}/.git" ]]; then
    git -C "${repo_dir}" fetch --depth 1 origin
    git -C "${repo_dir}" reset --hard FETCH_HEAD
  else
    git clone --depth 1 "${repo_url}" "${repo_dir}"
  fi

  local commit_hash
  commit_hash="$(git -C "${repo_dir}" rev-parse HEAD)"
  log_info "${repo} commit: ${commit_hash}"

  local configure_flags=("--prefix=${PREFIX_DIR}")
  case "${repo}" in
    libplist|libimobiledevice)
      configure_flags+=("--without-cython")
      ;;
  esac

  (
    cd "${repo_dir}"
    PKG_CONFIG_PATH="${PREFIX_DIR}/lib/pkgconfig:${PREFIX_DIR}/lib64/pkgconfig:/usr/local/lib/pkgconfig:/usr/lib/pkgconfig" \
    CFLAGS="-I${PREFIX_DIR}/include" \
    LDFLAGS="-L${PREFIX_DIR}/lib -Wl,-rpath,${PREFIX_DIR}/lib" \
      ./autogen.sh "${configure_flags[@]}"
    make -j"$(nproc)"
    make install
  )

  printf '| `%s` | `%s` | `%s` | Built |\n' "${repo}" "${repo_url}" "${commit_hash:0:12}" >> "${DEP_REPORT}"
}

main() {
  if [[ "${EUID}" -eq 0 ]]; then
    report_error \
      "ERR_PERM_001" \
      "Refusing to run source build as root (sudo must NOT be used for compilation)." \
      "id" \
      "Run build_stack.sh as a regular user. Output is installed to isolated prefix: ${PREFIX_DIR}"
    exit 1
  fi

  if [[ "${CHECK_ONLY}" == "true" ]]; then
    verify_existing_stack
    exit $?
  fi

  log_section "BUILDING UPSTREAM LIBIMOBILEDEVICE STACK (ISOLATED PREFIX)"
  log_info "Install prefix (no sudo required): ${PREFIX_DIR}"

  # Pre-flight checks
  local req_tools=(git gcc make autoconf automake libtool pkg-config)
  local missing=()
  local t
  for t in "${req_tools[@]}"; do
    has_cmd "${t}" || missing+=("${t}")
  done
  if (( ${#missing[@]} > 0 )); then
    report_error \
      "ERR_DEP_002" \
      "Missing required build tools: ${missing[*]}" \
      "\"${TOOLKIT_ROOT}/scripts/install_dependencies.sh\" --check" \
      "Install missing build tools via scripts/install_dependencies.sh before building."
    exit 1
  fi

  check_disk_space "${TOOLKIT_ROOT}/builds" 2 || exit 1

  if [[ "${DRY_RUN}" != "true" ]] && ! check_internet; then
    report_error \
      "ERR_NET_002" \
      "Unable to reach GitHub to clone verified upstream repositories." \
      "git ls-remote https://github.com/libimobiledevice/libplist.git HEAD" \
      "Verify network connectivity and DNS resolution."
    exit 1
  fi

  if [[ "${CLEAN_BUILD}" == "true" ]]; then
    if [[ "${DRY_RUN}" == "true" ]]; then
      log_info "[DRY-RUN] Would remove ${SRC_DIR} and ${PREFIX_DIR}"
    else
      rm -rf "${SRC_DIR}" "${PREFIX_DIR}"
    fi
  fi

  mkdir -p "${SRC_DIR}" "${PREFIX_DIR}"

  if [[ "${DRY_RUN}" != "true" ]]; then
    cat > "${DEP_REPORT}" <<EOF
# Dependency Build Report

- Generated: $(date -Iseconds)
- Host: $(uname -srm)
- Prefix: \`${PREFIX_DIR}\`
- Target: ${TARGET_MODEL_NAME} (\`${TARGET_PRODUCT_TYPE}\`)

| Repository | Upstream URL | Commit | Status |
|---|---|---|---|
EOF
  fi

  local repo
  for repo in "${UPSTREAM_REPOS[@]}"; do
    if ! build_autotools_repo "${repo}"; then
      report_error \
        "ERR_BUILD_002" \
        "Build failed for upstream repository: ${repo}" \
        "ls -la \"${SRC_DIR}/${repo}\"" \
        "Inspect ${TOOLKIT_LOG_FILE} for compiler/configure errors and verify Arch dependencies."
      exit 1
    fi
  done

  if [[ "${DRY_RUN}" == "true" ]]; then
    log_ok "[DRY-RUN] Build plan verified successfully."
    exit 0
  fi

  verify_existing_stack
  log_ok "Isolated upstream build complete. Report saved to ${DEP_REPORT}"
}

main
