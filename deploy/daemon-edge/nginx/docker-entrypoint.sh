#!/bin/sh
set -eu

RATE_LIMIT_RPS="${RATE_LIMIT_RPS:-10}"
RATE_LIMIT_BURST="${RATE_LIMIT_BURST:-20}"
export RATE_LIMIT_RPS RATE_LIMIT_BURST

if [ -n "${ALLOWED_IPS:-}" ]; then
    ALLOWED_IP_GEO_BLOCKS="default 0;"
    OLD_IFS=$IFS
    IFS=','
    for ip in $ALLOWED_IPS; do
        ip=$(echo "$ip" | tr -d ' ')
        [ -z "$ip" ] && continue
        ALLOWED_IP_GEO_BLOCKS="${ALLOWED_IP_GEO_BLOCKS}
    ${ip} 1;"
    done
    IFS=$OLD_IFS
else
    ALLOWED_IP_GEO_BLOCKS="default 1;"
fi

export ALLOWED_IP_GEO_BLOCKS

TAILSCALE_BIND_ADDR="${TAILSCALE_BIND_ADDR:-127.0.0.1}"
export TAILSCALE_BIND_ADDR

envsubst '${RATE_LIMIT_RPS}' \
    < /etc/nginx/templates/nginx.conf.template \
    > /etc/nginx/nginx.conf

envsubst '${DAEMON_UPSTREAM_HOST} ${DAEMON_UPSTREAM_PORT} ${ALLOWED_IP_GEO_BLOCKS} ${RATE_LIMIT_BURST} ${TAILSCALE_BIND_ADDR}' \
    < /etc/nginx/templates/default.conf.template \
    > /etc/nginx/conf.d/default.conf

mkdir -p /etc/nginx/denylist
if [ ! -f /etc/nginx/denylist/deny.conf ]; then
    echo "# Add deny rules here, e.g.: deny 203.0.113.99;" > /etc/nginx/denylist/deny.conf
fi

exec nginx -g 'daemon off;'
