#!/usr/bin/env sh
# Remove Cursor agent co-author trailers from commit messages.
set -eu
msg_file="${1:?commit message file required}"
tmp="${msg_file}.tmp"
grep -v '^Co-authored-by: Cursor <cursoragent@cursor.com>$' "${msg_file}" > "${tmp}" || true
mv "${tmp}" "${msg_file}"
