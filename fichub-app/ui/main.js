let currentTab = "db";
let viewMode = "title";
let currentGroupFilter = null;
let selectedIds = new Set();
let rootLibraryPath = "";
let currentFsPath = "";
let allConfig = null;
let throttleInterval = null;

const ALL_COLUMNS = {
  title: "Title",
  author: "Author",
  genre: "Fandom",
  chapters: "Chapters",
  words: "Words",
  status: "Status",
  rated: "Rating",
  language: "Language",
  created: "Created",
  fic_last_updated: "Last Updated",
  db_last_updated: "Indexed At",
  reviews: "Reviews",
  favs: "Favs",
  follows: "Follows",
  characters: "Characters",
  source: "Source URL",
  file_path: "File Path",
  last_checked: "Last Checked",
  remote_chapters: "Latest Ch",
  remote_fic_last_updated: "Latest Update",
};

document.addEventListener("DOMContentLoaded", async () => {
  await init();
});

async function init() {
  try {
    // Listen for database changes to trigger reactive refreshes
    if (typeof listen === "function") {
      try {
        await listen("db-changed", (event) => {
          console.log("Database changed, refreshing active tab...");
          if (currentTab === "db") refreshUI();
          if (currentTab === "updates") loadUpdates();
        });
      } catch(e) { console.warn("db-changed listener failed:", e); }

      try {
        await listen("reindex-progress", (event) => {
          const { current, total, title } = event.payload;
          const percent = Math.round((current / total) * 100);
          const status = `Reindexing: ${current} / ${total} (${percent}%) — ${title}`;
          setStatus(status);

          const container = document.getElementById("progress-container");
          const bar = document.getElementById("progress-bar");
          if (container && bar) {
            container.classList.remove("hidden");
            bar.style.width = `${percent}%`;
            if (current === total) {
              setTimeout(() => container.classList.add("hidden"), 3000);
            }
          }
        });
      } catch(e) { console.warn("reindex-progress listener failed:", e); }

      try {
        await listen("debug-log", (event) => {
          appendLog(event.payload);
        });
      } catch(e) { console.warn("debug-log listener failed:", e); }

      try {
        await listen("api_throttled", (event) => {
          console.log("API throttled (v2) event received:", event.payload);
          const seconds = event.payload && typeof event.payload === 'object' 
            ? event.payload.seconds 
            : event.payload;
          showThrottleBar(seconds || 3600);
        });
        console.log("api_throttled listener registered successfully");
      } catch(e) { console.warn("api_throttled listener failed:", e); }
    }

    allConfig = await invoke("get_config");
    console.log("get_config returned:", JSON.stringify(allConfig));
    if (allConfig.library_path) {
      rootLibraryPath = allConfig.library_path;
      currentFsPath = rootLibraryPath;
      document.getElementById("app").style.display = "flex";
      renderColumnPicker();
      await switchTab("db");
    } else {
      document.getElementById("onboarding").classList.remove("hidden");
    }
  } catch (e) {
    console.error("Init failed:", e);
    // Fallback: show onboarding if config fails
    document.getElementById("onboarding").classList.remove("hidden");
  }

  // Wire up event listeners separately so any crash here doesn't block init
  try {
    setupEventListeners();
  } catch (e) {
    console.error("setupEventListeners crashed on element:", e);
  }

  setInterval(() => {
    console.log("Heartbeat: main.js is active. currentTab:", currentTab);
  }, 10000);
}

function setupEventListeners() {
  // Tab switching
  document.querySelectorAll("[data-tab]").forEach((el) => {
    el.addEventListener("click", () => switchTab(el.dataset.tab));
  });

  // Onboarding
  document
    .getElementById("onboardingBrowseBtn")
    .addEventListener("click", async () => {
      try {
        const path = await invoke("open_folder_dialog");
        if (path) {
          const display = document.getElementById("onboardingPathDisplay");
          display.innerText = path;
          display.style.color = "var(--text-primary)";
          document.getElementById("savePathBtn").classList.remove("hidden");
          document.getElementById("onboardingBrowseBtn").innerText =
            "Change Folder";
        }
      } catch (e) {
        console.error("Folder picker failed", e);
      }
    });

  document.getElementById("savePathBtn").addEventListener("click", async () => {
    const path = document.getElementById("onboardingPathDisplay").innerText;
    if (path && !path.startsWith("No folder")) {
      const config = await invoke("get_config");
      config.library_path = path;
      await invoke("save_config", { config });
      rootLibraryPath = path;
      currentFsPath = path;
      allConfig = config;
      document.getElementById("onboarding").classList.add("hidden");
      document.getElementById("app").style.display = "flex";
      renderColumnPicker();
      await refreshUI();
    }
  });

  // View Mode Dropdown
  document
    .getElementById("view-mode-selector")
    .addEventListener("change", (e) => {
      viewMode = e.target.value;
      currentGroupFilter = null;
      document.getElementById("breadcrumbs").classList.add("hidden");
      refreshUI();
    });

  // Add Book Modal
  document.getElementById("openAddModalBtn").addEventListener("click", () => {
    document.getElementById("add-book-modal").classList.remove("hidden");
  });
  document.getElementById("closeAddModal").addEventListener("click", () => {
    document.getElementById("add-book-modal").classList.add("hidden");
  });
  document
    .getElementById("startDownloadBtn")
    .addEventListener("click", handleDownload);

  // Breadcrumbs
  const crumbBack = document.getElementById("crumbBack");
  if (crumbBack) {
    crumbBack.addEventListener("click", () => {
      currentGroupFilter = null;
      const breadcrumbs = document.getElementById("breadcrumbs");
      if (breadcrumbs) breadcrumbs.classList.add("hidden");
      refreshUI();
    });
  }

  // Updates
  document.getElementById("fetchUpdatesBtn").addEventListener("click", () => {
    handleBulkThrottle("fetch", null);
  });

  document
    .getElementById("pullAllUpdatesBtn")
    .addEventListener("click", async () => {
      const fics = await invoke("get_all_fanfics");
      const staleIds = fics
        .filter(
          (f) =>
            f.remote_chapters &&
            (f.remote_chapters !== f.chapters ||
              f.remote_fic_last_updated !== f.fic_last_updated),
        )
        .map((f) => f.id);
      if (staleIds.length > 0) {
        handleBulkThrottle("pull", staleIds);
      } else {
        setStatus("No stale fics to pull.");
      }
    });

  // Global Actions
  document.getElementById("globalFetchBtn").addEventListener("click", () => {
    handleBulkThrottle("fetch", null);
  });

  document
    .getElementById("globalPullBtn")
    .addEventListener("click", async () => {
      const fics = await invoke("get_all_fanfics");
      const staleIds = fics
        .filter(
          (f) =>
            f.remote_chapters &&
            (f.remote_chapters !== f.chapters ||
              f.remote_fic_last_updated !== f.fic_last_updated),
        )
        .map((f) => f.id);
      if (staleIds.length > 0) {
        handleBulkThrottle("pull", staleIds);
      } else {
        setStatus("No stale fics to pull.");
      }
    });

  document.getElementById("globalReindexBtn").addEventListener("click", () => {
    if (!rootLibraryPath) return;
    document.getElementById("reindex-modal").classList.remove("hidden");
    const savedLegacy = localStorage.getItem("lastLegacyDbPath");
    if (savedLegacy)
      document.getElementById("legacyDbInput").value = savedLegacy;
  });

  document.getElementById("reindexCancelBtn").addEventListener("click", () => {
    document.getElementById("reindex-modal").classList.add("hidden");
  });

  document
    .getElementById("browseLegacyDbBtn")
    .addEventListener("click", async () => {
      try {
        const path = await invoke("open_file_dialog");
        if (path) {
          document.getElementById("legacyDbInput").value = path;
          localStorage.setItem("lastLegacyDbPath", path);
        }
      } catch (e) {
        console.error("Failed to open file dialog", e);
      }
    });

  document
    .getElementById("reindexStartBtn")
    .addEventListener("click", async () => {
      const legacyDb = document.getElementById("legacyDbInput").value || null;
      if (legacyDb) localStorage.setItem("lastLegacyDbPath", legacyDb);

      document.getElementById("reindex-modal").classList.add("hidden");
      setStatus(`Reindexing library at ${rootLibraryPath}...`);

      try {
        const count = await invoke("reindex_library", {
          path: rootLibraryPath,
          legacyDb: legacyDb,
        });
        setStatus(`Reindex complete. Tracked ${count} files.`);
        refreshUI();
      } catch (e) {
        setStatus(`Reindex failed: ${e}`);
      }
    });

  // Settings
  const saveSettingsBtn = document.getElementById("saveSettingsBtn");
  if (saveSettingsBtn) saveSettingsBtn.addEventListener("click", saveSettings);

  const deleteFileOnlyBtn = document.getElementById("deleteFileOnlyBtn");
  if (deleteFileOnlyBtn) deleteFileOnlyBtn.addEventListener("click", () => executeDelete(false));
  const deleteBothBtn = document.getElementById("deleteBothBtn");
  if (deleteBothBtn) deleteBothBtn.addEventListener("click", () => executeDelete(true));

  // Throttle Modal
  const throttleCancelBtn = document.getElementById("throttleCancelBtn");
  if (throttleCancelBtn) {
    throttleCancelBtn.addEventListener("click", () => {
      document.getElementById("throttle-modal").classList.add("hidden");
    });
  }

  // Throttle actions are dynamically assigned in handleBulkThrottle

  // Bulk Toolbar actions
  document.getElementById("bulkFetchBtn").addEventListener("click", () => {
    handleBulkThrottle("fetch", Array.from(selectedIds));
  });
  document.getElementById("bulkPullBtn").addEventListener("click", () => {
    handleBulkThrottle("pull", Array.from(selectedIds));
  });

  // Column Picker Toggle
  document
    .getElementById("toggleColumnPickerBtn")
    .addEventListener("click", (e) => {
      e.stopPropagation();
      document
        .getElementById("columnPickerDropdown")
        .classList.toggle("hidden");
    });

  document.addEventListener("click", () => {
    document.getElementById("columnPickerDropdown").classList.add("hidden");
  });

  document
    .getElementById("columnPickerDropdown")
    .addEventListener("click", (e) => {
      e.stopPropagation();
    });

  // Debug Log Actions
  document
    .getElementById("exportLogsBtn")
    .addEventListener("click", async () => {
      try {
        const res = await invoke("export_debug_logs");
        setStatus(res);
      } catch (e) {
        setStatus(`Export failed: ${e}`);
      }
    });

  document.getElementById("clearLogsBtn").addEventListener("click", () => {
    document.getElementById("debugLogList").innerHTML = "";
  });

  // Test UI button (only if it exists, or create a temporary one)
  const testBtn = document.createElement("button");
  testBtn.innerText = "🛠️ Test Throttle UI";
  testBtn.className = "secondary-btn";
  testBtn.style.marginTop = "10px";
  testBtn.onclick = () => showThrottleBar(60);
  document.getElementById("view-debug").prepend(testBtn);

  // Listen for real-time logs (outside setupEventListeners to ensure it's hit even if other loops crash)
  if (typeof listen === "function") {
    listen("debug-log", (event) => {
      const msg = event.payload && typeof event.payload === 'object'
        ? event.payload.message
        : event.payload;
      appendLog(msg);
    });
  }
}

function showThrottleBar(seconds) {
  console.log(`Showing throttle bar for ${seconds} seconds`);
  const bar = document.getElementById("throttle-bar");
  const timer = document.getElementById("throttle-timer");
  if (!bar || !timer) {
    console.error("Throttle bar elements NOT found in DOM!", { bar, timer });
    return;
  }

  bar.classList.remove("hidden");
  
  if (throttleInterval) clearInterval(throttleInterval);
  
  let remaining = seconds;
  const updateTimer = () => {
    const mins = Math.floor(remaining / 60);
    const secs = remaining % 60;
    timer.textContent = `${mins.toString().padStart(2, '0')}:${secs.toString().padStart(2, '0')}`;
    
    if (remaining <= 0) {
      clearInterval(throttleInterval);
      bar.classList.add("hidden");
    }
    remaining--;
  };
  
  updateTimer();
  throttleInterval = setInterval(updateTimer, 1000);
}

async function switchTab(tab) {
  currentTab = tab;
  document.querySelectorAll("[data-tab]").forEach((el) => {
    el.classList.toggle("active", el.dataset.tab === tab);
  });

  const views = ["db", "updates", "fs", "settings", "debug"];
  views.forEach((v) => {
    document
      .getElementById(`view-${v}`)
      .classList.toggle("active-view", v === tab);
    document
      .getElementById(`view-${v}`)
      .classList.toggle("hidden-view", v !== tab);
  });

  if (tab === "db") {
    document.getElementById("view-title").innerText = "My Books";
    await refreshUI();
  }
  if (tab === "fs") {
    document.getElementById("view-title").innerText = "Explorer";
    await loadFileSystem(currentFsPath);
  }
  if (tab === "settings") {
    document.getElementById("view-title").innerText = "Settings";
    await loadSettings();
  }
  if (tab === "updates") {
    document.getElementById("view-title").innerText = "Updates";
    await loadUpdates();
  }
  if (tab === "debug") {
    document.getElementById("view-title").innerText = "Debug Log";
  }
}

async function refreshUI() {
  if (viewMode === "title" || currentGroupFilter) {
    await loadBooks();
  } else {
    await loadGroups();
  }
}

async function loadBooks() {
  let fics = [];
  if (currentGroupFilter) {
    fics = await invoke("get_fics_by_group", {
      mode: viewMode,
      name: currentGroupFilter,
    });
  } else {
    fics = await invoke("get_all_fanfics");
  }

  renderBooksTable(fics, "tableHead", "booksBody", "table.data-table");
}

async function loadGroups() {
  const groups = await invoke("get_groups", { mode: viewMode });
  renderGroupsTable(groups);
}

function renderBooksTable(fics, headId, bodyId, tableSelector) {
  const visible = allConfig.visible_columns;
  const head = document.getElementById(headId);

  let headHtml = `<tr><th style="width: 40px;"><input type="checkbox" id="selectAll-${bodyId}"></th>`;
  visible.forEach((col) => {
    if (ALL_COLUMNS[col]) {
      headHtml += `<th>${ALL_COLUMNS[col]}<div class="resizer"></div></th>`;
    }
  });
  headHtml += `</tr>`;
  head.innerHTML = headHtml;

  initResizers(tableSelector);

  const body = document.getElementById(bodyId);
  body.innerHTML = "";

  if (fics.length === 0) {
    body.innerHTML = `<tr><td colspan="${visible.length + 1}" style="text-align:center; color: var(--text-secondary);">No documents found</td></tr>`;
    return;
  }

  fics.forEach((fic) => {
    const tr = document.createElement("tr");

    let rowHtml = `<td><input type="checkbox" class="fic-check" data-id="${fic.id}"></td>`;
    visible.forEach((col) => {
      let val = fic[col];
      if (
        col === "fic_last_updated" ||
        col === "db_last_updated" ||
        col === "last_checked" ||
        col === "remote_fic_last_updated"
      ) {
        val = val ? val.split("T")[0] : "---";
      }
      if (col === "words") val = val ? val.toLocaleString() : 0;

      rowHtml += `<td class="${["chapters", "words", "fic_last_updated", "db_last_updated", "remote_chapters"].includes(col) ? "mono" : ""}">${val || "---"}</td>`;
    });

    tr.innerHTML = rowHtml;

    tr.querySelector(".fic-check").addEventListener("change", (e) => {
      if (e.target.checked) selectedIds.add(fic.id);
      else selectedIds.delete(fic.id);
      updateSelectionUI();
    });

    body.appendChild(tr);
  });

  document
    .getElementById(`selectAll-${bodyId}`)
    .addEventListener("change", (e) => {
      const checks = body.querySelectorAll(".fic-check");
      checks.forEach((c) => {
        c.checked = e.target.checked;
        if (e.target.checked) selectedIds.add(parseInt(c.dataset.id));
        else selectedIds.delete(parseInt(c.dataset.id));
      });
      updateSelectionUI();
    });
}

function renderGroupsTable(groups) {
  const head = document.getElementById("tableHead");
  head.innerHTML = `
        <tr>
            <th>Name</th>
            <th>Books Count</th>
            <th>Action</th>
        </tr>
    `;

  const body = document.getElementById("booksBody");
  body.innerHTML = "";

  groups
    .sort((a, b) => b[1] - a[1])
    .forEach((g) => {
      const tr = document.createElement("tr");
      tr.innerHTML = `
            <td><strong>${g[0]}</strong></td>
            <td class="mono">${g[1]} fics</td>
            <td><button class="secondary-btn small-btn">View Inside</button></td>
        `;
      tr.onclick = () => {
        currentGroupFilter = g[0];
        document.getElementById("breadcrumbs").classList.remove("hidden");
        document.getElementById("activeCrumb").innerText = g[0];
        refreshUI();
      };
      body.appendChild(tr);
    });
}

async function handleDownload() {
  const input = document.getElementById("urlInput").value;
  const urls = input
    .split("\n")
    .map((u) => u.trim())
    .filter((u) => u.length > 0);
  const formats = [];
  document
    .querySelectorAll(".format-selection input:checked")
    .forEach((i) => formats.push(i.value));

  if (urls.length === 0) return;

  setStatus(`Processing ${urls.length} URLs...`);
  document.getElementById("add-book-modal").classList.add("hidden");

  try {
    await invoke("download_fics", { urls, formats });
    setStatus("Download complete.");
    refreshUI();
  } catch (e) {
    setStatus(`Error: ${e}`);
  }
}

async function loadUpdates() {
  const fics = await invoke("get_all_fanfics");
  const stale = fics.filter((f) => {
    return (
      (f.remote_chapters && f.remote_chapters !== f.chapters) ||
      (f.remote_fic_last_updated &&
        f.remote_fic_last_updated !== f.fic_last_updated) ||
      (f.remote_file_hash && f.remote_file_hash !== f.file_hash)
    );
  });

  document.getElementById("update-badge").innerText = stale.length;
  document
    .getElementById("update-badge")
    .classList.toggle("hidden", stale.length === 0);

  const body = document.getElementById("updatesBody");
  body.innerHTML = "";

  stale.forEach((f) => {
    const tr = document.createElement("tr");
    tr.innerHTML = `
            <td><input type="checkbox" class="update-check" data-id="${f.id}"></td>
            <td><strong>${f.title}</strong> <span class="secondary-text">by ${f.author || "Unknown"}</span></td>
            <td class="mono">Ch: ${f.chapters}</td>
            <td class="mono accent-text">Ch: ${f.remote_chapters}</td>
            <td><span class="badge">Updates Available</span></td>
            <td><button class="primary-btn small-btn" onclick="pullSingle(${f.id})">Pull</button></td>
        `;
    body.appendChild(tr);
  });
}

async function pullSingle(id) {
  setStatus("Pulling update...");
  await invoke("pull_updates", { ids: [id] });
  setStatus("Update complete.");
  switchTab("updates");
}

function updateSelectionUI() {
  const bar = document.getElementById("selection-toolbar");
  if (selectedIds.size > 0) {
    bar.classList.remove("hidden");
    document.getElementById("selection-count").innerText =
      `${selectedIds.size} items selected`;
  } else {
    bar.classList.add("hidden");
  }
}

async function executeDelete(metadataToo) {
  document.getElementById("delete-modal").classList.add("hidden");
  setStatus("Deleting...");
  await invoke("delete_fics", { ids: Array.from(selectedIds), metadataToo });
  selectedIds.clear();
  updateSelectionUI();
  setStatus("Deletion complete.");
  refreshUI();
}

async function handleBulkThrottle(action, ids) {
  const fics = await invoke("get_all_fanfics");
  const today = new Date().toISOString().split("T")[0];

  let targetFics = fics;
  if (ids) {
    targetFics = fics.filter((f) => ids.includes(f.id));
  }

  const todayCount = targetFics.filter(
    (f) => f.last_checked && f.last_checked.startsWith(today),
  ).length;

  const completedCount = targetFics.filter(
    (f) => f.status && ["complete", "completed"].includes(f.status.toLowerCase()),
  ).length;

  const needsDialog = todayCount > 0 || completedCount > 0;

  if (needsDialog) {
    // Show/hide each checkbox row dynamically
    const completedRow = document.getElementById("completedCheckRow");
    const recentRow = document.getElementById("recentCheckRow");
    const completedCb = document.getElementById("forceCompletedCheckbox");
    const recentCb = document.getElementById("forceRecentCheckbox");

    if (completedRow) {
      completedRow.classList.toggle("hidden", completedCount === 0);
      const lbl = document.getElementById("completedCountLabel");
      if (lbl) lbl.textContent = completedCount > 0 ? `(${completedCount})` : "";
      if (completedCb) completedCb.checked = false;
    }
    if (recentRow) {
      recentRow.classList.toggle("hidden", todayCount === 0);
      const lbl = document.getElementById("recentCountLabel");
      if (lbl) lbl.textContent = todayCount > 0 ? `(${todayCount})` : "";
      if (recentCb) recentCb.checked = false;
    }

    document.getElementById("throttle-modal").classList.remove("hidden");

    // Wire Run button
    const runBtn = document.getElementById("throttleRunBtn");
    if (runBtn) {
      const newRunBtn = runBtn.cloneNode(true);
      runBtn.parentNode.replaceChild(newRunBtn, runBtn);
      newRunBtn.onclick = () => {
        const forceCompleted = document.getElementById("forceCompletedCheckbox")?.checked ?? false;
        const forceRecent = document.getElementById("forceRecentCheckbox")?.checked ?? false;
        document.getElementById("throttle-modal").classList.add("hidden");
        executeBulkAction(action, ids, forceRecent, forceCompleted);
      };
    }
  } else {
    executeBulkAction(action, ids, false, false);
  }
}

async function executeBulkAction(action, ids, force, forceCompleted = false) {
  if (action === "fetch") {
    setStatus(force ? "Forcing metadata fetch..." : "Fetching metadata...");
    await invoke("fetch_updates", { ids, force, forceCompleted });
    setStatus("Fetch complete.");
  } else if (action === "pull") {
    setStatus(force ? "Forcing file pull..." : "Pulling updates...");
    await invoke("pull_updates", { ids, force, forceCompleted });
    setStatus("Pull complete.");
  }

  selectedIds.clear();
  updateSelectionUI();
  refreshUI();
}

async function loadSettings() {
  const config = await invoke("get_config");
  document.getElementById("set-library-path").value = config.library_path || "";
  document.getElementById("set-filename-format").value = config.filename_format;
  document.getElementById("set-api-key").value = config.api_key || "";
}

async function saveSettings() {
  allConfig.library_path = document.getElementById("set-library-path").value;
  allConfig.filename_format = document.getElementById(
    "set-filename-format",
  ).value;
  allConfig.api_key = document.getElementById("set-api-key").value;

  await invoke("save_config", { config: allConfig });
  setStatus("Settings saved.");
}

function renderColumnPicker() {
  const list = document.getElementById("columnList");
  list.innerHTML = "";

  Object.keys(ALL_COLUMNS).forEach((key) => {
    const label = document.createElement("label");
    const isChecked = allConfig.visible_columns.includes(key);

    label.innerHTML = `
            <input type="checkbox" data-col="${key}" ${isChecked ? "checked" : ""}>
            ${ALL_COLUMNS[key]}
        `;

    label.querySelector("input").addEventListener("change", async (e) => {
      if (e.target.checked) {
        if (!allConfig.visible_columns.includes(key))
          allConfig.visible_columns.push(key);
      } else {
        allConfig.visible_columns = allConfig.visible_columns.filter(
          (c) => c !== key,
        );
      }
      await invoke("save_config", { config: allConfig });
      refreshUI();
    });

    list.appendChild(label);
  });
}

function initResizers(tableSelector = ".data-table") {
  const table = document.querySelector(tableSelector);
  if (!table) return;
  const ths = table.querySelectorAll("th");

  // Auto-fit to content first
  table.style.tableLayout = "auto";
  table.style.width = "max-content";

  setTimeout(() => {
    // Measure and lock widths
    const widths = [];
    ths.forEach((th) => widths.push(th.offsetWidth));

    table.style.tableLayout = "fixed";
    table.style.width = widths.reduce((a, b) => a + b, 0) + "px";

    ths.forEach((th, i) => {
      th.style.width = widths[i] + "px";

      const resizer = th.querySelector(".resizer");
      if (!resizer) return;

      // Remove old listeners (this is a bit hacky, but works for re-render)
      const newResizer = resizer.cloneNode(true);
      resizer.parentNode.replaceChild(newResizer, resizer);

      let x = 0;
      let w = 0;

      const mouseDownHandler = (e) => {
        x = e.clientX;
        w = th.offsetWidth;
        document.addEventListener("mousemove", mouseMoveHandler);
        document.addEventListener("mouseup", mouseUpHandler);
        newResizer.classList.add("resizing");
      };

      const mouseMoveHandler = (e) => {
        const dx = e.clientX - x;
        th.style.width = `${w + dx}px`;
        // Update total table width to prevent compression
        const total = Array.from(ths).reduce(
          (acc, col) => acc + col.offsetWidth,
          0,
        );
        table.style.width = total + "px";
      };

      const mouseUpHandler = () => {
        document.removeEventListener("mousemove", mouseMoveHandler);
        document.removeEventListener("mouseup", mouseUpHandler);
        newResizer.classList.remove("resizing");
      };

      newResizer.addEventListener("mousedown", mouseDownHandler);
    });
  }, 50);
}

function setStatus(text) {
  document.getElementById("status-text").innerText = text;
}

function formatBytes(bytes) {
  if (bytes === 0) return "0 B";
  const k = 1024;
  const sizes = ["B", "KB", "MB", "GB"];
  const i = Math.floor(Math.log(bytes) / Math.log(k));
  return parseFloat((bytes / Math.pow(k, i)).toFixed(1)) + " " + sizes[i];
}

function formatDate(unixSecs) {
  if (!unixSecs) return "--";
  const d = new Date(unixSecs * 1000);
  return d.toLocaleString([], {
    year: "numeric",
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function getIcon(isDir, name) {
  if (isDir) {
    return `<svg width="16" height="16" viewBox="0 0 24 24" fill="#69a1f4"><path d="M10 4H4c-1.1 0-1.99.9-1.99 2L2 18c0 1.1.9 2 2 2h16c1.1 0 2-.9 2-2V8c0-1.1-.9-2-2-2h-8l-2-2z"/></svg>`;
  }
  const ext = name.split(".").pop().toLowerCase();
  if (["epub", "pdf", "mobi"].includes(ext)) {
    return `<svg width="16" height="16" viewBox="0 0 24 24" fill="#a0a0a0"><path d="M14 2H6c-1.1 0-1.99.9-1.99 2L4 20c0 1.1.89 2 1.99 2H18c1.1 0 2-.9 2-2V8l-6-6zm2 16H8v-2h8v2zm0-4H8v-2h8v2zm-3-5V3.5L18.5 9H13z"/></svg>`;
  }
  return `<svg width="16" height="16" viewBox="0 0 24 24" fill="#777"><path d="M14 2H6c-1.1 0-1.99.9-1.99 2L4 20c0 1.1.89 2 1.99 2H18c1.1 0 2-.9 2-2V8l-6-6zm2 16H8v-2h8v2zm0-4H8v-2h8v2zm-3-5V3.5L18.5 9H13z"/></svg>`;
}

async function loadFileSystem(path) {
  currentFsPath = path;
  const body = document.getElementById("fsBody");
  const breadContainer = document.getElementById("fsBreadcrumbs");
  body.innerHTML = "";
  breadContainer.innerHTML = "";

  // Build breadcrumbs
  const relPath = path.startsWith(rootLibraryPath)
    ? path.substring(rootLibraryPath.length)
    : path;
  const parts = relPath.split("/").filter((p) => p.length > 0);

  let bcHtml = `<span class="crumb-root" data-idx="-1">Library</span>`;
  let accumPath = rootLibraryPath;
  parts.forEach((p, i) => {
    bcHtml += `<span class="crumb-separator">❯</span>`;
    bcHtml += `<span class="crumb-root" data-idx="${i}">${p}</span>`;
  });
  breadContainer.innerHTML = bcHtml;

  breadContainer.querySelectorAll(".crumb-root").forEach((el) => {
    el.addEventListener("click", (e) => {
      const idx = parseInt(e.target.dataset.idx);
      if (idx === -1) {
        loadFileSystem(rootLibraryPath);
      } else {
        let targetParts = parts.slice(0, idx + 1);
        loadFileSystem(rootLibraryPath + "/" + targetParts.join("/"));
      }
    });
  });

  try {
    const entries = await invoke("read_directory", { path });

    let folders = [];
    let files = [];

    entries.forEach((e) => {
      if (e.is_dir) folders.push(e);
      else files.push(e);
    });

    folders.forEach((e) => {
      const tr = document.createElement("tr");
      tr.innerHTML = `
                <td>
                    <div style="display:flex; align-items:center; gap:8px;">
                        ${getIcon(e.is_dir, e.name)}
                        ${e.name}
                    </div>
                </td>
                <td class="mono" style="color: var(--text-secondary);">${formatDate(e.modified)}</td>
                <td class="mono" style="color: var(--text-secondary);">--</td>
                <td style="color: var(--text-secondary);">Folder</td>
            `;

      tr.style.cursor = "pointer";
      tr.onclick = () => {
        loadFileSystem(`${path}/${e.name}`.replace("//", "/"));
      };
      body.appendChild(tr);
    });

    const booksContainer = document.getElementById("fsBooksContainer");
    if (files.length > 0) {
      booksContainer.classList.remove("hidden");
      // Fetch fanfics from DB to map files
      const allFics = (await invoke("get_all_fanfics")) || [];

      let matchedFics = [];
      // Map the generic files to db entries
      files.forEach((f) => {
        const absolutePath = `${path}/${f.name}`.replace("//", "/");
        const matched = allFics.find((fic) => fic.file_path === absolutePath);
        if (matched) matchedFics.push(matched);
      });

      renderBooksTable(
        matchedFics,
        "fsBooksHead",
        "fsBooksBody",
        "#fsBooksTable",
      );
    } else {
      booksContainer.classList.add("hidden");
    }
  } catch (err) {
    console.error(err);
  }
}

// loadDebugLogs is removed to eliminate polling overhead.
// The GUI now relies entirely on real-time events.

function appendLog(log) {
  const container = document.getElementById("debugLogList");
  if (!container) return;

  // Rolling buffer: Limit to 500 entries to prevent DOM lag
  while (container.children.length > 500) {
    container.removeChild(container.firstChild);
  }

  const div = document.createElement("div");
  div.className = "log-entry";

  // Color coding
  if (log.includes("ERROR")) div.classList.add("error");
  else if (log.includes("WARN")) div.classList.add("warn");
  else if (log.includes("INFO")) div.classList.add("info");
  else if (log.includes("DEBUG")) div.classList.add("debug");
  else if (log.includes("TRACE")) div.classList.add("trace");

  div.innerText = log;
  container.appendChild(div);

  // Auto scroll if near bottom
  if (
    container.scrollHeight - container.scrollTop <
    container.clientHeight + 100
  ) {
    container.scrollTop = container.scrollHeight;
  }
}
