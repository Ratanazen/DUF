(() => {
  const state = {
    overview: null,
    catalog: null,
    usb: null,
    deps: null,
    selectedModelId: "Macmini9,1",
  };

  const VIEW_META = {
    "about-mac": ["About This Mac", "Hardware identity, Apple Silicon DFU status, and Arch Linux host telemetry"],
    "macos-versions": ["All macOS Versions", "Full build pack matrix from macOS Catalina (10.15) to macOS Tahoe (26)"],
    "mac-models": ["All Mac Models", "Apple Silicon (M1–M4) & Intel T2 hardware identifiers and DFU entry guides"],
    "usb-dfu": ["USB & DFU Monitor", "Live read-only USB topology, Apple DFU/Recovery detection, and block devices"],
    "file-inspector": ["IPSW / PKG / DMG Inspector", "Safe read-only archive integrity & BuildManifest.plist validator"],
    "stack-builder": ["Stack & Dependencies", "Arch Linux packages, libimobiledevice stack, and non-root dry-run preview"],
    "readiness-reports": ["Readiness & Reports", "6-gate Mode C safety checklist, official Apple workflow, and diagnostic reports"],
  };

  async function apiGet(url) {
    const res = await fetch(url, { cache: "no-store" });
    return res.json();
  }

  async function apiPost(url, payload = {}) {
    const res = await fetch(url, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    return res.json();
  }

  function escapeHtml(str) {
    return String(str ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function specRow(key, val) {
    return `<div class="spec-row"><span class="spec-key">${escapeHtml(key)}</span><span class="spec-val">${escapeHtml(val)}</span></div>`;
  }

  function getMacSvg(family) {
    if (family === "Mac mini" || family === "Mac Studio") {
      const h = family === "Mac Studio" ? 42 : 24;
      const y = family === "Mac Studio" ? 20 : 32;
      return `
        <svg viewBox="0 0 120 80" width="110" height="74" aria-hidden="true">
          <defs>
            <linearGradient id="alu" x1="0" y1="0" x2="1" y2="1">
              <stop offset="0%" stop-color="#e5e9f0"/>
              <stop offset="50%" stop-color="#b8c0cc"/>
              <stop offset="100%" stop-color="#8b95a5"/>
            </linearGradient>
          </defs>
          <rect x="14" y="${y}" width="92" height="${h}" rx="7" fill="url(#alu)" stroke="rgba(255,255,255,0.45)"/>
          <circle cx="96" cy="${y + h / 2}" r="2.5" fill="#30d158"/>
          <rect x="26" y="${y + h}" width="68" height="4" rx="2" fill="#1e222b"/>
        </svg>`;
    }
    if (family === "iMac") {
      return `
        <svg viewBox="0 0 120 80" width="110" height="74" aria-hidden="true">
          <rect x="20" y="8" width="80" height="52" rx="5" fill="#1b2330" stroke="#9aa3b2" stroke-width="2"/>
          <rect x="24" y="12" width="72" height="38" rx="2" fill="#0a84ff" opacity="0.75"/>
          <rect x="52" y="60" width="16" height="12" fill="#b8c0cc"/>
          <rect x="40" y="70" width="40" height="4" rx="2" fill="#9aa3b2"/>
        </svg>`;
    }
    return `
      <svg viewBox="0 0 120 80" width="110" height="74" aria-hidden="true">
        <rect x="22" y="12" width="76" height="48" rx="5" fill="#161b26" stroke="#b8c0cc" stroke-width="2"/>
        <rect x="26" y="16" width="68" height="40" rx="2" fill="#0a84ff" opacity="0.65"/>
        <path d="M10 62 L110 62 L104 68 L16 68 Z" fill="#b8c0cc"/>
      </svg>`;
  }

  function switchView(viewId) {
    document.querySelectorAll(".nav-item").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.view === viewId);
    });
    document.querySelectorAll(".view").forEach((sec) => {
      sec.classList.toggle("active", sec.id === `view-${viewId}`);
    });
    const [title, sub] = VIEW_META[viewId] || ["DFU Toolkit", ""];
    document.getElementById("pageTitle").textContent = title;
    document.getElementById("pageSubtitle").textContent = sub;
  }

  function renderAboutMac() {
    if (!state.catalog || !state.overview) return;
    const models = state.catalog.mac_models;
    const dfu = state.overview.dfu;
    const select = document.getElementById("aboutMacSelect");

    if (!select.options.length) {
      models.forEach((m) => {
        const opt = document.createElement("option");
        opt.value = m.product_type;
        opt.textContent = `${m.name} (${m.product_type})`;
        select.appendChild(opt);
      });
    }

    if (dfu && dfu.catalog_match) {
      state.selectedModelId = dfu.catalog_match.product_type;
    }
    select.value = state.selectedModelId;

    const model = models.find((m) => m.product_type === state.selectedModelId) || models[0];
    const isLiveMatch = Boolean(dfu && dfu.connected && dfu.hardware && dfu.hardware.PRODUCT === model.product_type);
    const irecModels = state.overview.libirecovery_support?.supported_models || [];
    const inLibirecovery = irecModels.includes(model.product_type);

    const badge = document.getElementById("aboutConnectionBadge");
    if (isLiveMatch) {
      badge.textContent = `Connected (${dfu.mode})`;
      badge.className = "status-pill ok";
    } else if (dfu && dfu.connected) {
      badge.textContent = `Other DFU Device (${dfu.hardware?.PRODUCT || dfu.mode})`;
      badge.className = "status-pill warn";
    } else {
      badge.textContent = "Not Connected (Catalog Profile)";
      badge.className = "status-pill";
    }

    document.getElementById("macArtwork").innerHTML = getMacSvg(model.family);
    document.getElementById("aboutMacName").textContent = model.name;
    document.getElementById("aboutMacModelId").textContent =
      `${model.product_type} · ${model.architecture} · ${model.year}`;

    const hw = isLiveMatch ? dfu.hardware : null;
    document.getElementById("aboutMacSpecs").innerHTML = [
      specRow("Chip / SoC", model.chip),
      specRow("Model Identifier", hw?.PRODUCT || model.product_type),
      specRow("Board Config", model.board_config),
      specRow("CPID / BDID", `${hw?.CPID || model.cpid} / ${hw?.BDID || model.bdid}`),
      specRow("ECID (Live DFU)", hw?.ECID || "Connect in DFU Mode to read"),
      specRow("Supported macOS", `${model.min_macos} → ${model.max_macos}`),
      specRow(
        "libirecovery Table",
        inLibirecovery ? "Verified in installed libirecovery" : "Check upstream libirecovery"
      ),
    ].join("");

    document.getElementById("aboutDfuPort").textContent = model.dfu_port;
    document.getElementById("aboutDfuSteps").innerHTML = model.dfu_steps
      .map((s) => `<li>${escapeHtml(s)}</li>`)
      .join("");
  }

  function renderHostAndStack() {
    if (!state.overview) return;
    const { host, stack, libirecovery_support: irec, dfu, toolkit } = state.overview;

    document.getElementById("sidebarHostMini").textContent = `${host.distro} · ${host.arch}`;
    const dot = document.getElementById("sidebarDfuDot");
    const statusTxt = document.getElementById("sidebarDfuStatus");
    if (dfu.connected) {
      dot.classList.add("connected");
      statusTxt.textContent = `DFU: ${dfu.hardware?.PRODUCT || dfu.mode}`;
    } else {
      dot.classList.remove("connected");
      statusTxt.textContent = dfu.mode === "Recovery" ? "Recovery Mode (05ac:1281)" : "No DFU Device Connected";
    }

    const hostBadge = document.getElementById("hostArchBadge");
    hostBadge.textContent = host.is_arch ? "Arch Linux Verified" : host.distro;
    hostBadge.className = host.is_arch ? "status-pill ok" : "status-pill warn";

    document.getElementById("hostSystemSpecs").innerHTML = [
      specRow("Distribution", host.distro),
      specRow("Kernel", host.kernel),
      specRow("Architecture", host.arch),
      specRow("CPU", `${host.cpu} (${host.cpu_cores} threads)`),
      specRow("Memory", `${host.memory.available_gb} GiB free / ${host.memory.total_gb} GiB total`),
      specRow("Disk Free", `${host.disk.free_gb} GiB free (${host.disk.used_pct}% used)`),
      specRow("Updated", toolkit.timestamp),
    ].join("");

    const allBinsOk = Object.values(stack.binaries).every((b) => b.installed);
    const stackBadge = document.getElementById("stackSupportBadge");
    stackBadge.textContent = allBinsOk && irec.found ? "Stack Verified" : "Action Needed";
    stackBadge.className = allBinsOk && irec.found ? "status-pill ok" : "status-pill warn";

    document.getElementById("stackSummarySpecs").innerHTML = [
      specRow("idevicerestore", stack.binaries.idevicerestore.version),
      specRow("irecovery", stack.binaries.irecovery.version),
      specRow("plistutil", stack.binaries.plistutil.version),
      specRow("libtatsu", stack.libraries["libtatsu-1.0"]?.version || "MISSING"),
      specRow("libirecovery", irec.library_path || "Not found"),
      specRow("Verified Mac Models", `${irec.supported_models.length} catalog models matched`),
    ].join("");
  }

  function renderMacosVersions() {
    if (!state.catalog) return;
    const versions = state.catalog.macos_versions;
    const grid = document.getElementById("macosVersionsGrid");
    grid.innerHTML = versions
      .map(
        (v) => `
      <div class="macos-card" style="border-top-color:${escapeHtml(v.color)}">
        <div class="macos-card-head">
          <h4>${escapeHtml(v.name)} <span class="muted">(${escapeHtml(v.version)})</span></h4>
          <span class="status-pill ${v.status === "Latest" || v.status === "Supported" ? "ok" : ""}">${escapeHtml(v.status)}</span>
        </div>
        <div class="model-meta">Release: ${v.release_year} · Darwin ${v.darwin_major} · DFU IPSW: ${v.ipsw_dfu_supported ? "Yes" : "T2 bridgeOS only"}</div>
        <div class="model-meta">Arch: ${escapeHtml(v.architectures.join(", "))}</div>
        <p class="muted" style="margin:4px 0 0">${escapeHtml(v.notes)}</p>
      </div>`
      )
      .join("");

    const sel = document.getElementById("usbMacosSelect");
    if (!sel.options.length) {
      versions.forEach((v) => {
        const opt = document.createElement("option");
        opt.value = v.installer_app;
        opt.textContent = `${v.name} (${v.version})`;
        if (v.id === "macos-15-sequoia") opt.selected = true;
        sel.appendChild(opt);
      });
    }
    updateCreateInstallMediaCmd();
  }

  function updateCreateInstallMediaCmd() {
    const app = document.getElementById("usbMacosSelect").value || "Install macOS Sequoia.app";
    const vol = (document.getElementById("usbVolumeInput").value || "MyVolume").replace(/[^a-zA-Z0-9._ -]/g, "");
    const escapedApp = app.replace(/ /g, "\\ ");
    const escapedVol = vol.replace(/ /g, "\\ ");
    document.getElementById("createInstallMediaCmd").textContent =
      `# Run on a Mac host (e.g. MacBook Pro 2019 Intel) after installing InstallAssistant.pkg:\n` +
      `sudo /Applications/${escapedApp}/Contents/Resources/createinstallmedia \\\n` +
      `  --volume /Volumes/${escapedVol}`;
  }

  function renderMacModels() {
    if (!state.catalog) return;
    const q = (document.getElementById("modelSearchInput").value || "").toLowerCase();
    const fam = document.getElementById("modelFamilyFilter").value;
    const irecModels = state.overview?.libirecovery_support?.supported_models || [];

    const filtered = state.catalog.mac_models.filter((m) => {
      if (fam !== "ALL" && m.family !== fam) return false;
      if (!q) return true;
      return `${m.name} ${m.product_type} ${m.chip} ${m.board_config} ${m.cpid}`.toLowerCase().includes(q);
    });

    const grid = document.getElementById("macModelsGrid");
    grid.innerHTML = filtered
      .map((m) => {
        const supported = irecModels.includes(m.product_type);
        const tag = m.is_primary_target
          ? `<span class="status-pill ok">Primary Target</span>`
          : m.is_support_host
          ? `<span class="status-pill warn">Support Host</span>`
          : supported
          ? `<span class="status-pill ok">libirecovery</span>`
          : `<span class="status-pill">Catalog</span>`;
        return `
        <div class="model-card" data-model="${escapeHtml(m.product_type)}">
          <div class="macos-card-head">
            <h4>${escapeHtml(m.name)}</h4>
            ${tag}
          </div>
          <div class="model-meta">${escapeHtml(m.product_type)} · ${escapeHtml(m.board_config)} · ${escapeHtml(m.cpid)}</div>
          <p class="muted" style="margin:6px 0 4px">${escapeHtml(m.chip)}</p>
          <div class="model-meta">macOS: ${escapeHtml(m.min_macos)} → ${escapeHtml(m.max_macos)}</div>
        </div>`;
      })
      .join("");

    grid.querySelectorAll(".model-card").forEach((card) => {
      card.addEventListener("click", () => {
        state.selectedModelId = card.dataset.model;
        renderAboutMac();
        switchView("about-mac");
      });
    });
  }

  async function refreshUsbAndDfu() {
    const [usb, dfu] = await Promise.all([apiGet("/api/usb"), apiGet("/api/dfu")]);
    state.usb = usb;
    if (state.overview) state.overview.dfu = dfu;

    document.getElementById("appleUsbOutput").textContent =
      usb.apple_devices.length ? usb.apple_devices.join("\n") : "No Apple USB devices (05ac:*) currently connected.";
    document.getElementById("allUsbOutput").textContent =
      usb.devices.length ? usb.devices.join("\n") : usb.error || "No USB devices found.";

    const summary = document.getElementById("dfuLiveSummary");
    summary.innerHTML = [
      specRow("DFU Mode (05ac:1227)", usb.dfu_present ? "DETECTED" : "Not Connected"),
      specRow("Recovery Mode (05ac:1281)", usb.recovery_present ? "DETECTED" : "Not Connected"),
      specRow("Hardware Verification", dfu.message || "Ready"),
    ].join("");

    const tbody = document.querySelector("#blockDevicesTable tbody");
    const rows = [];
    function flatten(devs, prefix = "") {
      for (const d of devs || []) {
        rows.push(`
          <tr>
            <td><code>${escapeHtml(prefix + d.name)}</code></td>
            <td>${escapeHtml(d.size || "")}</td>
            <td>${escapeHtml(d.tran || "-")}</td>
            <td>${d.rm ? "Yes" : "No"}</td>
            <td>${escapeHtml(d.model || "-")}</td>
            <td>${escapeHtml(d.fstype || "-")}</td>
            <td>${escapeHtml((d.mountpoints || []).filter(Boolean).join(", ") || "-")}</td>
          </tr>`);
        if (d.children) flatten(d.children, "└─ ");
      }
    }
    flatten(usb.block_devices);
    tbody.innerHTML = rows.join("") || `<tr><td colspan="7">No block devices reported.</td></tr>`;
    renderAboutMac();
    renderHostAndStack();
  }

  async function refreshFiles() {
    const data = await apiGet("/api/files");
    const list = document.getElementById("discoveredFilesList");
    if (!data.files.length) {
      list.innerHTML = `<span class="muted">No .ipsw, .pkg, or .dmg files found in downloads/. Enter any local path above to inspect read-only.</span>`;
      return;
    }
    list.innerHTML = data.files
      .map(
        (f) =>
          `<button class="file-chip" data-path="${escapeHtml(f.path)}">${escapeHtml(f.name)} (${f.size_gb} GiB)</button>`
      )
      .join("");
    list.querySelectorAll(".file-chip").forEach((btn) => {
      btn.addEventListener("click", () => {
        document.getElementById("inspectPathInput").value = btn.dataset.path;
        runFileInspect();
      });
    });
  }

  async function runFileInspect() {
    const path = document.getElementById("inspectPathInput").value.trim();
    const box = document.getElementById("inspectResultBox");
    box.classList.remove("hidden");
    box.innerHTML = `<p class="muted">Inspecting file safely (read-only)...</p>`;
    const res = await apiPost("/api/inspect-file", { path });

    if (!res.ok) {
      box.innerHTML = `
        <div class="spec-list">
          ${specRow("Status", "INVALID / FAILED")}
          ${specRow("Error Code", res.error_code || "ERR_FILE")}
          ${specRow("Cause", res.error || "Unknown error")}
        </div>`;
      return;
    }

    const rows = [
      specRow("File Name", res.name),
      specRow("Detected Kind", res.kind),
      specRow("File Size", `${res.size_gb} GiB (${res.size_bytes} bytes)`),
      specRow("Magic / Format", res.file_magic),
    ];

    let extra = "";
    if (res.ipsw_metadata) {
      const m = res.ipsw_metadata;
      rows.push(
        specRow("macOS Version", `${m.product_version} (Build ${m.build_version})`),
        specRow("Macmini9,1 Compatible", m.supports_macmini9_1 ? "YES — VERIFIED" : "NO"),
        specRow("Supported Models", (m.supported_product_types || []).join(", ") || "NONE"),
        specRow("Board Configs", (m.board_configs || []).join(", ") || "NONE")
      );
      if (m.size_warning) {
        rows.push(specRow("Size Warning", m.size_warning));
      }
    } else if (res.pkg_metadata) {
      rows.push(
        specRow("InstallAssistant.pkg", res.pkg_metadata.is_install_assistant ? "Yes" : "No"),
        specRow("Guidance", res.pkg_metadata.note)
      );
      if (res.pkg_metadata.entries_preview?.length) {
        extra = `<h4 class="sub-heading">PKG Archive Preview (<code>bsdtar -tf</code>)</h4><pre class="code-block">${escapeHtml(res.pkg_metadata.entries_preview.join("\n"))}</pre>`;
      }
    } else if (res.dmg_metadata) {
      rows.push(specRow("Guidance", res.dmg_metadata.note));
    }

    box.innerHTML = `<div class="spec-list">${rows.join("")}</div>${extra}`;
  }

  async function refreshDependencies() {
    const deps = await apiGet("/api/dependencies");
    state.deps = deps;

    document.getElementById("archPackagesGrid").innerHTML = deps.arch_packages
      .map(
        (p) =>
          `<div class="pkg-pill ${p.installed ? "ok" : "miss"}"><span>${escapeHtml(p.name)}</span><span>${p.installed ? "✓" : "✗"}</span></div>`
      )
      .join("");

    document.getElementById("pkgConfigList").innerHTML = Object.entries(deps.stack.libraries)
      .map(([lib, info]) => specRow(lib, info.installed ? `v${info.version}` : "MISSING"))
      .join("");
  }

  function renderSafetyGates() {
    if (!state.overview) return;
    const { dfu, libirecovery_support: irec, stack } = state.overview;
    const modelOk = dfu.connected && dfu.hardware?.PRODUCT === "Macmini9,1";
    const upstreamOk = irec.supported_models.includes("Macmini9,1");
    const depsOk = Object.values(stack.binaries).every((b) => b.installed);

    const gates = [
      ["Gate 1: Exact Mac Model Verified (Macmini9,1)", modelOk, modelOk ? "Verified" : "Not Connected"],
      ["Gate 2: Upstream libirecovery Target Support", upstreamOk, upstreamOk ? "Verified" : "Unverified"],
      ["Gate 3: IPSW Integrity & Compatibility", false, "Validate in IPSW Inspector"],
      ["Gate 4: Host Dependencies Verified", depsOk, depsOk ? "Verified" : "Missing Tools"],
      ["Gate 5: User Data Backup Confirmed", false, "CLI Confirmation Required"],
      ["Gate 6: Phrase 'ERASE AND RESTORE MAC'", false, "Locked (Mode C Disabled)"],
    ];

    document.getElementById("safetyGatesList").innerHTML = gates
      .map(
        ([label, ok, badge]) => `
      <div class="gate-item">
        <span>${escapeHtml(label)}</span>
        <span class="status-pill ${ok ? "ok" : "warn"}">${escapeHtml(badge)}</span>
      </div>`
      )
      .join("");
  }

  async function refreshReports() {
    const data = await apiGet("/api/reports");
    const repEl = document.getElementById("reportsList");
    const logEl = document.getElementById("logsList");

    repEl.innerHTML = data.reports.length
      ? data.reports
          .map(
            (r) =>
              `<button class="doc-item" data-kind="report" data-name="${escapeHtml(r.name)}">${escapeHtml(r.name)}</button>`
          )
          .join("")
      : `<span class="muted">No reports yet.</span>`;

    logEl.innerHTML = data.logs.length
      ? data.logs
          .map(
            (l) =>
              `<button class="doc-item" data-kind="log" data-name="${escapeHtml(l.name)}">${escapeHtml(l.name)}</button>`
          )
          .join("")
      : `<span class="muted">No logs yet.</span>`;

    document.querySelectorAll(".doc-item").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const res = await apiGet(
          `/api/document?kind=${encodeURIComponent(btn.dataset.kind)}&name=${encodeURIComponent(btn.dataset.name)}`
        );
        document.getElementById("docViewerTitle").textContent = res.name || "Document";
        document.getElementById("docViewerContent").textContent = res.content || "Empty file.";
      });
    });
  }

  async function refreshAll() {
    const [overview, catalog] = await Promise.all([apiGet("/api/overview"), apiGet("/api/catalog")]);
    state.overview = overview;
    state.catalog = catalog;
    renderAboutMac();
    renderHostAndStack();
    renderMacosVersions();
    renderMacModels();
    renderSafetyGates();
    await Promise.all([refreshUsbAndDfu(), refreshFiles(), refreshDependencies(), refreshReports()]);
  }

  // Event wiring
  document.querySelectorAll(".nav-item").forEach((btn) => {
    btn.addEventListener("click", () => switchView(btn.dataset.view));
  });

  document.getElementById("aboutMacSelect").addEventListener("change", (e) => {
    state.selectedModelId = e.target.value;
    renderAboutMac();
  });

  document.getElementById("usbMacosSelect").addEventListener("change", updateCreateInstallMediaCmd);
  document.getElementById("usbVolumeInput").addEventListener("input", updateCreateInstallMediaCmd);
  document.getElementById("copyCreateCmdBtn").addEventListener("click", async () => {
    const txt = document.getElementById("createInstallMediaCmd").textContent;
    try {
      await navigator.clipboard.writeText(txt);
      document.getElementById("copyCreateCmdBtn").textContent = "Copied!";
      setTimeout(() => (document.getElementById("copyCreateCmdBtn").textContent = "Copy Command"), 1500);
    } catch {
      /* clipboard unavailable */
    }
  });

  document.getElementById("modelSearchInput").addEventListener("input", renderMacModels);
  document.getElementById("modelFamilyFilter").addEventListener("change", renderMacModels);
  document.getElementById("rescanUsbBtn").addEventListener("click", refreshUsbAndDfu);
  document.getElementById("runInspectBtn").addEventListener("click", runFileInspect);
  document.getElementById("refreshAllBtn").addEventListener("click", refreshAll);

  document.getElementById("runDryBuildBtn").addEventListener("click", async () => {
    const out = document.getElementById("dryBuildOutput");
    out.textContent = "Running build_stack.sh --dry-run ...";
    const res = await apiPost("/api/build-dry-run");
    out.textContent = res.output || "(no output)";
  });

  document.getElementById("generateReportBtn").addEventListener("click", async () => {
    const btn = document.getElementById("generateReportBtn");
    btn.disabled = true;
    btn.textContent = "Generating...";
    await apiPost("/api/generate-report");
    await refreshReports();
    btn.disabled = false;
    btn.textContent = "＋ Generate Full Diagnostic Report";
  });

  document.getElementById("themeToggleBtn").addEventListener("click", () => {
    const html = document.documentElement;
    html.dataset.theme = html.dataset.theme === "dark" ? "light" : "dark";
  });

  refreshAll();
})();
