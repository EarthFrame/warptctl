#!/bin/sh
set -eu

RATE_LIMIT_RPS="${RATE_LIMIT_RPS:-30}"
RATE_LIMIT_BURST="${RATE_LIMIT_BURST:-60}"
export RATE_LIMIT_RPS RATE_LIMIT_BURST

envsubst '${RATE_LIMIT_RPS}' \
    < /etc/nginx/templates/nginx.conf.template \
    > /etc/nginx/nginx.conf

envsubst '${AGGREGATOR_UPSTREAM_HOST} ${AGGREGATOR_UPSTREAM_PORT} ${RATE_LIMIT_BURST}' \
    < /etc/nginx/templates/default.conf.template \
    > /etc/nginx/conf.d/default.conf

exec nginx -g 'daemon off;'
