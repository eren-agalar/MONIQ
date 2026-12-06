# Contributing to MONIQ

Thank you for your interest in contributing to MONIQ! Bug reports, hardware compatibility feedback, documentation improvements, and code contributions are all welcome.

MONIQ is a Windows hardware monitoring and system information application. It combines a Rust sensor engine, a .NET 8 hardware bridge, and a Tauri 2 + React frontend.

Before opening an issue or pull request, please take a moment to read this guide.

## Ways to contribute

You can help MONIQ by:

- Reporting bugs and unexpected sensor readings.
- Sharing hardware compatibility results.
- Improving documentation and translations.
- Suggesting practical features.
- Fixing bugs or implementing focused improvements.
- Testing changes on hardware configurations that are not available to the maintainers.

## Reporting a bug

Please check the existing issues before opening a new one. When possible, include:

- A clear description of what happened.
- The steps needed to reproduce the problem.
- What you expected to happen and what happened instead.
- Your MONIQ version and Windows version.
- Relevant application logs or screenshots.

For sensor-related problems, also include the hardware and provider information described below.

Please remove personal information before sharing logs or screenshots. Do not publish passwords, access tokens, private paths, or other secrets.

## Hardware compatibility reports

Hardware reports are especially valuable for a monitoring application because sensor availability varies by device, vendor, firmware, and driver.

When reporting a compatibility result, include as many of these details as you can:

- CPU model.
- GPU model and vendor.
- Motherboard manufacturer and exact model.
- RAM configuration and memory kit model, if known.
- Storage devices relevant to the report.
- Windows edition, version, and build.
- MONIQ version.
- Whether MONIQ is running with administrator privileges.
- PawnIO installation/status, when relevant.
- .NET 8 installation/status.
- Which sensors or hardware details work, are missing, or appear incorrect.
- Relevant MONIQ logs.

For a missing sensor, mention the exact sensor name and hardware component. If possible, compare the result with the device manufacturer's utility or another monitoring application.

**Privacy:** Never include device serial numbers, UUIDs, personally identifying information, or unredacted screenshots containing them. Redact these values before submitting a report.

Some hardware readings require administrator privileges and PawnIO. The .NET 8 runtime is also required by the hardware bridge. Please mention the status of these dependencies when reporting missing readings.

## Development environment

MONIQ is primarily developed for Windows 10/11 x64.

The project uses:

- Rust 1.85 or newer (Edition 2024).
- .NET 8 SDK for the hardware bridge.
- Node.js and npm for the frontend.
- Tauri 2 tooling for the desktop application.

Install the relevant toolchains before building the project. Use the versions and setup notes documented in the repository if they differ from this overview.

## Running tests and checks

Run the Rust workspace tests from the repository root:

```powershell
cargo test --workspace
```

Run the frontend checks from the `app` directory:

```powershell
cd app
npm install
npm test
npx tsc --noEmit
```

To start the frontend development workflow:

```powershell
npm run dev
```

To run the Tauri desktop application in development mode, use the repository root:

```powershell
cargo tauri dev
```

Some checks or build steps may require additional Windows dependencies. If a command fails because of a missing tool or dependency, please include the relevant error output in your issue.

## Building the installer

The repository includes a PowerShell installer build script:

```powershell
.\tools\build-installer.ps1
```

The installer build may require the project's expected Windows build tools and dependencies to be installed. Do not commit generated installers, build output, or other artifacts unless a maintainer explicitly requests them.

## Pull request guidelines

Before submitting a pull request:

1. Check whether an issue or discussion already covers the change.
2. Keep the pull request focused on one problem or feature.
3. Explain the motivation and summarize the implementation.
4. Include steps to test the change.
5. Run the relevant tests and checks.
6. Update documentation when behavior, setup, or user-facing functionality changes.
7. Avoid unrelated formatting or refactoring changes.

For hardware-specific changes, describe the hardware used for validation and distinguish tested behavior from assumptions.

Please do not claim that a sensor, device, or configuration is supported unless it has been tested or the limitation is clearly documented.

## Code and project hygiene

- Follow the existing project structure and conventions.
- Prefer small, reviewable changes.
- Handle unavailable sensors and provider errors gracefully; do not fabricate sensor values.
- Do not commit secrets, credentials, personal data, private logs, or local machine-specific configuration.
- Do not commit generated build artifacts or installer binaries.
- Add or update tests when practical.
- Keep user-facing documentation clear and accurate.

## License

By submitting a contribution, you agree that it will be distributed under the project's **GPL-3.0-or-later** license, consistent with the MONIQ repository.

Thank you for helping make MONIQ better!
