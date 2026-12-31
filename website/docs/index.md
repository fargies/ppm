---
pageType: home

hero:
  name: PPM
  text: Partner Process Monitoring
  tagline: Fast and efficient process monitoring tool for Docker
  actions:
    - theme: brand
      text: Quick Start
      link: /quick_start/installation
    - theme: alt
      text: Documentation
      link: /doc/resource_usage
    - theme: alt
      text: GitHub
      link: https://github.com/fargies/ppm
  image:
    src: /icon.svg
    alt: Logo
features:
  - title: User-Friendly
    details: Modular configuration with sensible defaults and a natural, intuitive CLI.
    icon: <i class="bi bi-chat-left-heart feature-logo text-4xl"></i>
    link: /quick_start/usage

  - title: Resource Monitoring
    details: Built-in reporting for process-level resource consumption.
    icon: <i class="bi bi-activity feature-logo text-4xl"></i>
    link: /doc/resource_usage

  - title: Service Scheduling
    details: Integrated cron-like scheduler for automated task execution.
    icon: <i class="bi bi-stopwatch feature-logo text-4xl"></i>
    link: /doc/scheduling

  - title: File Monitoring
    details: Automatically restarts services when files change in watched directories.
    icon: <i class="bi bi-binoculars feature-logo text-4xl"></i>
    link: /doc/file_monitoring

  - title: Network Listening
    details: Automatically starts services when incoming network connections are received.
    icon: <i class="bi bi-ear feature-logo text-4xl"></i>
    link: /doc/network_listening

  - title: Log File Rotation
    details: Automatically saves, rotates, and manages logs per service, keeping recent logs and limiting disk usage.
    icon: <i class="bi bi-arrow-repeat feature-logo text-4xl"></i>
    link: /doc/log_rotate

  - title: Server Insights
    details: Clear, structured, and fully configurable server messages for better observability and debugging.
    icon: <i class="bi bi-chat-dots feature-logo text-4xl"></i>
    link: /doc/server_traces

  - title: Small Footprint
    details: Written in Rust with performance, efficiency, and minimal size in mind.
    icon: <i class="bi bi-arrows-angle-contract feature-logo text-4xl"></i>
    link: https://github.com/fargies/ppm

  - title: Container-Ready
    details: Designed to run seamlessly in Docker and Podman environments.
    icon: <i class="bi bi-boxes feature-logo text-4xl"></i>
    link: /quick_start/installation

  - title: Web Interface
    details: On-demand web interface, with OTP, logging and more...
    icon: <i class="bi bi-globe2 feature-logo text-4xl"></i>
    link: /doc/web_interface
---
