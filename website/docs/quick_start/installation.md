# Installation

PPM is distributed as prebuilt release archives. Choose the distribution that matches your intended usage.

## Choosing a Distribution

Two distributions are available:

### PPM (CLI only)

If you only need the command-line interface, download PPM from the [PPM releases](https://github.com/fargies/ppm/releases).

This distribution contains the PPM command-line application and is suitable for installations where all administration is performed through the terminal.

### PPM with Web Interface

If you want to manage your PPM instance through a web browser, download the distribution from the [PPM Web releases](https://github.com/fargies/ppm-web/releases).

This distribution includes both applications:

- **PPM:** The core application responsible for process supervision and management.
- **PPM Web:** The optional browser-based interface providing server status, process management and live logs.

Both applications are included in the same release archive. There is no need to download or install them separately.

The web interface is optional and can be enabled through the PPM configuration. It supports on-demand startup and automatic shutdown when idle, so it does not need to run permanently.

**Which distribution should I choose?**

| Requirement | Distribution |
|---|---|
| Command-line administration only | [PPM releases](https://github.com/fargies/ppm/releases) |
| Browser-based administration | [PPM Web releases](https://github.com/fargies/ppm-web/releases) |
| Browser access with automatic startup and shutdown | [PPM Web releases](https://github.com/fargies/ppm-web/releases) |

Once downloaded, follow the installation instructions below for your operating system.

## In a Dockerfile

To ship PPM in a container, here's an example installation in a [Dockerfile](https://docs.docker.com/reference/dockerfile/)
using a prebuilt binary:

```docker
FROM debian:stable-slim

ARG VERSION=v1.5.2 FILE=partner-pm-linux-amd64.tar.gz

ADD https://github.com/fargies/ppm/releases/download/${VERSION}/${FILE} .
RUN tar xf ${FILE} -C /usr/bin && rm ${FILE}

RUN <<EOF
echo '
services:
  - name: test
    command:
      path: date
    schedule: "*/1 * * * * *"
logger: { path: /var/log }
' > /ppm_config
EOF

ENTRYPOINT [ "ppm", "daemon", "--config", "/ppm_config" ]
```

Some additional examples using [docker-compose.yaml](https://docs.docker.com/compose/)
are available in the [examples](https://github.com/fargies/ppm/blob/master/examples)
source directory.

## On Debian

To install PPM on a [Debian](https://www.debian.org/) Linux distribution:

<!-- markdownlint-capture -->
<!-- markdownlint-disable MD013 -->
```bash
export REPO_URL=https://www.gremory.org/gitea/api/packages/fargie_s/debian
source /etc/os-release

sudo curl ${REPO_URL}/repository.key -o /etc/apt/keyrings/gitea-fargie_s.asc
echo "deb [signed-by=/etc/apt/keyrings/gitea-fargie_s.asc] ${REPO_URL} ${VERSION_CODENAME} main" | sudo tee -a /etc/apt/sources.list.d/gitea.list

sudo apt update
sudo apt install partner-pm
```
<!-- markdownlint-restore -->

## On ArchLinux

To install PPM on an [ArchLinux](https://archlinux.org/) Linux distribution:

```bash
echo "
[fargie_s.gitea:3000]
SigLevel = Optional TrustAll
Server = https://www.gremory.org/gitea/api/packages/fargie_s/arch/core/x86_64
" >> /etc/pacman.conf

pacman -Sy partner-pm
```
