//! OpenAPI 3.1 spec and /help endpoint.
//!
//! The spec is built as a static JSON value — no code-gen dependency needed.
//! /openapi.json  returns the machine-readable spec
//! /help          returns a human-readable plain-text summary

use axum::response::{IntoResponse, Response};
use axum::http::{header, StatusCode};
use serde_json::{json, Value};

/// Full OpenAPI 3.1 specification for the power daemon API.
pub fn spec() -> Value {
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "Power Daemon",
            "version": env!("CARGO_PKG_VERSION"),
            "description": "Node-level power measurement daemon. Reads CPU, GPU, and other \
                            component power from RAPL, NVML, Tegra, cpufreq, and powermetrics \
                            depending on the host platform."
        },
        "paths": {
            "/health": {
                "get": {
                    "operationId": "health",
                    "summary": "Liveness check",
                    "description": "Returns 200 OK when the daemon is running. Suitable for \
                                    load-balancer health checks; requires no authentication.",
                    "responses": {
                        "200": {
                            "description": "Daemon is healthy",
                            "content": {
                                "application/json": {
                                    "schema": { "$ref": "#/components/schemas/HealthResponse" },
                                    "example": { "status": "ok" }
                                }
                            }
                        }
                    }
                }
            },
            "/metrics": {
                "get": {
                    "operationId": "getMetrics",
                    "summary": "Current power and cumulative energy",
                    "description": "Returns the latest power readings (watts) and cumulative \
                                    energy (joules) since the daemon last reset for each \
                                    component. Clients compute average power over a window by \
                                    differencing two snapshots: avg_W = ΔJ / Δt.",
                    "responses": {
                        "200": {
                            "description": "Power metrics snapshot",
                            "content": {
                                "application/json": {
                                    "schema": { "$ref": "#/components/schemas/MetricsResponse" }
                                }
                            }
                        }
                    }
                }
            },
            "/about": {
                "get": {
                    "operationId": "getAbout",
                    "summary": "Daemon metadata and active measurement sources",
                    "description": "Returns daemon version, hostname, uptime, and the list of \
                                    power sources that were found and activated at startup.",
                    "responses": {
                        "200": {
                            "description": "Daemon metadata",
                            "content": {
                                "application/json": {
                                    "schema": { "$ref": "#/components/schemas/AboutResponse" }
                                }
                            }
                        }
                    }
                }
            },
            "/openapi.json": {
                "get": {
                    "operationId": "getOpenApiSpec",
                    "summary": "OpenAPI 3.1 specification",
                    "description": "This document.",
                    "responses": {
                        "200": {
                            "description": "OpenAPI spec",
                            "content": { "application/json": {} }
                        }
                    }
                }
            },
            "/help": {
                "get": {
                    "operationId": "getHelp",
                    "summary": "Human-readable API reference",
                    "description": "Plain-text summary of all endpoints.",
                    "responses": {
                        "200": {
                            "description": "Help text",
                            "content": { "text/plain": {} }
                        }
                    }
                }
            }
        },
        "components": {
            "schemas": {
                "HealthResponse": {
                    "type": "object",
                    "required": ["status"],
                    "properties": {
                        "status": {
                            "type": "string",
                            "enum": ["ok"],
                            "description": "Always \"ok\" when the daemon is running."
                        }
                    }
                },
                "MetricsResponse": {
                    "type": "object",
                    "required": ["hostname", "timestamp", "reset_time", "components", "total"],
                    "properties": {
                        "hostname": {
                            "type": "string",
                            "description": "Hostname of the measured node."
                        },
                        "timestamp": {
                            "type": "integer",
                            "format": "int64",
                            "description": "Unix timestamp (seconds) of this snapshot."
                        },
                        "reset_time": {
                            "type": "integer",
                            "format": "int64",
                            "description": "Unix timestamp when energy counters were last zeroed \
                                            (daemon start or component recovery)."
                        },
                        "components": { "$ref": "#/components/schemas/Components" },
                        "total": { "$ref": "#/components/schemas/Total" }
                    }
                },
                "Components": {
                    "type": "object",
                    "required": ["cpu", "ram", "storage", "accelerators"],
                    "properties": {
                        "cpu": { "$ref": "#/components/schemas/Component" },
                        "ram": { "$ref": "#/components/schemas/Component" },
                        "storage": { "$ref": "#/components/schemas/Component" },
                        "accelerators": {
                            "type": "array",
                            "items": { "$ref": "#/components/schemas/Accelerator" },
                            "description": "GPUs, TPUs, or other compute accelerators."
                        }
                    }
                },
                "Component": {
                    "type": "object",
                    "required": ["watts", "joules_since_reset", "reset_time"],
                    "properties": {
                        "watts": {
                            "type": "number",
                            "format": "double",
                            "description": "Current instantaneous power draw."
                        },
                        "joules_since_reset": {
                            "type": "number",
                            "format": "double",
                            "description": "Cumulative energy consumed since reset_time."
                        },
                        "reset_time": {
                            "type": "integer",
                            "format": "int64",
                            "description": "Unix timestamp of this component's last counter reset. \
                                            May differ from the top-level reset_time if the \
                                            component recovered from a read error independently."
                        },
                        "health": {
                            "oneOf": [
                                { "$ref": "#/components/schemas/ComponentHealth" },
                                { "type": "null" }
                            ],
                            "description": "Present only when the last read produced an error."
                        }
                    }
                },
                "ComponentHealth": {
                    "type": "object",
                    "required": ["status"],
                    "properties": {
                        "status": {
                            "type": "string",
                            "enum": ["ok", "error"],
                            "description": "\"error\" when the most recent read failed."
                        },
                        "last_error": {
                            "type": "string",
                            "description": "Error message from the most recent failed read."
                        }
                    }
                },
                "Accelerator": {
                    "type": "object",
                    "required": ["id", "type", "model", "watts", "joules_since_reset", "reset_time"],
                    "properties": {
                        "id": {
                            "type": "integer",
                            "description": "Zero-based index of this accelerator."
                        },
                        "type": {
                            "type": "string",
                            "examples": ["gpu", "tpu", "lpu"],
                            "description": "Accelerator class."
                        },
                        "model": {
                            "type": "string",
                            "examples": ["NVIDIA A100", "Tegra GPU"],
                            "description": "Device model string as reported by the driver."
                        },
                        "watts": { "type": "number", "format": "double" },
                        "joules_since_reset": { "type": "number", "format": "double" },
                        "reset_time": { "type": "integer", "format": "int64" }
                    }
                },
                "Total": {
                    "type": "object",
                    "required": ["watts", "joules_since_reset"],
                    "properties": {
                        "watts": {
                            "type": "number",
                            "format": "double",
                            "description": "Sum of all active component power readings."
                        },
                        "joules_since_reset": {
                            "type": "number",
                            "format": "double",
                            "description": "Sum of all component joules_since_reset values."
                        }
                    }
                },
                "AboutResponse": {
                    "type": "object",
                    "required": ["daemon", "measurement_sources", "reset_time"],
                    "properties": {
                        "daemon": { "$ref": "#/components/schemas/DaemonInfo" },
                        "measurement_sources": {
                            "type": "array",
                            "items": { "$ref": "#/components/schemas/SourceInfo" }
                        },
                        "reset_time": { "type": "integer", "format": "int64" }
                    }
                },
                "DaemonInfo": {
                    "type": "object",
                    "required": ["name", "version", "hostname", "uptime_seconds"],
                    "properties": {
                        "name": { "type": "string" },
                        "version": { "type": "string" },
                        "hostname": { "type": "string" },
                        "uptime_seconds": { "type": "integer", "format": "int64" }
                    }
                },
                "SourceInfo": {
                    "type": "object",
                    "required": ["name", "description", "available"],
                    "properties": {
                        "name": {
                            "type": "string",
                            "examples": ["rapl", "nvml", "tegra", "cpufreq", "powermetrics"]
                        },
                        "description": { "type": "string" },
                        "available": {
                            "type": "boolean",
                            "description": "Whether this source was successfully activated."
                        }
                    }
                }
            }
        }
    })
}

/// GET /openapi.json
pub async fn openapi() -> Response {
    let body = serde_json::to_string_pretty(&spec()).unwrap_or_default();
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json")],
        body,
    )
        .into_response()
}

/// GET /help  — plain-text human-readable API reference
pub async fn help() -> Response {
    let text = format!(
        r#"power-daemon {version}

ENDPOINTS
─────────────────────────────────────────────────────────────────────────────

GET /health
  Liveness check. Returns 200 {{"status":"ok"}} when the daemon is running.
  Use for load-balancer probes.

GET /metrics
  Current power snapshot. Returns watts (instantaneous) and joules_since_reset
  (cumulative) for cpu, ram, storage, and each accelerator, plus a total.

  To compute average power over a window:
    t1 = GET /metrics  →  save total.joules_since_reset and timestamp
    t2 = GET /metrics  →  save total.joules_since_reset and timestamp
    avg_watts = (t2.joules - t1.joules) / (t2.timestamp - t1.timestamp)

  If reset_time differs between snapshots a counter reset occurred; discard
  that window or handle the gap explicitly.

GET /about
  Daemon version, hostname, uptime, and the list of power sources that were
  found and activated at startup (e.g. rapl, nvml, tegra, cpufreq).

GET /openapi.json
  OpenAPI 3.1 specification for this API (machine-readable).

GET /help
  This page.

POWER SOURCES
─────────────────────────────────────────────────────────────────────────────

  rapl          Intel/AMD CPU power via RAPL energy counters (Linux x86)
  nvml          NVIDIA GPU power via NVML (requires --features nvidia)
  tegra         Jetson CPU/SoC/GPU power via INA3221 hwmon (Linux ARM)
  cpufreq       Estimated CPU power from frequency (Raspberry Pi / generic ARM)
  powermetrics  CPU + integrated GPU power via powermetrics (macOS)

  All sources that initialise successfully are active simultaneously.
  Run GET /about to see which are active on this node.

NOTES
─────────────────────────────────────────────────────────────────────────────

  All timestamps are Unix epoch seconds (UTC).
  Energy is in joules; power is in watts.
  RAPL accuracy: ±15–20%.  NVML accuracy: ±2–5%.  cpufreq: estimate only.

  Full spec:  GET /openapi.json
"#,
        version = env!("CARGO_PKG_VERSION")
    );

    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        text,
    )
        .into_response()
}
