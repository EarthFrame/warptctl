import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { AppConfig, AppMode } from "./types";

const form = document.querySelector<HTMLFormElement>("#settings-form")!;
const daemonUrlEl = document.querySelector<HTMLInputElement>("#daemon-url")!;
const aggregatorUrlEl = document.querySelector<HTMLInputElement>("#aggregator-url")!;
const aggregatorTokenEl = document.querySelector<HTMLInputElement>("#aggregator-token")!;
const pollIntervalEl = document.querySelector<HTMLInputElement>("#poll-interval")!;
const electricityRateEl = document.querySelector<HTMLInputElement>("#electricity-rate")!;
const testBtn = document.querySelector<HTMLButtonElement>("#test-btn")!;
const testResultEl = document.querySelector<HTMLElement>("#test-result")!;
const saveResultEl = document.querySelector<HTMLElement>("#save-result")!;

function selectedMode(): AppMode {
  const checked = form.querySelector<HTMLInputElement>('input[name="mode"]:checked');
  return (checked?.value as AppMode) ?? "local";
}

function fillForm(config: AppConfig) {
  const modeInput = form.querySelector<HTMLInputElement>(
    `input[name="mode"][value="${config.mode}"]`,
  );
  if (modeInput) {
    modeInput.checked = true;
  }
  daemonUrlEl.value = config.daemon_url;
  aggregatorUrlEl.value = config.aggregator_url;
  aggregatorTokenEl.value = config.aggregator_token;
  pollIntervalEl.value = String(config.poll_interval_secs);
  electricityRateEl.value = String(config.electricity_rate);
}

function readForm(): AppConfig {
  return {
    mode: selectedMode(),
    daemon_url: daemonUrlEl.value.trim(),
    aggregator_url: aggregatorUrlEl.value.trim(),
    aggregator_token: aggregatorTokenEl.value,
    poll_interval_secs: Number(pollIntervalEl.value) || 2,
    electricity_rate: Number(electricityRateEl.value) || 0.12,
  };
}

function setMessage(el: HTMLElement, text: string, kind: "ok" | "err" | "") {
  el.textContent = text;
  el.className = kind ? `${el.classList.contains("test-result") ? "test-result" : "save-result"} ${kind}` : el.className;
  if (kind === "ok") {
    el.className = `${el.classList.contains("test-result") ? "test-result" : "save-result"} ok`;
  } else if (kind === "err") {
    el.className = `${el.classList.contains("test-result") ? "test-result" : "save-result"} err`;
  }
}

async function loadConfig() {
  const config = await invoke<AppConfig>("get_config");
  fillForm(config);
}

window.addEventListener("DOMContentLoaded", () => {
  loadConfig();

  listen("config-updated", () => {
    loadConfig();
  });

  testBtn.addEventListener("click", async () => {
    setMessage(testResultEl, "Testing…", "");
    const mode = selectedMode();
    const result = await invoke<{ ok: boolean; message: string }>("test_connection", {
      mode,
      daemon_url: daemonUrlEl.value.trim(),
      aggregator_url: aggregatorUrlEl.value.trim(),
      aggregator_token: aggregatorTokenEl.value,
    });
    setMessage(testResultEl, result.message, result.ok ? "ok" : "err");
  });

  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    setMessage(saveResultEl, "", "");
    try {
      await invoke("save_app_config", { config: readForm() });
      setMessage(saveResultEl, "Settings saved.", "ok");
    } catch (err) {
      setMessage(saveResultEl, String(err), "err");
    }
  });
});
