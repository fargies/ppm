# Web Interface

PPM provides a lightweight web interface to monitor and manage your services directly from a web browser.

Designed as a companion to the command-line interface (CLI), it provides the same feature set in a convenient graphical interface. You can check your server status, inspect supervised processes and follow their logs in real time, without accessing a terminal.

The web interface is optional and can be started automatically when needed. It can also shut itself down after a configurable period of inactivity, keeping resource consumption to a minimum.

## Installation

The PPM web interface is distributed alongside PPM in dedicated release archives.

To install PPM with the web interface, download the appropriate release from the [PPM Web releases](https://github.com/fargies/ppm-web/releases).

These archives contain both the PPM command-line application and the PPM web interface, so no additional installation is required.

For installation instructions, supported platforms and available packages, refer to the [Installation Guide](installation.md).

## Features

The web interface provides:

- **Server overview:** Get an immediate overview of your PPM server and its current status.
- **Process management:** Access the same process management capabilities available through the CLI.
- **Live logs:** Follow process output in real time directly from your browser.
- **On-demand startup:** The web interface starts automatically when someone accesses it.
- **Automatic shutdown:** Save resources by automatically stopping the web application when it is no longer being used.
- **OTP authentication:** Protect access using time-based one-time passwords (TOTP).
- **QR-code provisioning:** Easily configure an authenticator application by scanning a QR code.

## On-Demand Startup and Automatic Shutdown

The PPM web interface does not need to run permanently.

PPM can manage its lifecycle automatically, starting the web application when a user wants to access it and stopping it after a configurable period of inactivity.

This means you can enjoy the convenience of a web interface without having to dedicate resources to a permanently running application.

### Enabling the Web Interface

To enable on-demand access, add the web application to your PPM service configuration:

```yaml
services:
  - name: ppm-web
    command: ppm-web --idle-shutdown=10m
    listen: 8080
```

This configuration makes the web interface available on port `8080`.

When a user accesses the configured address, PPM starts the web application automatically if it is not already running.

After 10 minutes without activity, the web application shuts down automatically. The next visit will start it again.

### Configuring the Idle Timeout

The idle timeout determines how long the web application remains available after its last activity.

For example, to shut it down after five minutes:

```yaml
services:
  - name: ppm-web
    command: ppm-web --idle-shutdown=5m
    listen: 8080
```

Or, to keep it available for thirty minutes:

```yaml
services:
  - name: ppm-web
    command: ppm-web --idle-shutdown=30m
    listen: 8080
```

Choose a timeout that matches your usage habits:

- Short timeouts minimize resource consumption.
- Longer timeouts avoid waiting for the application to start again when accessing it frequently.

The PPM server and the services it supervises continue running independently of the web interface. Its automatic shutdown never interrupts your managed services.

## Accessing the Dashboard

Once the web interface is available, simply open its address in your browser.

The dashboard provides an at-a-glance view of your PPM server, allowing you to quickly understand its current state.

You can access the same capabilities provided by the CLI without having to remember commands or connect to the server through a terminal.

### Server Status

The dashboard provides a convenient overview of the PPM server and its supervised processes.

You can quickly identify the current state of your services and access the available management operations.

### Live Logs

The web interface provides access to live process logs.

Instead of connecting to the server and manually inspecting log files, you can follow application output directly in your browser as it is produced.

This makes troubleshooting and monitoring much more convenient, especially when managing services remotely.

## Authentication

The web interface supports Time-based One-Time Password (TOTP) authentication to protect access.

TOTP is compatible with popular authenticator applications and uses the standard `otpauth://` provisioning format.

When authentication is enabled, users must provide a valid one-time password before accessing the interface.

### Enabling Authentication

Authentication can be configured using the `PPM_AUTH` environment variable:

```bash
PPM_AUTH="your-base32-secret"
```

Alternatively, the authentication secret can be stored in a key file.

The application checks the following locations, in priority order:

1. `PPM_AUTH` environment variable.
2. `~/.config/partner/ppm-web.key`
3. `~/.ppm-web.key`
4. `./.ppm-web-key`

On macOS, the application also supports:

```text
~/Library/Application Support/partner/ppm-web.key
```

The secret can be provided as a complete `otpauth://` URI or as a Base32-encoded secret.

For example:

```text
JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP
```

Always generate a unique secret for your installation.

### Making Authentication Mandatory

To require authentication, enable the `--auth` option:

```bash
ppm-web --auth
```

The application will refuse to start if a valid authentication configuration cannot be found.

This ensures that the web interface cannot accidentally be started without its configured access protection.

### Setting Up Your Authenticator

PPM makes authenticator setup straightforward by allowing the provisioning QR code to be displayed directly in the web application's output.

To display it, add the `--qr-code` option:

```bash
ppm-web --auth --qr-code
```

The QR code contains the provisioning information needed by your authenticator application.

To configure authentication:

1. Enable authentication and QR-code output.
2. Access the web application's process output through PPM.
3. Scan the displayed QR code using your preferred authenticator application.
4. Save the PPM entry in your authenticator.
5. Use the generated one-time password when accessing the web interface.

The QR code only needs to be scanned when initially registering the authenticator, or when configuring an additional device.

**Important:** The QR code contains your authentication secret. Keep it private and do not share screenshots or logs containing it.

### OTP Security

PPM adds additional security measures to its OTP authentication mechanism to prevent code reuse and limit brute-force attempts.

**One-time code consumption**

Once an OTP has been successfully used, it is burned and cannot be used again.

Even if the code would otherwise remain valid according to its time window, a successful authentication consumes it.

**Authentication rate limiting**

Only one authentication attempt is permitted every 10 seconds.

This limits the number of possible guesses and makes automated brute-force attempts significantly more difficult.

Together, these protections provide additional security beyond standard TOTP expiration.

## Example Configuration

The following example combines automatic startup, idle shutdown and mandatory OTP authentication:

```yaml
services:
  - name: ppm-web
    command: ppm-web --auth --qr-code --idle-shutdown=10m
    listen: 8080
```

Make sure that the `PPM_AUTH` environment variable or an appropriate authentication key file is configured.

With this configuration:

- The web interface starts automatically when accessed.
- Authentication is required.
- The QR code is printed to the process output for easy authenticator setup.
- OTP codes cannot be reused after successful authentication.
- Authentication attempts are limited to one every 10 seconds.
- The web application shuts down automatically after 10 minutes of inactivity.
- Your supervised services continue running regardless of the web application's state.

## Security Recommendations

When making the web interface accessible over a network, consider the following recommendations:

- Always enable authentication with `--auth`.
- Use HTTPS, preferably through a reverse proxy.
- Keep your OTP secret and QR code private.
- Restrict network access to trusted users whenever possible.
- Store authentication secrets in protected files rather than version-controlled configuration.
- Avoid exposing process output containing the provisioning QR code to unauthorized users.

## Summary

The PPM web interface provides the convenience of browser-based management without the overhead of a permanently running web application.

You get an immediate overview of your server, access to process management and live logs, and the same feature set as the CLI.

With on-demand startup, automatic idle shutdown and OTP authentication, it offers a lightweight and secure way to manage your PPM services from anywhere you have authorized access.
