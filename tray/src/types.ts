export type AppMode = "local" | "fleet";

export interface AppConfig {
  mode: AppMode;
  daemon_url: string;
  aggregator_url: string;
  aggregator_token: string;
  poll_interval_secs: number;
  electricity_rate: number;
}

export interface Component {
  watts: number;
  joules_since_reset: number;
  watt_hours_since_reset: number;
  reset_time: number;
  health?: { status: string; last_error?: string };
}

export interface Accelerator {
  id: number;
  type: string;
  model: string;
  watts: number;
  joules_since_reset: number;
  watt_hours_since_reset: number;
  reset_time: number;
}

export interface MetricsResponse {
  hostname?: string;
  timestamp: number;
  reset_time: number;
  error_count: number;
  components: {
    cpu: Component;
    ram: Component;
    storage: Component;
    accelerators: Accelerator[];
  };
  total: {
    watts: number;
    joules_since_reset: number;
    watt_hours_since_reset: number;
  };
}

export interface SourceInfo {
  name: string;
  description: string;
  available: boolean;
}

export interface AboutResponse {
  daemon: {
    name: string;
    version: string;
    hostname?: string;
    uptime_seconds: number;
  };
  measurement_sources: SourceInfo[];
  reset_time: number;
}

export interface FleetNode {
  id: string;
  reachable: boolean;
  watts?: number;
  last_seen?: string;
  error?: string;
}

export interface FleetNow {
  total_watts: number;
  active_nodes: number;
  total_nodes: number;
  nodes: FleetNode[];
}

export type MetricsSnapshot =
  | {
      kind: "local";
      metrics: MetricsResponse;
      about?: AboutResponse;
      electricity_rate: number;
      stale: boolean;
    }
  | {
      kind: "fleet";
      metrics: FleetNow;
      stale: boolean;
    }
  | {
      kind: "error";
      message: string;
      mode: AppMode;
      stale: boolean;
    };

export function formatWatts(watts: number): string {
  if (watts >= 1000) {
    return `${(watts / 1000).toFixed(1)} kW`;
  }
  if (watts >= 100) {
    return `${watts.toFixed(0)} W`;
  }
  return `${watts.toFixed(1)} W`;
}

export function formatKwh(wh: number): string {
  const kwh = wh / 1000;
  if (kwh >= 10) {
    return `${kwh.toFixed(1)} kWh`;
  }
  return `${kwh.toFixed(2)} kWh`;
}

export function formatCost(kwh: number, rate: number): string {
  return `$${(kwh * rate).toFixed(2)}`;
}
