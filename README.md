# Radxa-Dash
A simple dashboard for my Radxa 3W Zero running various tools.  It is very lightweight (has to be as the 3W Zero has 1GB RAM), and has no external requirements.  No CDN required.

![radxa-dash screenshot](radxa-dash.png)

## Configuration
Create /etc/radxa-dash/config.yaml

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
