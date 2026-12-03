# MiniMonitor
A simple dashboard for my Radxa 3W Zero running various tools.  It is very lightweight (has to be as the 3W Zero has 1GB RAM), and has no external requirements.  No CDN required.

I initially called the radxa-dash, but I realized this could be used for monitoring any type of tiny server device.  So I changed the name to minimonitor.  

![minimonitor screenshot](minimonitor.png)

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
