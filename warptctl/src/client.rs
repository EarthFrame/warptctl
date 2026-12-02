use serde_json::json;
use std::process::{Command, ExitStatus};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::config::{config_path, load_config, save_config};
use crate::fleet::join_fleet;

async fn fetch_metrics(daemon_url: &str) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()?;
    let url = format!(
        "{}/public/v1/warpt/power/metrics",
        daemon_url.trim_end_matches('/')
    );
    let resp = match client.get(&url).send().await {
        Ok(r) if r.status().is_success() => r.json::<serde_json::Value>().await?,
        Ok(r) => return Err(format!("daemon at {daemon_url} returned HTTP {}", r.status()).into()),
        Err(e) => {
            return Err(format!(
                "Cannot connect to warpt daemon at {daemon_url}: {e}\nIs the daemon running? (Run 'sudo warptctl daemon' or start the service)"
            ).into());
        }
    };
    Ok(resp)
}

pub fn format_utc_timestamp(ts: u64) -> String {
    let seconds_in_day = 86400;
    let days = (ts / seconds_in_day) as i64;
    let rem_seconds = (ts % seconds_in_day) as u32;

    let hour = rem_seconds / 3600;
    let min = (rem_seconds % 3600) / 60;
    let sec = rem_seconds % 60;

    let z = days + 719468;
    let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
    let doe = (z - era * 146097) as u32;
    let yoe = (doe - doe / 1024 + doe / 1461 - doe / 142441) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    format!("{year:04}-{m:02}-{d:02} {hour:02}:{min:02}:{sec:02} UTC")
}

pub fn format_duration(seconds: u64) -> String {
    if seconds < 60 {
        format!("{seconds}s")
    } else if seconds < 3600 {
        let mins = seconds / 60;
        let secs = seconds % 60;
        format!("{mins}m {secs}s")
    } else if seconds < 86400 {
        let hours = seconds / 3600;
        let mins = (seconds % 3600) / 60;
        format!("{hours}h {mins}m")
    } else {
        let days = seconds / 86400;
        let hours = (seconds % 86400) / 3600;
        format!("{days}d {hours}h")
    }
}

pub async fn run_status(
    daemon_url: &str,
    json_output: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let body = fetch_metrics(daemon_url).await?;

    if json_output {
        println!("{}", serde_json::to_string_pretty(&body)?);
        return Ok(());
    }

    let total = body.get("total").cloned().unwrap_or(json!({}));
    let watts = total.get("watts").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let joules = total
        .get("joules_since_reset")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let kwh = joules / 3_600_000.0;
    let hostname = body
        .get("hostname")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown");

    let reset_time = body
        .get("reset_time")
        .and_then(|v| v.as_u64())
        .or_else(|| total.get("reset_time").and_then(|v| v.as_u64()))
        .unwrap_or(0);

    let current_ts = body
        .get("timestamp")
        .and_then(|v| v.as_f64())
        .map(|t| t as u64)
        .unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0)
        });

    let reset_str = if reset_time > 0 {
        let utc = format_utc_timestamp(reset_time);
        let elapsed = current_ts.saturating_sub(reset_time);
        format!("{utc} ({} ago)", format_duration(elapsed))
    } else {
        "unknown".to_string()
    };

    let client = reqwest::Client::new();
    let about_url = format!(
        "{}/public/v1/warpt/power/about",
        daemon_url.trim_end_matches('/')
    );
    let sources = if let Ok(aresp) = client.get(&about_url).send().await {
        if let Ok(abody) = aresp.json::<serde_json::Value>().await {
            abody
                .get("measurement_sources")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter(|s| {
                            s.get("available")
                                .and_then(|a| a.as_bool())
                                .unwrap_or(false)
                        })
                        .filter_map(|s| s.get("name").and_then(|n| n.as_str()))
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_else(|| "none".to_string())
        } else {
            "unknown".to_string()
        }
    } else {
        "unknown".to_string()
    };

    println!("Host:             {hostname}");
    println!("Power draw:       {watts:.2} W");
    println!("Energy consumed:  {kwh:.6} kWh ({joules:.2} J)");
    println!("Last reset:       {reset_str}");
    println!("Active sources:   {sources}");
    Ok(())
}

pub async fn run_current_watts(daemon_url: &str) -> Result<(), Box<dyn std::error::Error>> {
    let body = fetch_metrics(daemon_url).await?;
    let total = body.get("total").cloned().unwrap_or(json!({}));
    let watts = total.get("watts").and_then(|v| v.as_f64()).unwrap_or(0.0);
    println!("{watts:.2}");
    Ok(())
}

pub async fn run_kwh(daemon_url: &str) -> Result<(), Box<dyn std::error::Error>> {
    let body = fetch_metrics(daemon_url).await?;
    let total = body.get("total").cloned().unwrap_or(json!({}));
    let joules = total
        .get("joules_since_reset")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let kwh = joules / 3_600_000.0;
    println!("{kwh:.6}");
    Ok(())
}

pub async fn run_wh(daemon_url: &str) -> Result<(), Box<dyn std::error::Error>> {
    let body = fetch_metrics(daemon_url).await?;
    let total = body.get("total").cloned().unwrap_or(json!({}));
    let joules = total
        .get("joules_since_reset")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let wh = joules / 3600.0;
    println!("{wh:.4}");
    Ok(())
}

pub async fn run_cost(daemon_url: &str, rate: f64) -> Result<(), Box<dyn std::error::Error>> {
    let body = fetch_metrics(daemon_url).await?;
    let total = body.get("total").cloned().unwrap_or(json!({}));
    let joules = total
        .get("joules_since_reset")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let kwh = joules / 3_600_000.0;
    let cost = kwh * rate;
    println!("Energy: {kwh:.6} kWh");
    println!("Cost at ${rate:.2}/kWh: ${cost:.4}");
    Ok(())
}

pub async fn run_measure(
    daemon_url: &str,
    rate: f64,
    json_output: bool,
    cmd: &[String],
) -> Result<i32, Box<dyn std::error::Error>> {
    if cmd.is_empty() {
        return Err("No command specified to measure".into());
    }

    let start_metrics = fetch_metrics(daemon_url).await?;
    let start_total = start_metrics.get("total").cloned().unwrap_or(json!({}));
    let start_joules = start_total
        .get("joules_since_reset")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let start_watts = start_total
        .get("watts")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let cmd_str = cmd.join(" ");

    eprintln!("[power] Starting measurement: {cmd_str}");
    eprintln!("[power] Initial reading: {start_watts:.1}W");

    let start_instant = Instant::now();
    let status: ExitStatus = Command::new(&cmd[0]).args(&cmd[1..]).status()?;
    let duration_secs = start_instant.elapsed().as_secs_f64();

    let end_metrics = match fetch_metrics(daemon_url).await {
        Ok(m) => m,
        _ => start_metrics.clone(),
    };

    let end_total = end_metrics.get("total").cloned().unwrap_or(json!({}));
    let end_joules = end_total
        .get("joules_since_reset")
        .and_then(|v| v.as_f64())
        .unwrap_or(start_joules);

    let joules_consumed = if end_joules >= start_joules {
        end_joules - start_joules
    } else {
        0.0
    };
    let watt_hours = joules_consumed / 3600.0;
    let kwh = watt_hours / 1000.0;
    let avg_watts = if duration_secs > 0.0 {
        joules_consumed / duration_secs
    } else {
        start_watts
    };
    let cost = kwh * rate;

    eprintln!("\n========================================");
    eprintln!("ENERGY REPORT");
    eprintln!("========================================");
    eprintln!("Command:    {cmd_str}");
    eprintln!("Duration:   {duration_secs:.2} s");
    eprintln!("Avg Power:  {avg_watts:.2} W");
    eprintln!("Total:      {joules_consumed:.2} J");
    eprintln!("            {watt_hours:.4} Wh");
    eprintln!("            {kwh:.6} kWh");
    eprintln!("Est. Cost:  ${cost:.4} (at ${rate:.2}/kWh)");
    eprintln!("========================================\n");

    if json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command": cmd,
                "kilowatt_hours": kwh,
                "watt_hours": watt_hours,
                "joules": joules_consumed,
                "duration_seconds": duration_secs,
                "avg_watts": avg_watts,
                "cost_usd": cost,
                "exit_code": status.code().unwrap_or(1),
            }))?
        );
    }

    Ok(status.code().unwrap_or(1))
}

pub async fn run_join(
    aggregator_url: &str,
    token: &str,
    node_id: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    eprintln!("Enrolling node with fleet aggregator at {aggregator_url}...");
    let resp = join_fleet(aggregator_url, token, node_id, 60, "summary")
        .await
        .map_err(|e| format!("Fleet enrollment failed: {e}"))?;

    let path = config_path();
    let mut config = load_config();
    config.fleet.push_enabled = true;
    config.fleet.aggregator_url = Some(aggregator_url.to_string());
    config.fleet.node_id = Some(resp.node_id.clone());
    config.fleet.node_secret = Some(resp.node_secret);
    config.fleet.push_interval_secs = resp.push_interval_secs;
    config.fleet.allow_remote_policy = true;

    save_config(&path, &config)?;
    println!("Successfully joined fleet as '{}'!", resp.node_id);
    println!("Configuration saved to {}", path.display());
    println!(
        "Push telemetry active at interval: {}s",
        resp.push_interval_secs
    );
    Ok(())
}

pub fn run_config_cmd(
    action: &str,
    key: Option<&str>,
    val: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    let path = config_path();
    let mut config = load_config();

    match action {
        "show" => {
            println!("{}", toml::to_string_pretty(&config)?);
        }
        "get" => {
            let k = key.ok_or(
                "Specify key to get (e.g. daemon.sample_interval_ms, fleet.push_interval_secs)",
            )?;
            match k {
                "daemon.addr" => println!("{}", config.daemon.addr),
                "daemon.sample_interval_ms" => println!("{}", config.daemon.sample_interval_ms),
                "daemon.mask_hostname" => println!("{}", config.daemon.mask_hostname),
                "fleet.push_enabled" => println!("{}", config.fleet.push_enabled),
                "fleet.aggregator_url" => {
                    println!("{}", config.fleet.aggregator_url.as_deref().unwrap_or(""))
                }
                "fleet.node_id" => println!("{}", config.fleet.node_id.as_deref().unwrap_or("")),
                "fleet.push_interval_secs" => println!("{}", config.fleet.push_interval_secs),
                _ => return Err(format!("Unknown configuration key '{k}'").into()),
            }
        }
        "set" => {
            let k = key.ok_or("Specify key to set")?;
            let v = val.ok_or("Specify value to set")?;
            match k {
                "daemon.addr" => config.daemon.addr = v.to_string(),
                "daemon.sample_interval_ms" => config.daemon.sample_interval_ms = v.parse()?,
                "daemon.mask_hostname" => config.daemon.mask_hostname = v.parse()?,
                "fleet.push_enabled" => config.fleet.push_enabled = v.parse()?,
                "fleet.aggregator_url" => config.fleet.aggregator_url = Some(v.to_string()),
                "fleet.node_id" => config.fleet.node_id = Some(v.to_string()),
                "fleet.push_interval_secs" => config.fleet.push_interval_secs = v.parse()?,
                _ => return Err(format!("Unknown configuration key '{k}'").into()),
            }
            save_config(&path, &config)?;
            println!("Updated {k} = {v}");
        }
        other => {
            return Err(
                format!("Unknown config action '{other}'. Use 'show', 'get', or 'set'.").into(),
            )
        }
    }
    Ok(())
}

pub async fn run_measure_compat() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("powermeasure — Measure energy consumption of a command\n");
        println!("Usage:\n  powermeasure [OPTIONS] [--] <COMMAND...>\n");
        println!("Options:");
        println!("  --daemon-url <URL>    warpt daemon URL (default: http://127.0.0.1:8088 or $POWER_DAEMON_URL)");
        println!("  --rate <RATE>         Electricity rate in $/kWh (default: 0.12)");
        println!("  --json                Output JSON summary to stdout");
        println!("  -h, --help            Print help\n");
        println!("Examples:");
        println!("  powermeasure bwa mem ref.fa reads.fq");
        println!("  powermeasure --rate 0.15 -- python training.py");
        return Ok(());
    }

    let daemon_url =
        std::env::var("POWER_DAEMON_URL").unwrap_or_else(|_| "http://127.0.0.1:8088".into());
    let mut rate = 0.12;
    let mut json_output = false;
    let mut cmd_start = 0;

    let mut i = 0;
    while i < args.len() {
        if args[i] == "--daemon-url" && i + 1 < args.len() {
            i += 2;
        } else if args[i] == "--rate" && i + 1 < args.len() {
            if let Ok(r) = args[i + 1].parse() {
                rate = r;
            }
            i += 2;
        } else if args[i] == "--json" {
            json_output = true;
            i += 1;
        } else if args[i] == "--" {
            cmd_start = i + 1;
            break;
        } else if !args[i].starts_with('-') {
            cmd_start = i;
            break;
        } else {
            i += 1;
        }
    }

    let cmd = if cmd_start < args.len() {
        &args[cmd_start..]
    } else {
        &[]
    };

    let code = run_measure(&daemon_url, rate, json_output, cmd).await?;
    std::process::exit(code);
}

pub async fn run_power_client_compat() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "--help" || a == "-h") {
        println!("power-client — Power consumption monitor for computational workflows\n");
        println!("Usage:\n  power-client [OPTIONS] <COMMAND>\n");
        println!("Commands:");
        println!("  current                    Show current power draw in watts");
        println!("  kwh                        Show kWh consumed since daemon start");
        println!("  wh                         Show Wh consumed since daemon start");
        println!("  cost [--rate RATE]         Show energy cost");
        println!("  wrap [--] <COMMAND...>     Wrap and measure a command");
        return Ok(());
    }

    let daemon_url =
        std::env::var("POWER_DAEMON_URL").unwrap_or_else(|_| "http://127.0.0.1:8088".into());

    let cmd = &args[0];
    match cmd.as_str() {
        "current" => run_current_watts(&daemon_url).await,
        "kwh" => run_kwh(&daemon_url).await,
        "wh" => run_wh(&daemon_url).await,
        "cost" => {
            let mut rate = 0.12;
            for (idx, arg) in args.iter().enumerate() {
                if arg == "--rate" && idx + 1 < args.len() {
                    if let Ok(r) = args[idx + 1].parse() {
                        rate = r;
                    }
                }
            }
            run_cost(&daemon_url, rate).await
        }
        "wrap" => {
            let mut cmd_start = 1;
            let mut rate = 0.12;
            for (idx, arg) in args.iter().enumerate().skip(1) {
                if arg == "--rate" && idx + 1 < args.len() {
                    if let Ok(r) = args[idx + 1].parse() {
                        rate = r;
                    }
                } else if arg == "--" {
                    cmd_start = idx + 1;
                    break;
                } else if !arg.starts_with('-') {
                    cmd_start = idx;
                    break;
                }
            }
            let subcmd = if cmd_start < args.len() {
                &args[cmd_start..]
            } else {
                &[]
            };
            let code = run_measure(&daemon_url, rate, true, subcmd).await?;
            std::process::exit(code);
        }
        other => Err(format!("Unknown power-client command '{other}'").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_utc_timestamp() {
        assert_eq!(format_utc_timestamp(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(format_utc_timestamp(86400), "1970-01-02 00:00:00 UTC");
        assert_eq!(format_utc_timestamp(1730760000), "2024-11-04 22:40:00 UTC");
    }

    #[test]
    fn test_format_duration() {
        assert_eq!(format_duration(45), "45s");
        assert_eq!(format_duration(125), "2m 5s");
        assert_eq!(format_duration(3665), "1h 1m");
        assert_eq!(format_duration(90000), "1d 1h");
    }
}
