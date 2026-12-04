# MiniMonitor
A simple dashboard for my Radxa 3W Zero running various tools.  It is very lightweight (has to be as the 3W Zero has 1GB RAM), and has no external requirements.  No CDN required.

I initially called the radxa-dash, but I realized this could be used for monitoring any type of tiny server device.  So I changed the name to minimonitor.  

![minimonitor screenshot](minimonitor-0.5.0.png)

## Installation

Download a release.  Extract it

```
  tar zxvf minimonitor-v0.5.0-x86_64-unknown-linux-musl.tar.gz
  cd minimonitor-v0.5.0-x86_64-unknown-linux-musl
  sudo ./install.sh
```

Note in v0.5.0 the service file assumes the name of your nobody group is nogroup.  If it's nobody, then you will have to change the group name in /etc/systemd/system/minimonitor.service

After v0.5.0 the service runs as root and also allows for a user to be added to a service config to support user level services.

Then

```
  sudo systemctl daemon-reload
  sudo systemctl restart minimonitor
```

## Configuration
Create /etc/minimonitor/config.yaml (default).  Or you can run this as your own account. In this case put the config file anywhere and run the binary with the --config option:

```
  ~/.local/bin/minimonitor --config ~/.local/etc/minimonitor.yaml
```

In the file define a bind address and a polling interval.  Then in a Services section define the services to monitor.  
Each service section needs a name and a service unit.  Optionally add a URL that will be included in the links panel.

```
bind_addr: "127.0.0.1:9100"
poll_interval_secs: 5

services:
    - name: "AdGuard Home"
      unit: "AdGuardHome.service"
      url: "https://dns.home.arpa"
```
