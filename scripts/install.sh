#!/usr/bin/env bash
set -euo pipefail

if [[ "${EUID}" -ne 0 ]]; then
  echo "Please run as root (e.g., sudo ./install.sh)" >&2
  exit 1
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_SRC="${SCRIPT_DIR}/minimonitor"
BIN_DEST="/usr/local/bin/minimonitor"
CFG_DIR="/etc/minimonitor"
CFG_FILE="${CFG_DIR}/config.yaml"
UNIT_FILE="/etc/systemd/system/minimonitor.service"

if [[ ! -f "${BIN_SRC}" ]]; then
  echo "Error: minimonitor binary not found alongside install.sh (${BIN_SRC})" >&2
  exit 1
fi

echo "Installing binary to ${BIN_DEST}..."
install -D -m 0755 "${BIN_SRC}" "${BIN_DEST}"

mkdir -p "${CFG_DIR}"
chmod 0755 "${CFG_DIR}"

if [[ ! -f "${CFG_FILE}" ]]; then
  echo "Creating default configuration at ${CFG_FILE}..."
  cat << 'EOF' > "${CFG_FILE}"
bind_addr: "127.0.0.1:9100"
poll_interval_secs: 5

services:
  - name: "SSH"
    unit: "ssh.service"

filesystems:
  paths:
    - "/"
EOF
  chmod 0644 "${CFG_FILE}"
else
  echo "Existing ${CFG_FILE} preserved."
fi

echo "Installing systemd unit at ${UNIT_FILE}..."
cat << 'EOF' > "${UNIT_FILE}"
[Unit]
Description=MiniMonitor Lightweight System Dashboard
After=network.target

[Service]
Type=simple
User=nobody
Group=nogroup
ExecStart=/usr/local/bin/minimonitor --config /etc/minimonitor/config.yaml
ExecReload=/bin/kill -HUP $MAINPID
Restart=always
RestartSec=5
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=read-only

[Install]
WantedBy=multi-user.target
EOF

systemctl daemon-reload
systemctl enable minimonitor.service

if systemctl is-active --quiet minimonitor.service; then
  echo "Restarting running minimonitor.service..."
  systemctl restart minimonitor.service
else
  echo "Starting minimonitor.service..."
  systemctl start minimonitor.service
fi

echo "Done! MiniMonitor is listening on $(grep -E '^bind_addr:' "${CFG_FILE}" | awk '{print $2}' | tr -d '"')."
