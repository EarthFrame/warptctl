import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  formatCost,
  formatKwh,
  formatWatts,
  type AppConfig,
  type MetricsSnapshot,
} from "./types";

const SETUP_KEY = "warpt-tray-setup-v1";

const titleEl = document.querySelector<HTMLElement>("#title")!;
const modeBadgeEl = document.querySelector<HTMLElement>("#mode-badge")!;
const totalWattsEl = document.querySelector<HTMLElement>("#total-watts")!;
const energyKwhEl = document.querySelector<HTMLElement>("#energy-kwh")!;
const costRowEl = document.querySelector<HTMLElement>("#cost-row")!;
const costLabelEl = document.querySelector<HTMLElement>("#cost-label")!;
const costValueEl = document.querySelector<HTMLElement>("#cost-value")!;
const energyRowEl = document.querySelector<HTMLElement>("#energy-row")!;
const fleetMetaRowEl = document.querySelector<HTMLElement>("#fleet-meta-row")!;
const fleetMetaEl = document.querySelector<HTMLElement>("#fleet-meta")!;
const componentListEl = document.querySelector<HTMLElement>("#component-list")!;
const statusDotEl = document.querySelector<HTMLElement>("#status-dot")!;
const statusTextEl = document.querySelector<HTMLElement>("#status-text")!;
const breakdownSection = document.querySelector<HTMLElement>("#breakdown")!;

function setStatus(kind: "ok" | "warn" | "offline", text: string) {
  statusDotEl.className = `status-dot ${kind}`;
  statusTextEl.textContent = text;
}

function renderLocal(snapshot: Extract<MetricsSnapshot, { kind: "local" }>) {
  const { metrics, about, electricity_rate } = snapshot;
  titleEl.textContent = metrics.hostname ?? "This machine";
  modeBadgeEl.textContent = "local";
  totalWattsEl.textContent = formatWatts(metrics.total.watts);

  energyRowEl.classList.remove("hidden");
  fleetMetaRowEl.classList.add("hidden");
  costRowEl.classList.remove("hidden");

  energyKwhEl.textContent = formatKwh(metrics.total.watt_hours_since_reset);
  const kwh = metrics.total.watt_hours_since_reset / 1000;
  costLabelEl.textContent = `Est. cost (@$${electricity_rate.toFixed(2)})`;
  costValueEl.textContent = formatCost(kwh, electricity_rate);

  breakdownSection.classList.remove("hidden");
  const rows: string[] = [];

  rows.push(componentRow("CPU", metrics.components.cpu.watts));
  for (const gpu of metrics.components.accelerators) {
    const label = gpu.model ? `GPU ${gpu.id} (${gpu.model})` : `GPU ${gpu.id}`;
    rows.push(componentRow(label, gpu.watts));
  }
  if (metrics.components.ram.watts > 0) {
    rows.push(componentRow("RAM", metrics.components.ram.watts));
  } else {
    rows.push(componentRow("RAM", null));
  }

  componentListEl.innerHTML = rows.join("");

  const sources = about?.measurement_sources.filter((s) => s.available).length ?? 0;
  const health = metrics.components.cpu.health?.status;
  if (health && health !== "ok") {
    setStatus("warn", `Daemon OK · ${sources} sources · CPU ${health}`);
  } else {
    setStatus("ok", `Daemon OK · ${sources} source${sources === 1 ? "" : "s"}`);
  }
}

function renderFleet(snapshot: Extract<MetricsSnapshot, { kind: "fleet" }>) {
  const { metrics } = snapshot;
  titleEl.textContent = "Fleet";
  modeBadgeEl.textContent = "fleet";
  totalWattsEl.textContent = formatWatts(metrics.total_watts);

  energyRowEl.classList.add("hidden");
  costRowEl.classList.add("hidden");
  fleetMetaRowEl.classList.remove("hidden");
  fleetMetaEl.textContent = `${metrics.active_nodes}/${metrics.total_nodes}`;

  breakdownSection.classList.remove("hidden");
  componentListEl.innerHTML = metrics.nodes
    .map((node) => {
      const watts = node.reachable && node.watts != null ? formatWatts(node.watts) : "—";
      const status = node.reachable ? "●" : "○ offline";
      const cls = node.reachable ? "node-row" : "node-row offline";
      return `<div class="${cls}">
        <span class="name">${escapeHtml(node.id)}</span>
        <span><span class="watts">${watts}</span><span class="status">${status}</span></span>
      </div>`;
    })
    .join("");

  setStatus(
    metrics.active_nodes === metrics.total_nodes ? "ok" : "warn",
    `${metrics.active_nodes} of ${metrics.total_nodes} nodes online`,
  );
}

function renderError(snapshot: Extract<MetricsSnapshot, { kind: "error" }>) {
  titleEl.textContent = snapshot.mode === "fleet" ? "Fleet" : "This machine";
  modeBadgeEl.textContent = snapshot.mode;
  totalWattsEl.textContent = "— W";
  energyKwhEl.textContent = "—";
  costValueEl.textContent = "—";
  componentListEl.innerHTML = "";
  setStatus("offline", snapshot.message);
}

function componentRow(name: string, watts: number | null): string {
  const value = watts == null || watts <= 0 ? "—" : formatWatts(watts);
  return `<div class="component-row">
    <span class="name">${escapeHtml(name)}</span>
    <span class="watts">${value}</span>
  </div>`;
}

function escapeHtml(value: string): string {
  return value
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function render(snapshot: MetricsSnapshot) {
  switch (snapshot.kind) {
    case "local":
      renderLocal(snapshot);
      break;
    case "fleet":
      renderFleet(snapshot);
      break;
    case "error":
      renderError(snapshot);
      break;
  }
}

async function loadInitial() {
  const snapshot = await invoke<MetricsSnapshot | null>("get_snapshot");
  if (snapshot) {
    render(snapshot);
  }
}

function wizardMode(): "local" | "fleet" {
  const checked = document.querySelector<HTMLInputElement>(
    'input[name="wizard-mode"]:checked',
  );
  return (checked?.value as "local" | "fleet") ?? "local";
}

function initWizard() {
  const overlay = document.querySelector<HTMLElement>("#wizard")!;
  if (localStorage.getItem(SETUP_KEY)) {
    return;
  }
  overlay.classList.remove("hidden");
  overlay.setAttribute("aria-hidden", "false");

  let step = 1;
  const step1 = document.querySelector<HTMLElement>("#wizard-step-1")!;
  const step2 = document.querySelector<HTMLElement>("#wizard-step-2")!;
  const backBtn = document.querySelector<HTMLButtonElement>("#wizard-back")!;
  const nextBtn = document.querySelector<HTMLButtonElement>("#wizard-next")!;
  const aggWrap = document.querySelector<HTMLElement>("#wizard-aggregator-wrap")!;
  const tokenWrap = document.querySelector<HTMLElement>("#wizard-token-wrap")!;

  const syncModeFields = () => {
    const fleet = wizardMode() === "fleet";
    aggWrap.classList.toggle("hidden", !fleet);
    tokenWrap.classList.toggle("hidden", !fleet);
  };

  document.querySelectorAll('input[name="wizard-mode"]').forEach((el) => {
    el.addEventListener("change", syncModeFields);
  });

  nextBtn.addEventListener("click", async () => {
    if (step === 1) {
      step = 2;
      step1.classList.add("hidden");
      step2.classList.remove("hidden");
      backBtn.classList.remove("hidden");
      nextBtn.textContent = "Finish";
      syncModeFields();
      return;
    }

    const mode = wizardMode();
    const config: AppConfig = {
      mode,
      daemon_url:
        document.querySelector<HTMLInputElement>("#wizard-daemon-url")!.value.trim() ||
        "http://127.0.0.1:8088",
      aggregator_url:
        document.querySelector<HTMLInputElement>("#wizard-aggregator-url")!.value.trim(),
      aggregator_token:
        document.querySelector<HTMLInputElement>("#wizard-aggregator-token")!.value,
      poll_interval_secs: 2,
      electricity_rate: 0.12,
    };
    await invoke("save_app_config", { config });
    localStorage.setItem(SETUP_KEY, "1");
    overlay.classList.add("hidden");
    overlay.setAttribute("aria-hidden", "true");
    loadInitial();
  });

  backBtn.addEventListener("click", () => {
    step = 1;
    step2.classList.add("hidden");
    step1.classList.remove("hidden");
    backBtn.classList.add("hidden");
    nextBtn.textContent = "Continue";
  });
}

window.addEventListener("DOMContentLoaded", () => {
  initWizard();
  loadInitial();

  listen<MetricsSnapshot>("metrics-updated", (event) => {
    render(event.payload);
  });

  listen<string>("metrics-error", (event) => {
    setStatus("offline", event.payload);
  });
});
