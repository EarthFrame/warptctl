# Aggregator administration

This guide covers operational tasks for the fleet power aggregator.

## Host migration

To move the aggregator dashboard and all its history to a new machine:

### 1. Prepare the destination
On the new host, clone the repository and ensure Docker is installed.

```bash
git clone <repo-url>
cd deploy/aggregator
./setup.sh
```

### 2. Stop the current aggregator
Stopping the service ensures that all in-memory metrics are flushed to disk and hourly/daily buckets are sealed.

```bash
# On the OLD host
cd deploy/aggregator
make down
```

### 3. Transfer data and config
Transfer the telemetry data and your configuration files. The data is stored in the `aggregator-data` volume (or a bind-mount if you've customized it). By default, it's usually at `./data` if using local bind mounts or managed by Docker.

If you are using the default `docker-compose.yml`, the volume is named `aggregator-data`. You can find its path with `docker volume inspect aggregator_aggregator-data`.

```bash
# Example using rsync from the OLD host to the NEW host
rsync -a .env config/nodes.yaml data/ user@new-host:/path/to/warpt-daemon/deploy/aggregator/
```

### 4. Update networking
*   **Tailscale:** Ensure the new host is logged into Tailscale and has access to the nodes listed in `nodes.yaml`.
*   **Cloudflare:** If using a Cloudflare Tunnel, the `TUNNEL_TOKEN` in `.env` can usually be reused, but you may need to update the tunnel configuration in the Cloudflare dashboard to point to the new connector.

### 5. Start on the new host
```bash
# On the NEW host
cd deploy/aggregator
make up
make check
```

## Backup and restore

The aggregator is designed to be "crash-safe" and uses an append-only event log as the source of truth.

*   **Source of truth:** `/data/events.jsonl`
*   **Aggregated history:** `/data/rollups/`
*   **Operational state:** `/data/aggregator.db` (Safe to delete; rebuilt from `events.jsonl` on startup)

### Simple backup
A simple nightly `tar` of the `/data` directory is sufficient for backups.

```bash
tar -czf aggregator-backup-$(date +%F).tar.gz deploy/aggregator/data/
```

## Troubleshooting connectivity

If nodes are appearing as "Unreachable" on the dashboard:

1.  **Run verification:** Use `make verify` to see specific error messages for each node.
2.  **Check Tailscale:** Run `tailscale status` to ensure the aggregator can see the node's Tailscale IP.
3.  **Check Node Access:** Ensure the node's `ALLOWED_IPS` includes the aggregator's Tailscale IP.
4.  **Check DNS:** If using `.ts.net` hostnames, ensure Tailscale DNS is working correctly on the host.

## Managing nodes

To add or remove machines from the dashboard, edit `deploy/aggregator/config/nodes.yaml`. The aggregator detects changes to this file automatically within 60 seconds (or your configured poll interval), but you can force a reload with:

```bash
make restart
```
