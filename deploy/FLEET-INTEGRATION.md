# Fleet integration checklist

Manual verification after push-first onboarding. Overview: **[README.md](README.md)** · **[FLEET-ONBOARDING.md](FLEET-ONBOARDING.md)**.

## Prerequisites

- `make release` completed
- Python 3.11+ with aggregator dev deps: `cd aggregator && pip install -e ".[dev]"`

## A. Aggregator join + ingest (automated)

```sh
cd aggregator
pytest tests/test_fleet_api.py -v
```

Expect: join returns `node_id` + `node_secret`, ingest updates aggregate snapshot.

## B. Admin policy (optional)

With `AGGREGATOR_ADMIN_TOKEN=test-admin`:

```sh
export AGGREGATOR_ADMIN_TOKEN=test-admin
# Start app with token set, then:
curl -s -H "Authorization: Bearer test-admin" http://127.0.0.1:8090/api/v1/admin/fleet | jq .
```

PATCH fleet defaults and confirm `data/meta.json` contains `fleet_settings`.

## C. End-to-end (manual)

1. Start aggregator locally with `AGGREGATOR_ADMIN_TOKEN=admin`.
2. `POST /api/v1/admin/enrollments` to create a token, then `install.sh --user --aggregator http://127.0.0.1:8090 --enrollment-token we_…`.
3. Within ~60s, open dashboard **Overview** — `total_nodes` ≥ 1.
4. Open **Nodes** — row shows watts and `last_seen`.

## D. Tray fleet mode

1. `make tray-dev` with daemon + aggregator running.
2. Complete tray first-run wizard → fleet mode with aggregator URL + API token (`AGGREGATOR_API_TOKEN` read-only token or `AGGREGATOR_ADMIN_TOKEN`).
3. Popover shows fleet totals and per-node breakdown.
