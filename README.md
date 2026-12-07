# agy-route

Zero-dependency (no Node.js, no Python) native Rust + GPUI multi-account manager, per-account proxy bridge, TUN-free 3-way split router, and native IDE enhancer for **Google Antigravity** (`agy` CLI & Desktop IDE).

## Key Features

- **TUN-Free Dynamic Router & 3-Way Split Routing (`127.0.0.1:18921`)**:
  - Launches Antigravity with per-process proxy injection (`--proxy-server`, proxy env vars, and `--force-webrtc-ip-handling-policy=disable_non_proxied_udp`) — no global TUN driver or admin privileges required.
  - Supports hot-swapping between **Smart Split (`split`)** and **Global Account Proxy (`global`)** without restarting the IDE.
  - **Permanent 3-Column Rule Engine (`AccountProxy` / `LocalHop` / `Direct`)**:
    - **Account Proxy (Fail-Closed)**: Immutable Google / Antigravity core guardrail (`googleapis.com`, `google.com`, `*.google`, `*.goog`, `antigravity.*`, `gvt1~3.com`, `accounts.youtube.com`, unknown public raw IPs) + custom account-bound domains.
    - **Local Hop (`LocalHop`)**: Optional local upstream proxy (e.g. Clash / Xray / v2rayN) for non-Google traffic or explicit custom overrides (works even when default fallback is set to Direct).
    - **Direct (`Direct`)**: Built-in loopback & private LAN ranges + explicit custom direct domains (e.g. domestic/intranet services bypass local hop even when default fallback is Local Hop).
    - Longest-suffix precedence across custom rules, with live domain hit preview and real-time **Proxy Routing Audit Log** (`Logs → Proxy Log`, frozen egress labels, 200-entry ring buffer).
- **Strict Egress Isolation (Fail-Closed)**:
  - Single-account bridges (`127.0.0.1:109XX`, used by Camoufox & OAuth/probing) **never split** and never fall back to direct or failover IPs.
  - Native dual-protocol (HTTP CONNECT + SOCKS5) listeners with optional local hop chaining, IPv4/IPv6 upstream support, and region/reachability probing.
- **100% Pure-Rust Native IDE Enhancer (`PowertoolsHost`)**:
  - Embeds the trimmed core browser modules (`assets/native_ui/`, rebranded as `agy-route`, dropping ~190 KB of unrelated UI toys while retaining MIT attribution) directly into `agy-route.exe` and serves them over a persistent pure-Rust RFC 6455 CDP host (zero Node.js).
  - Local SQLite + Protobuf + `transcript.jsonl` telemetry, real-time Task Progress (native execution phase + checklist + activity trail), per-account Dashboard attribution + Errors & Health timeline, updated Gemini 4 / Claude 4.6 API reference pricing, instant post-`/compact` context ring drop (`compactedPending`), clean single-page 880px Settings (`Accounts & switching`, `Network proxy`, `IDE quota & telemetry`, `agy CLI terminal enhancements`, `General & reset`), and a filtered bottom-left IDE quick switcher (`U+P | Pro | Ultra | Free`, healthy switchable accounts only).
- **Staggered Background Account Health & Tier Patrol**:
  - Control-plane-only periodic refresh (default every 2 hours, serial 8–18s jitter, LRU + quota-reset-rollover scheduling, 30m error backoff) to detect tier drops (`PRO → FREE`), validation states, and recovery without inference load.
  - Manual refresh and pre-switch gates run full data-plane ban probing (`generateContent`) to catch `403 TOS_VIOLATION`.
- **Native Camoufox Isolated Browser Closure**:
  - Direct process launch of portable Camoufox (zero Playwright/Python), in-app one-click kernel download, country-aligned fingerprints, and same-egress OAuth / Verify / Appeal flows.
- **Custom Relay Ordering & 3-Layer Anti-Interrupt Auto-Switch**:
  - **Click-to-Number Relay Modal (`Accounts → 编排顺位`)**: two-layer modal with top `#1 → #2 → #3` editable track and bottom click-to-number healthy account grid (click again to deselect and renumber), optional pool fallback, and live sync to IDE & CLI.
  - **Dashboard Relay Pipeline**: 3-card arrow pipeline (`[Current] → [Next] → [3rd]`) with one-click expand for the complete switch order.
  - **Configurable Threshold & 3-Layer Anti-Interrupt Lock**: supports `0%`–`20%` custom trigger thresholds, anti-ping-pong candidate floor, `auto` countdown vs `notify`-only modes, and a 3-layer safety lock (UI active turns + read-only SQLite `conversation_summaries.db` `CASCADE_RUN_STATUS_RUNNING`/`not_fully_idle` check + continuous idle grace & per-second countdown recheck) so active agents are never interrupted mid-turn.
- **Terminal Launcher (`agyr` / `agyr-<alias>` / `agyr next -c`) & Native `agy` CLI Telemetry Status Bar (`statusLine`)**:
  - Installs portable `.cmd` shims (`<data_dir>/shims`: `agyr`, `agy-route-cli`, optional `agy` takeover & per-account aliases) into Windows User `PATH` with smart routing (reuses `:18921` 3-way split when matching the active IDE route, falls back to `:109XX` single-account isolation otherwise), legacy PowerShell `$PROFILE` wrapper cleanup, and `agyr next -c` for one-command relay + session resume.
  - **Native `agy` CLI 2-Line Telemetry Status Bar (`agy-route-cli statusline`)**: integrates with official `~/.gemini/antigravity-cli/settings.json` `statusLine` protocol via a zero-Tokio sync fast path (<5ms startup, quote-free Windows `cmd /c` command) to display a live adaptive 2-line ANSI telemetry bar right below the `agy` prompt (agent state, model, color-coded context progress bar & cache hit rate, incremental `tok/s` generation speed, session cost, active account & bound egress proxy, and 5h/weekly remaining quota + reset countdown), with one-click toggle cards in both the GPUI desktop app and IDE Settings.
  - **Zero-Dependency Polished CLI (`src/cli_style.rs`)**: Windows VT true-color support with automatic `NO_COLOR`/pipe downgrade, CJK-aware display-width aligned tables (`ls --ok --json`, `proxy status --up --json`), grouped `--help`, and `--json` support across status commands (`current`, `ide status`, `ide doctor`, `cli status`, `mcp-config status`, `browser status`, `statusline status`).
- **Multi-Account Concurrent `agy` CLI MCP Server (`agy-route-cli mcp`)**:
  - Built-in standard MCP JSON-RPC 2.0 server over stdio exposing 6 tools (`agy_list_accounts`, `agy_run`, `agy_spawn`, `agy_status`, `agy_wait`, `agy_kill`) so Antigravity IDE, Claude Code, OpenAI Codex CLI, or any MCP-compatible agent can orchestrate multiple isolated `agy` CLI workers in parallel.
  - **Strict Isolation & Zero-Leak Handshake**: forces each worker onto its account's dedicated `:109XX` single-account proxy (Fail-Closed), pre-refreshes tokens to 60m expiry with a 45m hard timeout, and serializes a ~1.5s RAII Windows Keyring + `installation_id` lease/restore with OAuth email verification so the active IDE session is never disrupted.
  - **Safety Guardrails & Standalone `MCP` Tab**: configurable account exposure whitelist (`all` vs `selected`), automatic quota-floor stop-loss protection (default `≤ 20%`), default read-only `--mode plan` + global read-only lock, one-click config install/update/remove for Antigravity, Claude Code, and Codex (with `.agy-route.bak` backups), plus unified JSON / Codex TOML snippets and a one-click AI auto-setup prompt.
- **First-Run Onboarding Wizard & Startup 4-Way Path Self-Healing**:
  - Brand-new installs launch a clean single-screen onboarding modal that auto-detects Antigravity IDE, `agy` CLI, local upstream proxy ports (Clash / v2rayN / Xray), and optional unimported Keyring login, with one-click setup for the TUN-free shortcut, Windows autostart, `agyr` shims, and `agy` CLI `statusLine` (also re-openable anytime from `Settings → General & Tray`).
  - Moving or upgrading a portable folder silently self-heals all enabled external pointers on boot (Windows Run registry, `Antigravity (免TUN).lnk`, `<data_dir>/shims`, and `statusLine.command`).
- **Native Desktop & Full CLI Parity**:
  - Clean 8-tab segmented nav rail GPUI interface (`Dashboard | Accounts | Bridges | Routing | MCP | IDE Enhance | Settings | Logs`), light/dark themes, Windows system tray, native autostart (`--minimized`), one-click `Antigravity (免TUN).lnk` shortcut, UTF-16LE `-EncodedCommand` Windows Terminal `agy` launcher, and full `agy-route-cli` parity.

## Installation (Windows 10/11 x64)

- **Installer (Recommended)**: Download `agy-route-vX.Y.Z-windows-x86_64-setup.exe` from Releases — zero-UAC user-level install to `%LOCALAPPDATA%\Programs\agy-route\`. Launches the built-in first-run setup wizard automatically to detect Antigravity IDE, `agy` CLI, and local upstream proxies, and configure the TUN-free shortcut, autostart, `agyr` shims, and `agy` CLI `statusLine` in one click.
- **Portable ZIP**: Download `agy-route-vX.Y.Z-windows-x86_64-portable.zip`, extract anywhere, and run `agy-route.exe`. Moving the folder later is safe — startup self-healing automatically updates all enabled external paths.

## Build from Source

> Requires **Windows 10/11 (x64)** and **Rust ≥ 1.85** (`edition = "2024"`).

```powershell
# Run full test suite (unit + real-TCP bridge E2E + headless GPUI UI tests)
cargo test

# Build release binaries (GUI + CLI)
cargo build --release

# Optional: build Windows installer locally with Inno Setup 6
iscc installer\agy-route.iss

# Launch GPUI desktop app
.\target\release\agy-route.exe

# CLI examples
.\target\release\agy-route-cli.exe ls --ok
.\target\release\agy-route-cli.exe current --json
.\target\release\agy-route-cli.exe launch-ide
.\target\release\agy-route-cli.exe ide status
.\target\release\agy-route-cli.exe ide doctor
.\target\release\agy-route-cli.exe ide next --dry-run
.\target\release\agy-route-cli.exe ide overlay inject
.\target\release\agy-route-cli.exe ide shortcut install
.\target\release\agy-route-cli.exe cli install
.\target\release\agy-route-cli.exe cli alias 1 a
.\target\release\agy-route-cli.exe statusline install
.\target\release\agy-route-cli.exe statusline preview
.\target\release\agy-route-cli.exe mcp-config status
.\target\release\agy-route-cli.exe mcp-config install antigravity
.\target\release\agy-route-cli.exe autostart on

# Built-in stdio MCP Server entry (configured automatically by `mcp-config install`):
.\target\release\agy-route-cli.exe mcp

# After `cli install` (new terminal in any project directory):
agyr                         # Launch agy with current active account's isolated proxy
agyr-a -c                    # Switch to alias `a` and resume latest conversation in cwd
agyr next -c                 # Switch to next account in relay order and resume conversation
```

## Data Storage

- Default data directory: `~/.agy-route/` (`agy-route.db`), with sensitive tokens and proxy credentials encrypted via Windows DPAPI.
- Override via `AGY_ROUTE_DATA_DIR` (backward compatible with `AGY_SWITCH_DATA_DIR` / `AG_SWITCH_DATA_DIR`).
- Automatic backward compatibility with legacy `~/.agy-switch/` and `~/.ag-switcher/` (`agy-switch.db` / `ag-switch.db`).

## Acknowledgements

- Embedded pure-browser IDE UI enhancement modules (`assets/native_ui/`) are adapted from [WhiteBr1ck/agy-powertools](https://github.com/WhiteBr1ck/agy-powertools) under the MIT License (see [assets/native_ui/LICENSE](./assets/native_ui/LICENSE) and [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md)).

## License

MIT License — see [LICENSE](./LICENSE).
