#!/bin/bash
#
# Integration tests for warpt-power-daemon
# Tests all HTTP endpoints and validates responses against a running daemon
#

set -euo pipefail

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

# Test configuration
# Default to 127.0.0.1:8088 if not specified
TEST_ADDR="${POWER_DAEMON_ADDR:-127.0.0.1:8088}"
BASE_URL="http://${TEST_ADDR}/public/v1/warpt"
TIMEOUT_SECS=5

# Counters
TESTS_RUN=0
TESTS_PASSED=0
TESTS_FAILED=0

# Logging functions
log_info() { echo -e "${GREEN}[INFO]${NC} $1"; }
log_warn() { echo -e "${YELLOW}[WARN]${NC} $1"; }
log_error() { echo -e "${RED}[ERROR]${NC} $1"; }

# Test assertion functions
assert_eq() {
    local expected="$1"
    local actual="$2"
    local msg="${3:-}"
    TESTS_RUN=$((TESTS_RUN + 1))
    if [[ "$expected" == "$actual" ]]; then
        TESTS_PASSED=$((TESTS_PASSED + 1))
        log_info "PASS: $msg"
        return 0
    else
        TESTS_FAILED=$((TESTS_FAILED + 1))
        log_error "FAIL: $msg"
        log_error "  Expected: $expected"
        log_error "  Actual:   $actual"
        return 1
    fi
}

assert_contains() {
    local haystack="$1"
    local needle="$2"
    local msg="${3:-}"
    TESTS_RUN=$((TESTS_RUN + 1))
    if [[ "$haystack" == *"$needle"* ]]; then
        TESTS_PASSED=$((TESTS_PASSED + 1))
        log_info "PASS: $msg"
        return 0
    else
        TESTS_FAILED=$((TESTS_FAILED + 1))
        log_error "FAIL: $msg"
        log_error "  Expected to contain: $needle"
        log_error "  Content: ${haystack:0:200}..."
        return 1
    fi
}

assert_json_valid() {
    local json="$1"
    local msg="${2:-}"

    if [[ "${SKIP_JSON_VALIDATION:-0}" -eq 1 ]]; then
        log_warn "SKIPPED: $msg (jq not available)"
        return 0
    fi

    TESTS_RUN=$((TESTS_RUN + 1))
    if echo "$json" | jq . > /dev/null 2>&1; then
        TESTS_PASSED=$((TESTS_PASSED + 1))
        log_info "PASS: $msg"
        return 0
    else
        TESTS_FAILED=$((TESTS_FAILED + 1))
        log_error "FAIL: $msg"
        log_error "  Invalid JSON"
        return 1
    fi
}

# Check dependencies
check_deps() {
    log_info "Checking dependencies..."

    local missing=()

    if ! command -v curl &> /dev/null; then
        missing+=("curl")
    fi

    if [[ ${#missing[@]} -gt 0 ]]; then
        log_error "Required dependencies missing: ${missing[*]}"
        log_error "Install with: sudo apt-get install curl jq"
        exit 1
    fi

    if ! command -v jq &> /dev/null; then
        log_warn "jq not found - JSON validation will be skipped"
        SKIP_JSON_VALIDATION=1
    fi

    if ! command -v bc &> /dev/null; then
        log_warn "bc not found - some numeric validations will be skipped"
        SKIP_BC=1
    fi

    log_info "Dependencies OK"
}

# Check if daemon is awake
check_daemon_awake() {
    log_info "Checking if daemon is awake on $BASE_URL..."

    if ! curl -sf --connect-timeout "$TIMEOUT_SECS" "${BASE_URL}/healthz" > /dev/null 2>&1; then
        if [[ -z "${POWER_DAEMON_ADDR:-}" ]]; then
            local fallback_url="http://127.0.0.1:8088/public/v1/warpt"
            if curl -sf --connect-timeout "$TIMEOUT_SECS" "${fallback_url}/healthz" > /dev/null 2>&1; then
                TEST_ADDR="127.0.0.1:8088"
                BASE_URL="$fallback_url"
                log_info "Found daemon on fallback port 8088."
                log_info "Daemon is awake and ready."
                return 0
            fi
        fi
        log_error "Daemon is not responding at ${BASE_URL}/healthz"
        log_error "Make sure the daemon is running before starting integration tests."
        exit 1
    fi

    log_info "Daemon is awake and ready."
}

# Wait until at least one power sample has been published
wait_for_power_samples() {
    log_info "Waiting for power samples..."

    local i
    for i in $(seq 1 60); do
        if curl -sf --connect-timeout "$TIMEOUT_SECS" \
            "${BASE_URL}/power/metrics/prometheus" 2>/dev/null | grep -q 'node_power_watts{'; then
            log_info "Power samples available."
            return 0
        fi
        sleep 0.25
    done

    log_error "Timed out waiting for prometheus power samples"
    exit 1
}

# Test healthz endpoint
test_healthz() {
    log_info "Testing /healthz endpoint..."

    local response
    local http_code

    response=$(curl -sf -w "\n%{http_code}" "${BASE_URL}/healthz" 2>/dev/null) || {
        log_error "Failed to connect to healthz endpoint"
        return 1
    }

    http_code=$(echo "$response" | tail -n1)
    body=$(echo "$response" | sed '$d')

    assert_eq "200" "$http_code" "healthz returns HTTP 200"
    assert_json_valid "$body" "healthz returns valid JSON"
    assert_contains "$body" '"status"' "healthz contains status field"
    assert_contains "$body" '"ok"' "healthz status is 'ok'"
}

# Test about endpoint
test_about() {
    log_info "Testing /power/about endpoint..."

    local response
    local http_code

    response=$(curl -sf -w "\n%{http_code}" "${BASE_URL}/power/about" 2>/dev/null) || {
        log_error "Failed to connect to about endpoint"
        return 1
    }

    http_code=$(echo "$response" | tail -n1)
    body=$(echo "$response" | sed '$d')

    assert_eq "200" "$http_code" "about returns HTTP 200"
    assert_json_valid "$body" "about returns valid JSON"
    assert_contains "$body" '"daemon"' "about contains daemon field"
    assert_contains "$body" '"version"' "about contains version field"
    assert_contains "$body" '"measurement_sources"' "about contains measurement_sources field"

    # Check if at least one source is available
    if [[ "${SKIP_JSON_VALIDATION:-0}" -eq 0 ]]; then
        local source_count
        source_count=$(echo "$body" | jq '.measurement_sources | length')
        TESTS_RUN=$((TESTS_RUN + 1))
        if [[ "$source_count" -gt 0 ]]; then
            TESTS_PASSED=$((TESTS_PASSED + 1))
            log_info "PASS: about contains at least one measurement source ($source_count)"
        else
            TESTS_FAILED=$((TESTS_FAILED + 1))
            log_error "FAIL: about contains no measurement sources"
        fi
    fi
}

# Test metrics endpoint
test_metrics() {
    log_info "Testing /power/metrics endpoint..."

    local response
    local http_code

    response=$(curl -sf -w "\n%{http_code}" "${BASE_URL}/power/metrics" 2>/dev/null) || {
        log_error "Failed to connect to metrics endpoint"
        return 1
    }

    http_code=$(echo "$response" | tail -n1)
    body=$(echo "$response" | sed '$d')

    assert_eq "200" "$http_code" "metrics returns HTTP 200"
    assert_json_valid "$body" "metrics returns valid JSON"
    assert_contains "$body" '"timestamp"' "metrics contains timestamp field"
    assert_contains "$body" '"components"' "metrics contains components field"
    assert_contains "$body" '"total"' "metrics contains total field"
    assert_contains "$body" '"watts"' "metrics contains watts field"
    assert_contains "$body" '"joules_since_reset"' "metrics contains joules_since_reset field"
    assert_contains "$body" '"watt_hours_since_reset"' "metrics contains watt_hours_since_reset field"
    assert_contains "$body" '"error_count"' "metrics contains error_count field"

    if [[ "${SKIP_JSON_VALIDATION:-0}" -eq 0 ]]; then
        # Check if total watts is non-negative
        local total_watts
        total_watts=$(echo "$body" | jq -r '.total.watts')
        if [[ "${SKIP_BC:-0}" -ne 1 ]]; then
            TESTS_RUN=$((TESTS_RUN + 1))
            if [[ $(echo "$total_watts >= 0" | bc -l 2>/dev/null || echo "0") -eq 1 ]]; then
                TESTS_PASSED=$((TESTS_PASSED + 1))
                log_info "PASS: total.watts is non-negative ($total_watts)"
            else
                TESTS_FAILED=$((TESTS_FAILED + 1))
                log_error "FAIL: total.watts is negative: $total_watts"
            fi
        fi

        # Check components
        local cpu_watts
        cpu_watts=$(echo "$body" | jq -r '.components.cpu.watts')
        TESTS_RUN=$((TESTS_RUN + 1))
        if [[ -n "$cpu_watts" && "$cpu_watts" != "null" ]]; then
            TESTS_PASSED=$((TESTS_PASSED + 1))
            log_info "PASS: components.cpu.watts is present ($cpu_watts)"
        else
            TESTS_FAILED=$((TESTS_FAILED + 1))
            log_error "FAIL: components.cpu.watts is missing or null"
        fi
    fi
}

# Test prometheus metrics endpoint
test_prometheus_metrics() {
    log_info "Testing /power/metrics/prometheus endpoint..."

    local response
    local http_code
    local content_type

    response=$(curl -sf -w "\n%{http_code}\n%{content_type}" "${BASE_URL}/power/metrics/prometheus" 2>/dev/null) || {
        log_error "Failed to connect to prometheus metrics endpoint"
        return 1
    }

    http_code=$(echo "$response" | tail -n2 | head -n1)
    content_type=$(echo "$response" | tail -n1)
    body=$(echo "$response" | sed '$d' | sed '$d')

    assert_eq "200" "$http_code" "prometheus metrics returns HTTP 200"
    assert_contains "$content_type" "text/plain" "prometheus metrics returns text/plain content type"
    assert_contains "$body" "# HELP node_power_watts" "prometheus metrics contains node_power_watts HELP"
    assert_contains "$body" "# TYPE node_power_watts gauge" "prometheus metrics contains node_power_watts TYPE"
    assert_contains "$body" "node_power_watts{" "prometheus metrics contains node_power_watts metrics"
    assert_contains "$body" "node_energy_joules_total{" "prometheus metrics contains node_energy_joules_total metrics"
    assert_contains "$body" "node_energy_watt_hours_total{" "prometheus metrics contains node_energy_watt_hours_total metrics"
}

# Test docs (Swagger UI) endpoint
test_docs() {
    log_info "Testing /power/docs endpoint..."

    local response
    local http_code

    # Swagger UI might redirect to add a trailing slash (303)
    # We use -L to follow redirects and check the final status
    response=$(curl -sfL -w "\n%{http_code}" "${BASE_URL}/power/docs" 2>/dev/null) || {
        log_error "Failed to connect to docs endpoint"
        return 1
    }

    http_code=$(echo "$response" | tail -n1)
    body=$(echo "$response" | sed '$d')

    assert_eq "200" "$http_code" "docs returns HTTP 200 (after following redirects)"
    assert_contains "$body" "<!DOCTYPE html>" "docs returns HTML"
    assert_contains "$body" "swagger-ui" "docs contains swagger-ui"
}

# Test openapi.json endpoint
test_openapi() {
    log_info "Testing /power/openapi.json endpoint..."

    local response
    local http_code

    response=$(curl -sf -w "\n%{http_code}" "${BASE_URL}/power/openapi.json" 2>/dev/null) || {
        log_error "Failed to connect to openapi.json endpoint"
        return 1
    }

    http_code=$(echo "$response" | tail -n1)
    body=$(echo "$response" | sed '$d')

    assert_eq "200" "$http_code" "openapi.json returns HTTP 200"
    assert_json_valid "$body" "openapi.json returns valid JSON"
    assert_contains "$body" '"openapi"' "openapi.json contains openapi field"
    assert_contains "$body" '"3.1.0"' "openapi.json uses OpenAPI 3.1.0"
    assert_contains "$body" '"paths"' "openapi.json contains paths field"
    assert_contains "$body" '"/public/v1/warpt/healthz"' "openapi.json documents healthz endpoint"
    assert_contains "$body" '"/public/v1/warpt/power/metrics"' "openapi.json documents metrics endpoint"
}

# Test help endpoint
test_help() {
    log_info "Testing /power/help endpoint..."

    local response
    local http_code
    local content_type

    response=$(curl -sf -w "\n%{http_code}\n%{content_type}" "${BASE_URL}/power/help" 2>/dev/null) || {
        log_error "Failed to connect to help endpoint"
        return 1
    }

    http_code=$(echo "$response" | tail -n2 | head -n1)
    content_type=$(echo "$response" | tail -n1)
    body=$(echo "$response" | sed '$d' | sed '$d')

    assert_eq "200" "$http_code" "help returns HTTP 200"
    assert_contains "$content_type" "text/plain" "help returns text/plain content type"
    assert_contains "$body" "warpt-power-daemon" "help mentions warpt-power-daemon"
    assert_contains "$body" "ENDPOINTS" "help contains ENDPOINTS section"
    assert_contains "$body" "healthz" "help documents healthz endpoint"
    assert_contains "$body" "metrics" "help documents metrics endpoint"
}

# Test CORS headers
test_cors() {
    log_info "Testing CORS headers..."

    local response

    response=$(curl -sfI "${BASE_URL}/healthz" 2>/dev/null) || {
        log_error "Failed to fetch headers from healthz"
        return 1
    }

    TESTS_RUN=$((TESTS_RUN + 1))
    if echo "$response" | grep -qi "access-control-allow-origin"; then
        TESTS_PASSED=$((TESTS_PASSED + 1))
        log_info "PASS: CORS headers present"
    else
        TESTS_FAILED=$((TESTS_FAILED + 1))
        log_error "FAIL: CORS headers missing"
    fi
}

# Test concurrent requests
test_concurrent() {
    log_info "Testing concurrent request handling..."

    local results_dir=$(mktemp -d)
    local pids=()

    # Fire 20 concurrent requests
    for i in {1..20}; do
        (
            if curl -sf "${BASE_URL}/healthz" > /dev/null 2>&1; then
                touch "$results_dir/success_$i"
            else
                touch "$results_dir/failed_$i"
            fi
        ) &
        pids+=($!)
    done

    # Wait for all to complete with timeout
    local timeout=10
    local elapsed=0
    local all_done=0

    while [[ $elapsed -lt $timeout && $all_done -eq 0 ]]; do
        all_done=1
        for pid in "${pids[@]}"; do
            if kill -0 "$pid" 2>/dev/null; then
                all_done=0
                break
            fi
        done
        sleep 0.5
        elapsed=$((elapsed + 1))
    done

    # Kill any remaining jobs
    for pid in "${pids[@]}"; do
        kill "$pid" 2>/dev/null || true
    done

    local success
    success=$(ls -1 "$results_dir"/success_* 2>/dev/null | wc -l)
    rm -rf "$results_dir"

    TESTS_RUN=$((TESTS_RUN + 1))
    if [[ "$success" -eq 20 ]]; then
        TESTS_PASSED=$((TESTS_PASSED + 1))
        log_info "PASS: All 20 concurrent requests succeeded"
    else
        TESTS_FAILED=$((TESTS_FAILED + 1))
        log_error "FAIL: Concurrent requests failed ($success/20 succeeded)"
    fi
}

test_warptctl_cli() {
    log_info "Testing warptctl CLI commands..."
    local warptctl_bin="${WARPTCTL_BIN:-}"
    if [[ -n "$warptctl_bin" && -x "$warptctl_bin" ]]; then
        :
    elif [[ -x "target/debug/warptctl" ]]; then
        warptctl_bin="target/debug/warptctl"
    elif [[ -x "../target/debug/warptctl" ]]; then
        warptctl_bin="../target/debug/warptctl"
    elif [[ -x "target/release/warptctl" ]]; then
        warptctl_bin="target/release/warptctl"
    elif [[ -x "../target/release/warptctl" ]]; then
        warptctl_bin="../target/release/warptctl"
    elif [[ -x "../dist/warptctl-linux-amd64" ]]; then
        warptctl_bin="../dist/warptctl-linux-amd64"
    elif [[ -x "../dist/warptctl" ]]; then
        warptctl_bin="../dist/warptctl"
    fi

    if [[ -z "$warptctl_bin" ]]; then
        log_warn "warptctl binary not found, skipping CLI tests"
        return 0
    fi

    local daemon_url="http://${TEST_ADDR}"

    # Test status
    local status_out
    status_out=$("$warptctl_bin" --daemon-url "$daemon_url" status)
    assert_contains "$status_out" "Power draw" "warptctl status outputs power draw"

    # Test measure
    local measure_out
    measure_out=$("$warptctl_bin" --daemon-url "$daemon_url" measure --json -- echo "hello")
    assert_contains "$measure_out" "kilowatt_hours" "warptctl measure output contains kilowatt_hours"

    # Test session workflow
    local session_id="test-integ-$$"
    "$warptctl_bin" --daemon-url "$daemon_url" session start "$session_id" >/dev/null
    local sess_status
    sess_status=$("$warptctl_bin" --daemon-url "$daemon_url" session status "$session_id" --json)
    assert_contains "$sess_status" "running_seconds" "warptctl session status contains running_seconds"

    local sess_end
    sess_end=$("$warptctl_bin" --daemon-url "$daemon_url" session end "$session_id" --json)
    assert_contains "$sess_end" "joules" "warptctl session end contains joules"
}

# Print test summary
print_summary() {
    echo ""
    echo "═══════════════════════════════════════════════════════════"
    echo "                    TEST SUMMARY"
    echo "═══════════════════════════════════════════════════════════"
    echo "Tests run:    $TESTS_RUN"
    echo -e "Tests passed: ${GREEN}$TESTS_PASSED${NC}"
    echo -e "Tests failed: ${RED}$TESTS_FAILED${NC}"
    echo ""

    if [[ $TESTS_FAILED -eq 0 ]]; then
        echo -e "${GREEN}All tests passed!${NC}"
        return 0
    else
        echo -e "${RED}Some tests failed!${NC}"
        return 1
    fi
}

# Main test runner
main() {
    log_info "=============================================="
    log_info "warpt-power-daemon Integration Tests"
    log_info "=============================================="
    echo ""

    check_deps
    check_daemon_awake
    wait_for_power_samples

    echo ""
    log_info "Running endpoint tests..."
    echo "═══════════════════════════════════════════════════════════"

    test_healthz
    test_about
    test_metrics
    test_prometheus_metrics
    test_docs
    test_openapi
    test_help
    test_cors
    test_concurrent
    test_warptctl_cli

    echo ""
    print_summary
}

main "$@"
