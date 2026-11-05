(function () {
  const TOKEN_KEY = "warpt_admin_api_token";
  const chartColors = {
    line: "#38B090",
    fill: "rgba(56, 176, 144, 0.15)",
    bar: "rgba(120, 204, 68, 0.55)",
    grid: "rgba(28, 46, 28, 0.6)",
    ticks: "#6B9C6B",
  };

  const chartDefaults = {
    responsive: true,
    maintainAspectRatio: false,
    plugins: { legend: { display: false } },
    scales: {
      x: {
        ticks: { color: chartColors.ticks, maxTicksLimit: 8 },
        grid: { color: chartColors.grid },
      },
      y: {
        ticks: { color: chartColors.ticks },
        grid: { color: chartColors.grid },
      },
    },
  };

  let hourlyChart, dailyChart;

  function adminToken() {
    return sessionStorage.getItem(TOKEN_KEY) || "";
  }

  function adminHeaders() {
    const t = adminToken();
    if (!t) return {};
    return { Authorization: "Bearer " + t };
  }

  async function adminFetch(path, options) {
    const r = await fetch(path, {
      ...options,
      headers: {
        "Content-Type": "application/json",
        ...adminHeaders(),
        ...(options && options.headers),
      },
    });
    if (r.status === 401) {
      throw new Error("Unauthorized — set Admin API token (AGGREGATOR_ADMIN_TOKEN)");
    }
    if (!r.ok) {
      const body = await r.text();
      throw new Error(body || r.statusText);
    }
    return r.json();
  }

  function formatTime(ts) {
    if (!ts) return "—";
    return new Date(ts * 1000).toLocaleString();
  }

  function setView(name) {
    document.querySelectorAll(".site-nav .tab").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.view === name);
    });
    document.querySelectorAll(".view-panel").forEach((panel) => {
      panel.classList.toggle("active", panel.id === "view-" + name);
    });
    const main = document.getElementById("main");
    main.classList.toggle("layout-overview", name === "overview");
    if (name === "nodes") loadNodes();
    if (name === "fleet") loadFleetForm();
    if (name === "add-node") refreshInstallCmdPlaceholder();
  }

  document.querySelectorAll(".site-nav .tab").forEach((btn) => {
    btn.addEventListener("click", () => setView(btn.dataset.view));
  });

  const tokenInput = document.getElementById("admin-token");
  tokenInput.value = adminToken();
  document.getElementById("admin-token-save").addEventListener("click", () => {
    sessionStorage.setItem(TOKEN_KEY, tokenInput.value.trim());
  });

  async function fetchNow() {
    const r = await fetch("/api/v1/aggregate/now");
    const d = await r.json();
    const w = d.total_watts || 0;
    const el = document.getElementById("total-watts");
    if (w >= 1000) {
      el.innerHTML = (w / 1000).toFixed(2) + "<span> kW</span>";
    } else {
      el.innerHTML = Math.round(w) + "<span> W</span>";
    }
    document.getElementById("active-nodes").textContent = d.active_nodes;
    document.getElementById("total-nodes").textContent = d.total_nodes;
    const latest = (d.nodes || []).reduce((m, n) => Math.max(m, n.last_seen || 0), 0);
    document.getElementById("last-updated").textContent = formatTime(latest);
  }

  async function fetchHealth() {
    const r = await fetch("/api/v1/healthz");
    const d = await r.json();
    const el = document.getElementById("health-status");
    el.textContent = d.status;
    el.className = d.status === "ok" ? "status-ok" : "status-degraded";
  }

  async function fetchHistory(granularity, days, canvasId, chartRef, label) {
    const r = await fetch(
      `/api/v1/aggregate/history?granularity=${granularity}&days=${days}`,
    );
    const d = await r.json();
    const labels = d.points.map((p) => {
      const dt = new Date(p.bucket);
      return granularity === "hour"
        ? dt.toLocaleString(undefined, { month: "short", day: "numeric", hour: "2-digit" })
        : dt.toLocaleDateString(undefined, { month: "short", day: "numeric" });
    });
    const watts = d.points.map((p) => p.avg_watts);
    const kwh = d.points.map((p) => p.kwh);
    const ctx = document.getElementById(canvasId).getContext("2d");
    const data = {
      labels,
      datasets: [
        {
          label,
          data: granularity === "day" ? kwh : watts,
          borderColor: chartColors.line,
          backgroundColor: granularity === "day" ? chartColors.bar : chartColors.fill,
          fill: granularity === "hour",
          tension: 0.2,
        },
      ],
    };
    if (chartRef) {
      chartRef.data = data;
      chartRef.update();
      return chartRef;
    }
    return new Chart(ctx, {
      type: granularity === "day" ? "bar" : "line",
      data,
      options: {
        ...chartDefaults,
        scales: {
          ...chartDefaults.scales,
          y: {
            ...chartDefaults.scales.y,
            title: {
              display: true,
              text: granularity === "day" ? "kWh" : "Watts",
              color: chartColors.ticks,
            },
          },
        },
      },
    });
  }

  async function refreshOverview() {
    await Promise.all([fetchNow(), fetchHealth()]);
    hourlyChart = await fetchHistory("hour", 7, "chart-hourly", hourlyChart, "Avg watts");
    dailyChart = await fetchHistory("day", 365, "chart-daily", dailyChart, "kWh");
  }

  async function loadNodes() {
    const msg = document.getElementById("nodes-msg");
    const tbody = document.getElementById("nodes-tbody");
    msg.textContent = "";
    tbody.innerHTML = "";
    try {
      const data = await adminFetch("/api/v1/admin/nodes");
      for (const node of data.nodes) {
        const tr = document.createElement("tr");
        tr.innerHTML = `
          <td class="mono">${escapeHtml(node.node_id)}</td>
          <td>${escapeHtml(node.status || "—")}</td>
          <td class="mono">${node.watts != null ? Math.round(node.watts) + " W" : "—"}</td>
          <td class="mono">${formatTime(node.last_seen)}</td>
          <td class="mono">${formatTime(node.reset_time)}</td>
          <td><input type="number" min="5" data-field="interval" value="${node.desired_push_interval_secs ?? node.push_interval_secs ?? ""}"></td>
          <td>
            <select data-field="payload">
              ${["summary", "full", "window"]
                .map(
                  (p) =>
                    `<option value="${p}" ${(node.desired_push_payload || node.push_payload) === p ? "selected" : ""}>${p}</option>`,
                )
                .join("")}
            </select>
          </td>
          <td><button type="button" class="btn btn-secondary" data-save="${escapeHtml(node.node_id)}">Save</button></td>`;
        tbody.appendChild(tr);
        if (node.status === "pending") {
          const approve = document.createElement("button");
          approve.type = "button";
          approve.className = "btn btn-primary";
          approve.textContent = "Approve";
          approve.style.marginLeft = "0.35rem";
          approve.dataset.approve = node.node_id;
          tr.cells[tr.cells.length - 1].appendChild(approve);
        }
      }
      tbody.querySelectorAll("[data-save]").forEach((btn) => {
        btn.addEventListener("click", () => saveNodePolicy(btn.dataset.save, btn.closest("tr")));
      });
      tbody.querySelectorAll("[data-approve]").forEach((btn) => {
        btn.addEventListener("click", () => approveNode(btn.dataset.approve));
      });
    } catch (e) {
      msg.className = "msg err";
      msg.textContent = String(e.message || e);
    }
  }

  async function saveNodePolicy(nodeId, row) {
    const interval = row.querySelector('[data-field="interval"]').value;
    const payload = row.querySelector('[data-field="payload"]').value;
    const body = {
      desired_push_interval_secs: Number(interval) || undefined,
      desired_push_payload: payload,
    };
    await adminFetch(`/api/v1/admin/nodes/${encodeURIComponent(nodeId)}`, {
      method: "PATCH",
      body: JSON.stringify(body),
    });
    const msg = document.getElementById("nodes-msg");
    msg.className = "msg ok";
    msg.textContent = "Saved policy for " + nodeId;
  }

  async function approveNode(nodeId) {
    await adminFetch(`/api/v1/admin/nodes/${encodeURIComponent(nodeId)}`, {
      method: "PATCH",
      body: JSON.stringify({ status: "active" }),
    });
    loadNodes();
  }

  async function loadFleetForm() {
    const msg = document.getElementById("fleet-msg");
    msg.textContent = "";
    try {
      const data = await adminFetch("/api/v1/admin/fleet");
      const form = document.getElementById("fleet-form");
      form.min_push_interval_secs.value = data.min_push_interval_secs;
      form.default_push_interval_secs.value = data.default_push_interval_secs;
      form.default_push_payload.value = data.default_push_payload;
      form.require_node_approval.checked = data.require_node_approval;
    } catch (e) {
      msg.className = "msg err";
      msg.textContent = String(e.message || e);
    }
  }

  document.getElementById("fleet-form").addEventListener("submit", async (ev) => {
    ev.preventDefault();
    const form = ev.target;
    const msg = document.getElementById("fleet-msg");
    const body = {
      min_push_interval_secs: Number(form.min_push_interval_secs.value),
      default_push_interval_secs: Number(form.default_push_interval_secs.value),
      default_push_payload: form.default_push_payload.value,
      require_node_approval: form.require_node_approval.checked,
    };
    try {
      await adminFetch("/api/v1/admin/fleet", { method: "PATCH", body: JSON.stringify(body) });
      msg.className = "msg ok";
      msg.textContent = "Fleet settings saved.";
    } catch (e) {
      msg.className = "msg err";
      msg.textContent = String(e.message || e);
    }
  });

  let lastEnrollmentToken = "";

  function refreshInstallCmdPlaceholder() {
    if (!lastEnrollmentToken) {
      document.getElementById("install-cmd").textContent =
        "Issue a token above to generate the install command.";
    }
  }

  function refreshInstallCmd(enrollmentToken) {
    const origin = window.location.origin.replace(/\/$/, "");
    lastEnrollmentToken = enrollmentToken;
    document.getElementById("install-cmd").textContent =
      `# If warptctl is already installed:\nsudo warptctl join --aggregator "${origin}" --token "${enrollmentToken}"\n\n# Or install and join in one step:\nsudo ./scripts/install.sh --aggregator "${origin}" --enrollment-token "${enrollmentToken}"`;
  }

  document.getElementById("enrollment-form").addEventListener("submit", async (ev) => {
    ev.preventDefault();
    const form = ev.target;
    const msg = document.getElementById("enrollment-msg");
    const out = document.getElementById("enrollment-token-out");
    msg.textContent = "";
    const hours = Number(form.expires_hours.value) || 24;
    try {
      const data = await adminFetch("/api/v1/admin/enrollments", {
        method: "POST",
        body: JSON.stringify({
          label: form.label.value.trim() || null,
          reserved_node_id: form.reserved_node_id.value.trim() || null,
          expires_in_secs: hours * 3600,
          max_uses: Number(form.max_uses.value) || 1,
        }),
      });
      msg.className = "msg ok";
      msg.textContent = "Enrollment token issued — copy now; it will not be shown again.";
      out.classList.remove("hidden");
      out.textContent = data.enrollment_token;
      refreshInstallCmd(data.enrollment_token);
    } catch (e) {
      msg.className = "msg err";
      msg.textContent = String(e.message || e);
    }
  });

  document.getElementById("copy-install").addEventListener("click", async () => {
    const text = document.getElementById("install-cmd").textContent;
    try {
      await navigator.clipboard.writeText(text);
      const m = document.getElementById("copy-msg");
      m.className = "msg ok";
      m.textContent = "Copied.";
    } catch (e) {
      document.getElementById("copy-msg").className = "msg err";
      document.getElementById("copy-msg").textContent = "Copy failed — select text manually.";
    }
  });

  function escapeHtml(value) {
    return String(value)
      .replaceAll("&", "&amp;")
      .replaceAll("<", "&lt;")
      .replaceAll(">", "&gt;")
      .replaceAll('"', "&quot;");
  }

  refreshOverview();
  refreshInstallCmdPlaceholder();
  setInterval(refreshOverview, 60000);
})();
