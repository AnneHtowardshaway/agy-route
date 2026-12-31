use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, bail};

use crate::bridge::probe::probe_node_via_bridge;
use crate::bridge::{BridgeManager, detect_local_proxy_candidates};
use crate::cli_style::{ColumnSpec, Table, Theme, format_bytes, pad_right_visible, truncate_plain};
use crate::core::autostart::autostart_status;
use crate::core::browser::{
    APPEAL_URL, detect_camoufox, install_camoufox_from_github, launch_account_browser_with_addons,
    list_running_browser_profiles, sync_browser_profiles_from_registry,
};
use crate::core::cli_shims::{
    clean_legacy_ps_profile_agy_wrapper, inspect_cli_shim_status, install_cli_shims,
    sync_cli_shims_if_installed, uninstall_cli_shims,
};
use crate::core::discovery::detect_antigravity;
use crate::core::fingerprint::restore_baseline;
use crate::core::gemini_bridge::{
    GeminiBridgeSupervisor, add_bridge_workspace, apply_agy_route_bridge_patches,
    approve_pairing_code, detect_firefox_addon_dir, install_or_repair_components,
    probe_bridge_endpoint, remove_bridge_workspace,
};
use crate::core::ide_ui::{dispose_page_overlay_surfaces, probe_and_inject_once_cli};
use crate::core::importer::{
    commit_imported_accounts, detect_antigravity_tools_accounts_dir,
    detect_cockpit_tools_accounts_dir, ensure_non_empty_import, format_import_summary,
    import_from_browser_registry, import_proxies_from_text,
    parse_accounts_from_path_report,
};
use crate::core::keyring_win::capture_current_keyring_account;
use crate::core::models::{AppSettings, BridgeMode, GEMINI_WEB_APP_URL, SwitchTarget};
use crate::core::process::{
    exec_agy_inline, format_powershell_env_snippet, format_shell_env_snippet, ide_shortcut_path,
    ide_start_menu_shortcut_path, inspect_ide_runtime, install_ide_shortcut,
    is_ide_shortcut_installed, launch_desktop_with_proxy, remove_ide_shortcut,
};
use crate::core::storage::Store;
use crate::core::switcher::{
    SwitchOptions, detect_active_system_state, perform_account_switch, resolve_account_query,
    resolve_bound_proxy,
};

/// 判断参数是否属于 CLI 子命令；返回 `Some(exit_code)` 表示已作为 CLI 处理完毕。
pub fn try_run_cli(args: &[String]) -> Option<i32> {
    if args.len() < 2 {
        return None;
    }
    let sub = args[1].as_str();
    if sub == "--minimized" || sub == "--hidden" || sub == "--launch-ide" {
        return None;
    }

    // 同步快速路径：供 `agy` CLI 每 300ms 调用的原生 statusLine 渲染器（跳过 Tokio 建堆，<5ms 返回）
    if sub == "statusline" && args.len() == 2 {
        return Some(crate::core::cli_statusline::run_statusline_from_stdin());
    }

    // 对 stdio 协议子命令（mcp / acp / statusline）跳过 AttachConsole，避免绑定父终端控制台组后被 Ctrl+C 误杀或污染协议流
    if sub != "mcp" && sub != "acp" && sub != "statusline" {
        attach_parent_console_if_windows();
    }

    let rt = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[agy-route] 初始化异步运行时失败: {e}");
            return Some(1);
        }
    };

    match rt.block_on(dispatch_cli(sub, &args[2..])) {
        Ok(code) => Some(code),
        Err(e) => {
            let err_theme = Theme::stderr();
            eprintln!("{}", err_theme.err_line(&format!("错误: {e}")));
            Some(1)
        }
    }
}

fn attach_parent_console_if_windows() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn AttachConsole(dw_process_id: u32) -> i32;
        }
        const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

async fn dispatch_cli(sub: &str, rest: &[String]) -> Result<i32> {
    match sub {
        "help" | "-h" | "--help" => {
            print_help();
            Ok(0)
        }
        "-V" | "--version" | "version" => {
            let theme = Theme::stdout();
            println!(
                "{} {}",
                theme.bold("agy-route"),
                theme.cyan(concat!("v", env!("CARGO_PKG_VERSION")))
            );
            Ok(0)
        }
        "ls" | "list" => cmd_list(rest),
        "current" | "whoami" => cmd_current(rest),
        "env" => cmd_env(rest),
        "use" | "switch" => cmd_use(rest).await,
        "run-agy" | "agyr" => cmd_run_agy(rest).await,
        "statusline" => cmd_statusline(rest),
        "cli" => cmd_cli_shims(rest),
        "mcp" => {
            crate::core::mcp_server::run_stdio_mcp_server().await?;
            Ok(0)
        }
        "mcp-config" => cmd_mcp_config(rest),
        "acp" => cmd_acp(rest).await,
        "acp-test" => cmd_acp_test(rest).await,
        "acp-config" => cmd_acp_config(rest),
        "launch-ide" => cmd_launch_ide(rest),
        "ide" => cmd_ide(rest).await,
        "bind" => cmd_bind(rest),
        "refresh" => cmd_refresh(rest).await,
        "probe-ban" => cmd_probe_ban(rest).await,
        "oauth-url" => cmd_oauth_url(),
        "oauth-exchange" => cmd_oauth_exchange(rest).await,
        "add-rt" => cmd_add_rt(rest).await,
        "browser" => cmd_browser(rest).await,
        "bridge" | "gemini-bridge" => cmd_gemini_bridge(rest).await,
        "bundle" => cmd_bundle(rest),
        "daemon" => cmd_daemon(rest).await,
        "proxy" => cmd_proxy(rest).await,
        "import" => cmd_import(rest),
        "capture" => cmd_capture(),
        "autostart" => cmd_autostart(rest),
        "restore-baseline" => cmd_restore_baseline(),
        other => {
            let err_theme = Theme::stderr();
            eprintln!(
                "{}",
                err_theme.err_line(&format!(
                    "未知子命令: {other}（运行 `agy-route-cli --help` 查看完整帮助）"
                ))
            );
            Ok(2)
        }
    }
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

fn print_help() {
    let theme = Theme::stdout();
    theme.print_header(
        concat!("v", env!("CARGO_PKG_VERSION")),
        Some("Antigravity 多账号隔离切换与免 TUN 路由工具"),
    );

    let groups: &[(&str, &[(&str, &str)])] = &[
        (
            "常用切换与查询",
            &[
                ("agy-route", "启动 GPUI 桌面窗口"),
                ("ls [--ok] [--json]", "列出账号、配额摘要、专属出口与健康状态"),
                ("current [--json]", "查看当前系统 Keyring、指纹与绑定出口"),
                ("use <序号|邮箱> [选项] [-- agy参数]", "切换账号并带专属代理运行客户端"),
                ("env <序号|邮箱>", "输出该账号的 PowerShell 代理环境变量片段"),
                ("bind <序号|邮箱> <出口名|端口|none>", "绑定或解绑账号代理出口（支持多号共用）"),
                ("refresh <序号|邮箱>", "经专属桥接单号刷新 Token 与配额档位"),
                ("probe-ban <序号|邮箱>", "经专属桥接单号验封探活（测推理入口）"),
            ],
        ),
        (
            "Antigravity 免 TUN 托管",
            &[
                ("launch-ide [目录/参数...]", "确保 18921 动态路由在线并免 TUN 启动 Antigravity"),
                ("ide status [--json]", "查看 18921 动态路由、流量统计与自动换号状态"),
                ("ide doctor [--json]", "跨机器环境体检（客户端路径、托管、端口、快捷方式）"),
                ("ide next [--group ...] [--dry-run]", "智能推荐或一键切换至最佳下一 Pro 号并重启"),
                ("ide takeover", "一键托管重启（关闭未托管 Antigravity 并经 18921 隔离重启）"),
                ("ide shortcut <install|remove|status>", "安装/移除桌面与开始菜单「Antigravity (免TUN)」快捷方式"),
                ("ide overlay <inject|dispose>", "手动注入或卸载纯 Rust 原生 Antigravity 增强面板"),
            ],
        ),
        (
            "终端启动器与 MCP 编排",
            &[
                ("statusline <install|uninstall|preview>", "为 agy CLI 启用原生底部遥测状态栏（上下文/速度/额度/出口）"),
                ("cli <status|install|uninstall|alias>", "管理 agyr 终端启动器、agy-route-cli PATH 与短别名"),
                ("run-agy [--alias <别名>] [agy参数...]", "供 agyr / agyr-<别名> 调用：自动选路并原地运行 agy"),
                ("mcp", "启动标准 MCP stdio Server（供多账号并发编排 agy CLI）"),
                ("mcp-config <status|install|uninstall>", "检测或一键写入/移除 Antigravity / Claude / Codex 配置"),
                ("acp [--account <auto|active|别名>] [--strategy <sequential|spread>]", "启动标准 2ACP 多账号独立代理聚合路由器（顺位吃满+无缝热切）"),
                ("acp-test [--account <...>] [--json]", "一键 0 额度端到端握手自检（验证 agy/代理/令牌/模型）"),
                ("acp-config <status|install|uninstall> [t3code|orca|acpx|zed|all]", "检测或一键接入/移除热门 ACP 客户端配置"),
            ],
        ),
        (
            "出口代理池",
            &[
                ("proxy status [--up] [--json]", "查看本地桥接端口监听、出口 IP 与送中状态"),
                ("proxy probe <名称|端口>", "单节点探测出口 IP 与 Google 送中状态"),
                ("proxy import <relays.json|txt>", "批量导入出口代理节点"),
                ("proxy sync-registry [--external]", "一键同步外部代理台账文件（registry.json）"),
            ],
        ),
        (
            "隔离浏览器 (Camoufox)",
            &[
                ("browser status [--json]", "查看 Camoufox 内核探测与 Profile 绑定统计"),
                ("browser install", "一键下载安装官方最新版 Camoufox Windows 独立内核"),
                ("browser open <序号|邮箱> [url]", "经绑定出口拉起隔离浏览器（运行中则新开标签页）"),
                ("browser verify / appeal <序号|邮箱>", "一键同出口打开最新验证链接或官方申诉页"),
                ("browser bind <序号|邮箱> <目录|none>", "手动绑定或解绑账号的 Camoufox Profile 目录"),
                ("browser sync-profiles [路径]", "从台账按邮箱（含 Gmail 归一化）批量认领存量 Profile"),
            ],
        ),
        (
            "Gemini Bridge Web 隔离桥接",
            &[
                ("bridge status [--json]", "查看四大隔离组件、隧道端点与受控项目目录状态"),
                ("bridge open <序号|邮箱>", "经账号专属出口拉起预装 Bridge 扩展的隔离 Camoufox"),
                ("bridge tunnel | serve", "前台启动受管 Gemini Bridge 服务（支持 CF 临时 / CF 固定 / 自定义反代）"),
                ("bridge probe [--json]", "端到端检测本机端口、公网 HTTPS 证书与反代回源连通性"),
                ("bridge approve <配对码>", "批准隔离浏览器中弹出的 Gemini MCP 配对码"),
                ("bridge add-project <目录> [--default]", "登记允许 Gemini Bridge 受控访问的本地项目目录"),
                ("bridge remove-project <项目ID>", "移除已登记的本地项目目录"),
                ("bridge install [--with-cloudflared]", "一键自动安装或修复 Gemini Bridge 与扩展"),
                ("bridge relay [status|on|off|next|none|<序号>]", "多账号接力持棒：只有持棒账号可写入/执行命令，其余只读"),
                ("bridge relay bind <尾号> <序号> | redetect | reconcile", "手动绑定 / 重新识别连接归属 / 立即对账一次"),
                ("bridge relay auto|read|cooldown <值>", "自动换棒开关 / 非持棒 read 模式 / 交棒冷却分钟"),
            ],
        ),
        (
            "加密同步包与后台 Web 控制台",
            &[
                ("bundle export <out.agybundle> [--passphrase <口令>] [--with-browser-profiles]", "导出 AES-256-GCM 加密同步包（含代理/账号/顺位队列）"),
                ("bundle import <in.agybundle> [--passphrase <口令>] [--merge|--replace] [--sync-hop]", "解密并导入同步包（自动以本机原生加密重新落盘）"),
                ("bundle inspect <in.agybundle> [--json]", "免密查看同步包来源平台、账号/代理数与浏览器态信息"),
                ("daemon [--web [地址]] [--web-key <密钥>] [--web-no-auth] [--no-refresh]", "前台守护：拉起 :109XX 隔离代理池与 256-bit 密钥鉴权 Web 控制台（支持记住可信设备）"),
                ("daemon reset-web-key [--revoke-devices]", "轮换生成新的 256-bit Web 访问密钥（可选同时踢出全部已信任设备）"),
                ("daemon revoke-web-devices", "立即吊销所有已记住的浏览器受信任设备"),
            ],
        ),
        (
            "入库与系统维护",
            &[
                ("add-rt <代理名|端口> <refresh_token>", "经指定出口验证 RT 并自动识别邮箱入库（免浏览器）"),
                (
                    "import <文件|目录|--cockpit|--antigravity-tools>",
                    "导入 Cockpit Tools / Antigravity Tools / 历史账号凭据（仅落盘，不并发刷号）",
                ),
                ("capture", "捕获当前 Windows Keyring 登录账号"),
                ("autostart <on|off|status>", "开启/关闭 Windows 开机自启（托盘守护 18921）"),
                ("restore-baseline", "回滚至首次接管前的原机凭据与指纹"),
            ],
        ),
    ];

    const CMD_COL_W: usize = 39;
    for (group_title, entries) in groups {
        theme.print_section(group_title);
        for (cmd, desc) in *entries {
            let padded = pad_right_visible(cmd, CMD_COL_W);
            println!("  {}  {}", theme.cyan(&padded), desc);
        }
    }

    theme.print_section("常用选项");
    let opts: &[(&str, &str)] = &[
        ("--target <agy|classic|ide>", "use 目标端（默认 agy）"),
        ("-c, --continue / --no-launch / --force", "use 接续会话 / 仅落盘 / 忽略运行进程警告"),
        ("--json / -V, --version / NO_COLOR=1", "结构化 JSON 输出 / 查看版本 / 禁用彩色"),
    ];
    for (flag, desc) in opts {
        let padded = pad_right_visible(flag, CMD_COL_W);
        println!("  {}  {}", theme.dim(&padded), desc);
    }
    println!();
}

/// 提取账号的 Gemini / Claude 5H & 周配额百分比（复用 `quota_group_key`）。
fn summarize_account_quota_pcts(
    acc: &crate::core::models::AccountRecord,
) -> (Option<(i32, i32)>, Option<(i32, i32)>) {
    let Some(q) = acc.quota.as_ref() else {
        return (None, None);
    };
    let mut gemini: Option<(Option<i32>, Option<i32>)> = None;
    let mut claude: Option<(Option<i32>, Option<i32>)> = None;
    for g in &q.quota_groups {
        let ids = g
            .buckets
            .iter()
            .map(|b| b.bucket_id.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let key = crate::core::autoswitch::quota_group_key(&g.display_name, &ids);
        let slot = match key.as_str() {
            "gemini" => &mut gemini,
            "claude" => &mut claude,
            _ => continue,
        };
        let entry = slot.get_or_insert((None, None));
        for b in &g.buckets {
            let pct = (b.remaining_fraction * 100.0).round().clamp(0.0, 100.0) as i32;
            let is_weekly = b.window.eq_ignore_ascii_case("weekly")
                || b.bucket_id.to_ascii_lowercase().contains("weekly");
            if is_weekly {
                entry.1 = Some(entry.1.map_or(pct, |cur| cur.min(pct)));
            } else {
                entry.0 = Some(entry.0.map_or(pct, |cur| cur.min(pct)));
            }
        }
    }
    let flatten = |opt: Option<(Option<i32>, Option<i32>)>| -> Option<(i32, i32)> {
        let (h5, wk) = opt?;
        match (h5, wk) {
            (Some(a), Some(b)) => Some((a, b)),
            (Some(a), None) => Some((a, a)),
            (None, Some(b)) => Some((b, b)),
            (None, None) => None,
        }
    };
    (flatten(gemini), flatten(claude))
}

fn format_quota_cell(acc: &crate::core::models::AccountRecord, theme: Theme) -> String {
    let (g, c) = summarize_account_quota_pcts(acc);
    let paint = |label: &str, h5: i32, wk: i32| -> String {
        let low = h5.min(wk);
        let raw = format!("{label} {h5}/{wk}");
        if low >= 50 {
            theme.green(&raw)
        } else if low >= 15 {
            theme.yellow(&raw)
        } else {
            theme.red(&raw)
        }
    };
    match (g, c) {
        (Some((gh, gw)), Some((ch, cw))) => {
            format!("{} {} {}", paint("G", gh, gw), theme.dim("·"), paint("C", ch, cw))
        }
        (Some((gh, gw)), None) => paint("G", gh, gw),
        (None, Some((ch, cw))) => paint("C", ch, cw),
        (None, None) => theme.dim("-"),
    }
}

fn cmd_list(rest: &[String]) -> Result<i32> {
    let json_mode = has_flag(rest, "--json");
    let ok_only = has_flag(rest, "--ok") || has_flag(rest, "--healthy");
    let store = Store::open_default()?;
    let settings = store.load_settings()?;
    let accounts = store.list_accounts()?;
    let proxies = store.list_proxies()?;
    let (active_email, active_inst) = detect_active_system_state(&settings);

    let mut json_rows = Vec::new();
    let mut healthy_cnt = 0usize;
    let mut warn_cnt = 0usize;
    let mut bad_cnt = 0usize;

    let theme = Theme::stdout();
    let mut tbl = Table::new(vec![
        ColumnSpec::right("#"),
        ColumnSpec::left("Act"),
        ColumnSpec::left("Alias"),
        ColumnSpec::left("Email"),
        ColumnSpec::left("Tier"),
        ColumnSpec::left("Quota (5H/周)"),
        ColumnSpec::left("Proxy"),
        ColumnSpec::left("Status"),
    ]);

    for (idx, a) in accounts.iter().enumerate() {
        let is_active = active_email
            .as_deref()
            .map(|e| e.eq_ignore_ascii_case(&a.email))
            .unwrap_or(false);
        let issue = a.quota.as_ref().and_then(|q| q.short_issue_badge());
        let is_healthy = !a.disabled && issue.is_none();
        if is_healthy {
            healthy_cnt += 1;
        } else if !a.disabled && issue == Some("需验证") {
            warn_cnt += 1;
        } else {
            bad_cnt += 1;
        }
        if ok_only && !is_healthy {
            continue;
        }

        let bound_proxy = a
            .bound_proxy_id
            .as_deref()
            .and_then(|pid| proxies.iter().find(|p| p.id == pid));
        let (proxy_plain, proxy_cell) = match bound_proxy {
            Some(p) => {
                let s = format!("{} (:{} )", p.name, p.effective_port()).replace(" )", ")");
                let styled = format!(
                    "{} {}",
                    p.name,
                    theme.dim(&format!("(:{})", p.effective_port()))
                );
                (s, styled)
            }
            None if a.bound_proxy_id.is_some() => ("缺失".into(), theme.red("缺失")),
            None => ("未绑定".into(), theme.dim("未绑定")),
        };

        let status_plain = if a.disabled {
            "禁用"
        } else if let Some(badge) = issue {
            badge
        } else {
            "正常"
        };
        let status_cell = if a.disabled {
            theme.dim_badge("禁用")
        } else if let Some(badge) = issue {
            if badge.contains("封禁") || badge.contains("不支持") || badge.contains("停用") {
                theme.err_badge(badge)
            } else {
                theme.warn_badge(badge)
            }
        } else {
            theme.ok_badge("正常")
        };

        let (g_q, c_q) = summarize_account_quota_pcts(a);
        if json_mode {
            json_rows.push(serde_json::json!({
                "index": idx + 1,
                "active": is_active,
                "alias": if a.cli_alias.is_empty() { serde_json::Value::Null } else { serde_json::json!(a.cli_alias) },
                "email": a.email,
                "tier": a.tier_label(),
                "proxy": proxy_plain,
                "proxy_port": bound_proxy.map(|p| p.effective_port()),
                "status": status_plain,
                "disabled": a.disabled,
                "quota": {
                    "gemini": g_q.map(|(h5, wk)| serde_json::json!({ "h5": h5, "weekly": wk })),
                    "claude": c_q.map(|(h5, wk)| serde_json::json!({ "h5": h5, "weekly": wk })),
                }
            }));
            continue;
        }

        let mark_cell = if is_active {
            theme.bold_cyan("★")
        } else {
            String::new()
        };
        let alias_cell = if a.cli_alias.is_empty() {
            theme.dim("-")
        } else {
            theme.cyan(&a.cli_alias)
        };
        let email_cell = if is_active {
            theme.bold(&a.email)
        } else if a.disabled {
            theme.dim(&a.email)
        } else {
            a.email.clone()
        };
        let tier_raw = a.tier_label();
        let tier_cell = match tier_raw {
            "PRO" | "ULTRA" => theme.bold_cyan(tier_raw),
            "FREE" => theme.dim(tier_raw),
            _ => theme.yellow(tier_raw),
        };
        let quota_cell = format_quota_cell(a, theme);

        tbl.add_row(vec![
            theme.dim(&(idx + 1).to_string()),
            mark_cell,
            alias_cell,
            email_cell,
            tier_cell,
            quota_cell,
            proxy_cell,
            status_cell,
        ]);
    }

    if json_mode {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "active_email": active_email,
                "installation_id": active_inst,
                "summary": {
                    "total": accounts.len(),
                    "healthy": healthy_cnt,
                    "validation_required": warn_cnt,
                    "disabled_or_banned": bad_cnt,
                },
                "accounts": json_rows,
            }))?
        );
        return Ok(0);
    }

    let subtitle = format!(
        "当前 {} · 指纹 {}",
        active_email.as_deref().unwrap_or("未登录"),
        active_inst
            .as_deref()
            .map(|s| truncate_plain(s, 14))
            .unwrap_or_else(|| "-".into())
    );
    theme.print_header("账号列表", Some(&subtitle));
    if tbl.is_empty() {
        println!(
            "  {}",
            theme.dim(if ok_only {
                "没有符合 --ok 条件的可用账号"
            } else {
                "暂无已纳管账号"
            })
        );
    } else {
        print!("{}", tbl.render(theme));
    }
    println!(
        "{}  {}  {}  {}{}",
        theme.dim(&format!("共 {} 个账号", accounts.len())),
        theme.green(&format!("● 正常 {healthy_cnt}")),
        theme.yellow(&format!("▲ 需验证 {warn_cnt}")),
        theme.dim(&format!("○ 封禁/禁用 {bad_cnt}")),
        if !ok_only && (warn_cnt + bad_cnt) > 0 {
            theme.dim("   （加 --ok 仅看正常号 · --json 输出 JSON）")
        } else {
            String::new()
        }
    );
    Ok(0)
}

fn cmd_current(rest: &[String]) -> Result<i32> {
    let json_mode = has_flag(rest, "--json");
    let store = Store::open_default()?;
    let settings = store.load_settings()?;
    let (email, inst) = detect_active_system_state(&settings);
    let kr_status = crate::core::keyring_win::read_system_keyring_status();
    let kr_source = match &kr_status {
        crate::core::keyring_win::KeyringReadStatus::Found { source, .. } => Some(source.as_str()),
        _ => None,
    };

    let acc = email
        .as_deref()
        .and_then(|e| store.find_account_by_email(e).ok().flatten());
    let proxy = acc
        .as_ref()
        .and_then(|a| resolve_bound_proxy(&store, a).ok());

    if json_mode {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "keyring_email": email,
                "keyring_source": kr_source,
                "agy_installation_id": inst,
                "tier": acc.as_ref().map(|a| a.tier_label()),
                "alias": acc.as_ref().and_then(|a| if a.cli_alias.is_empty() { None } else { Some(a.cli_alias.clone()) }),
                "bound_proxy": proxy.as_ref().map(|p| serde_json::json!({
                    "name": p.name,
                    "port": p.effective_port(),
                    "url": format!("http://127.0.0.1:{}", p.effective_port()),
                    "egress_ip": p.last_egress_ip,
                })),
            }))?
        );
        return Ok(0);
    }

    let theme = Theme::stdout();
    theme.print_header("当前生效状态", None);
    let email_val = match &email {
        Some(e) => {
            let tier = acc
                .as_ref()
                .map(|a| format!(" {}", theme.bold_cyan(&format!("[{}]", a.tier_label()))))
                .unwrap_or_default();
            let src_hint = kr_source
                .map(|s| format!(" {}", theme.dim(&format!("({s})"))))
                .unwrap_or_default();
            format!("{}{tier}{src_hint}", theme.bold(e))
        }
        None => match &kr_status {
            crate::core::keyring_win::KeyringReadStatus::NullToken { source } => {
                theme.warn_badge(&format!("未登录（{} 的 token 为空）", source.label()))
            }
            crate::core::keyring_win::KeyringReadStatus::ParseError { source, message } => {
                theme.warn_badge(&format!("凭据解析失败（{}：{message}）", source.label()))
            }
            _ => theme.warn_badge("未登录"),
        },
    };
    theme.print_kv("Keyring 账号", 14, &email_val);
    theme.print_kv(
        "安装指纹",
        14,
        &theme.dim(inst.as_deref().unwrap_or("-")),
    );
    let proxy_val = match &proxy {
        Some(p) => {
            let ip_part = p
                .last_egress_ip
                .as_deref()
                .map(|ip| format!(" · {}", theme.dim(ip)))
                .unwrap_or_default();
            format!(
                "{} {} {}{ip_part}",
                theme.green(&p.name),
                theme.dim("→"),
                theme.cyan(&format!("http://127.0.0.1:{}", p.effective_port()))
            )
        }
        None => theme.warn_badge("未绑定专属出口"),
    };
    theme.print_kv("专属出口", 14, &proxy_val);
    if let Some(a) = &acc {
        theme.print_kv("配额摘要", 14, &format_quota_cell(a, theme));
    }
    Ok(0)
}

fn cmd_env(rest: &[String]) -> Result<i32> {
    let force_ps = rest.iter().any(|a| a == "--pwsh" || a == "--powershell");
    let query = rest
        .iter()
        .find(|a| !a.starts_with('-'))
        .ok_or_else(|| anyhow::anyhow!("用法: agy-route env <序号|邮箱> [--pwsh]"))?;
    let store = Store::open_default()?;
    let acc = resolve_account_query(&store, query)?;
    let proxy = resolve_bound_proxy(&store, &acc)?;
    if force_ps {
        print!("{}", format_powershell_env_snippet(proxy.effective_port(), &acc.email));
    } else {
        print!("{}", format_shell_env_snippet(proxy.effective_port(), &acc.email));
    }
    Ok(0)
}

fn is_port_listening(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(150)).is_ok()
}

pub(crate) fn daemon_http_request(
    control_port: u16,
    method: &str,
    path: &str,
    body: Option<&str>,
    read_timeout_secs: u64,
) -> Result<(u16, String)> {
    let addr = SocketAddr::from(([127, 0, 0, 1], control_port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(400))
        .map_err(|e| anyhow!("无法连接 agy-route 后台守护 (127.0.0.1:{control_port}): {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(read_timeout_secs)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
    let token_header = crate::core::storage::resolve_data_dir()
        .ok()
        .and_then(|dir| crate::core::storage::read_control_token(&dir))
        .map(|tok| format!("X-Agy-Token: {tok}\r\n"))
        .unwrap_or_default();
    let payload = body.unwrap_or("");
    let req = if body.is_some() {
        format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{control_port}\r\n{token_header}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            payload.len(),
            payload
        )
    } else {
        format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{control_port}\r\n{token_header}Content-Length: 0\r\nConnection: close\r\n\r\n"
        )
    };
    stream.write_all(req.as_bytes())?;
    let mut resp_bytes = Vec::new();
    let _ = stream.read_to_end(&mut resp_bytes);
    let resp_str = String::from_utf8_lossy(&resp_bytes).to_string();
    let status = resp_str
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(500);
    let resp_body = resp_str
        .split_once("\r\n\r\n")
        .map(|(_, b)| b.to_string())
        .unwrap_or_default();
    Ok((status, resp_body))
}

pub fn wake_daemon_window(control_port: u16) {
    let _ = daemon_http_request(control_port, "POST", "/api/window/show", None, 2);
}

/// 确保后台 `agy-route --minimized` 托盘守护在线（承载 18921 动态路由与全部 109XX 桥接）。
pub fn ensure_daemon_running(control_port: u16) -> Result<()> {
    if is_port_listening(control_port) {
        return Ok(());
    }
    let gui_exe = crate::core::autostart::resolve_gui_executable()?;

    std::process::Command::new(&gui_exe)
        .arg("--minimized")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| anyhow!("自动拉起后台托盘守护 {} 失败: {e}", gui_exe.display()))?;

    let deadline = Instant::now() + Duration::from_secs(7);
    while Instant::now() < deadline {
        if is_port_listening(control_port) {
            std::thread::sleep(Duration::from_millis(250));
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    bail!(
        "等待 agy-route 后台守护 (127.0.0.1:{control_port}) 就绪超时，请手动打开 agy-route 主程序"
    )
}

/// 供桌面快捷方式（`agy-route.exe --launch-ide`）与 CLI `launch-ide` 共用：
/// 自动确保托盘守护在线并经 `18921` 动态路由免 TUN 拉起 Antigravity。
pub fn ensure_daemon_and_launch_ide(settings: &AppSettings) -> Result<String> {
    ensure_daemon_and_launch_ide_with_args(settings, &[])
}

/// 带附加工作区/文件参数透传的免 TUN 直启入口。
pub fn ensure_daemon_and_launch_ide_with_args(
    settings: &AppSettings,
    extra_args: &[String],
) -> Result<String> {
    ensure_daemon_running(settings.control_port)?;
    let body_json = if extra_args.is_empty() {
        None
    } else {
        Some(serde_json::json!({ "args": extra_args }).to_string())
    };
    let (status, body) = daemon_http_request(
        settings.control_port,
        "POST",
        "/api/ide/launch",
        body_json.as_deref(),
        15,
    )?;
    let v: serde_json::Value = serde_json::from_str(&body).unwrap_or_else(|_| serde_json::json!({}));
    if status == 200 && v["ok"].as_bool() == Some(true) {
        Ok(v["message"]
            .as_str()
            .unwrap_or("已免 TUN 拉起 Antigravity")
            .to_string())
    } else {
        bail!(
            "{}",
            v["error"]
                .as_str()
                .unwrap_or("免 TUN 启动 Antigravity 失败")
        )
    }
}

fn cmd_launch_ide(rest: &[String]) -> Result<i32> {
    let store = Store::open_default()?;
    let settings = store.load_settings()?;
    let msg = ensure_daemon_and_launch_ide_with_args(&settings, rest)?;
    println!("[agy-route] {msg}");
    Ok(0)
}

/// 终端快捷启动器核心入口（供 `agyr`、`agyr-<别名>`、`agy`、`agy-<别名>` 调用）：
/// 1. 自动确保后台守护在线；
/// 2. 解析目标账号（指定别名则安全静默切换 CLI 凭据，未指定则读取当前 Keyring）；
/// 3. Fail-Closed 校验出口与封禁态；
/// 4. 智能选路：若目标账号与 `:18921` 一致则走 `:18921` 享受三栏分流，否则自动走该号专属 `:109XX` 单号隔离防串号；
/// 5. 在当前目录原地执行真 `agy.exe` 并原样透传所有参数。
async fn cmd_run_agy(rest: &[String]) -> Result<i32> {
    let mut requested_alias: Option<String> = None;
    let mut pick_next = false;
    let mut pass_args: Vec<String> = Vec::new();
    let mut i = 0usize;
    if let Some(first) = rest.first() {
        if first == "--alias" && rest.len() >= 2 {
            requested_alias = Some(rest[1].clone());
            i = 2;
        } else if first.eq_ignore_ascii_case("next") || first.eq_ignore_ascii_case("@next") {
            pick_next = true;
            i = 1;
        } else if let Some(stripped) = first.strip_prefix("@") {
            if !stripped.is_empty() {
                requested_alias = Some(stripped.to_string());
                i = 1;
            }
        }
    }
    pass_args.extend_from_slice(&rest[i..]);

    let store = Store::open_default()?;
    let settings = store.load_settings()?;

    // 当开启 2ACP 且外部客户端（如 Orca）直接经 `agy` shim 调用 `agy acp ...` 时，
    // 自动将 Google 账号会话转发给 2ACP 多账号聚合路由（透传 `--dangerously-skip-permissions` 等参数）。
    if !pick_next
        && settings.acp_enabled
        && pass_args
            .first()
            .is_some_and(|a| a.eq_ignore_ascii_case("acp"))
        && !pass_args.iter().skip(1).any(|a| {
            a == "--help"
                || a == "-h"
                || a == "--gemini-dir"
                || a.starts_with("--gemini-dir=")
        })
    {
        let mut acp_args: Vec<String> = Vec::new();
        if let Some(ref alias) = requested_alias {
            acp_args.push("--account".to_string());
            acp_args.push(alias.clone());
        }
        acp_args.extend(pass_args.iter().skip(1).cloned());
        return cmd_acp(&acp_args).await;
    }

    ensure_daemon_running(settings.control_port)?;

    let (active_email, active_inst) =
        crate::core::switcher::detect_active_system_state_with_store(Some(&store), &settings);

    let account = if pick_next {
        // 防跨号串流护栏：`agyr next` 会改写系统全局 Keyring；若此时旧号 Antigravity IDE 仍在运行，
        // 强行热切会导致旧号 IDE 与新号凭据/出口串流，因此 Fail-Closed 拦截并指引使用安全冷切或独立 2ACP/别名会话。
        let running_ide = crate::core::process::list_running_desktop_pids(SwitchTarget::Classic);
        if !running_ide.is_empty() {
            bail!(
                "检测到运行中的 Antigravity IDE 进程 (PID {:?})，为防止运行中 IDE 发生跨号串 IP 或 Keyring 冲突，已阻断 `agyr next` 热切。\n\
                 请先关闭 Antigravity IDE 再执行 `agyr next`，或使用 `agy-route-cli switch <账号> --target classic` 执行受控冷切（独立并发终端请用 `agyr-<别名>` 或 2ACP）",
                running_ide
            );
        }
        let accounts = store.list_accounts()?;
        let proxies = store.list_proxies()?;
        let candidates = crate::core::autoswitch::rank_auto_switch_candidates_with_order(
            &accounts,
            &proxies,
            None,
            active_email.as_deref(),
            "",
            "",
            &settings.auto_switch_quota_group,
            settings.auto_switch_min_pct,
            settings.auto_switch_trigger_pct,
            &settings.auto_switch_order,
            settings.auto_switch_fallback_pool,
            chrono::Utc::now().timestamp(),
        );
        let best = candidates.into_iter().next().ok_or_else(|| {
            anyhow!(
                "没有找到符合条件的顺位接力账号（请检查常用账号编排队列与剩余额度设置）"
            )
        })?;
        let acc = store
            .get_account(&best.account_id)?
            .ok_or_else(|| anyhow!("目标账号不存在: {}", best.account_id))?;
        let bridge = BridgeManager::new();
        let _ = perform_account_switch(
            &store,
            &bridge,
            &acc.id,
            SwitchOptions {
                target: SwitchTarget::Agy,
                launch_after_switch: false,
                agy_continue: false,
                force_if_agy_running: true,
            },
        )
        .await?;
        let _ = daemon_http_request(settings.control_port, "POST", "/api/reload", None, 4);
        eprintln!(
            "[agyr next] 顺位接力 -> {} ({})",
            if acc.cli_alias.is_empty() {
                acc.email.clone()
            } else {
                format!("[{}] {}", acc.cli_alias, acc.email)
            },
            best.reason
        );
        acc
    } else if let Some(ref alias) = requested_alias {
        let acc = resolve_account_query(&store, alias)?;
        if acc.disabled {
            bail!("账号 {} 已停用，已阻断终端启动", acc.email);
        }
        if acc.quota.as_ref().is_some_and(|q| q.is_banned()) {
            bail!("账号 {} 已被标记为封禁，已阻断终端启动", acc.email);
        }
        let _ = resolve_bound_proxy(&store, &acc)?;
        acc
    } else {
        let email = active_email.as_deref().ok_or_else(|| {
            anyhow!("当前系统 Keyring 未登录任何账号，请先在 agy-route 切号或使用 agyr-<别名>")
        })?;
        let acc = store.find_account_by_email(email)?.ok_or_else(|| {
            anyhow!("当前 Keyring 账号 {email} 尚未纳入 agy-route 管理，已阻断启动防串号")
        })?;
        if acc.disabled {
            bail!("当前账号 {} 已停用，已阻断终端启动", acc.email);
        }
        if acc.quota.as_ref().is_some_and(|q| q.is_banned()) {
            bail!("当前账号 {} 已被标记为封禁，已阻断终端启动", acc.email);
        }
        acc
    };

    let proxy = resolve_bound_proxy(&store, &account)?;

    // 选路语义：
    // - 无参 `agyr` / `agyr next`：跟随主账号，优先复用 :18921 动态路由（与 IDE 完全同步、享三栏分流）；
    // - 指定别名 `agyr-<别名>` / `agyr --alias`：视作完全独立隔离会话，强制走专属 :109XX（绝不走 :18921，不参与主切号）。
    let isolated_alias_mode = requested_alias.is_some();
    let mut use_ide_router = false;
    let mut ide_router_port = settings.ide_router_port;
    let mut ide_route_mode = settings.ide_route_mode.clone();
    if !isolated_alias_mode {
        if let Ok((200, body)) =
            daemon_http_request(settings.control_port, "GET", "/api/ide/status", None, 3)
        {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                let listening = v["ide_router"]["listening"].as_bool() == Some(true);
                let router_acc_id = v["ide_router"]["account_id"].as_str();
                if listening && router_acc_id == Some(account.id.as_str()) {
                    use_ide_router = true;
                    if let Some(p) = v["ide_router"]["port"].as_u64() {
                        ide_router_port = p as u16;
                    }
                    if let Some(m) = v["ide_router"]["route_mode"].as_str() {
                        ide_route_mode = m.to_string();
                    }
                }
            }
        }
    }

    let (chosen_port, mode_label) = if use_ide_router {
        let m = if ide_route_mode.eq_ignore_ascii_case("global") {
            "全局路由"
        } else {
            "三栏分流"
        };
        (ide_router_port, m)
    } else {
        let single_port = proxy.effective_port();
        if !is_port_listening(single_port) {
            let _ = daemon_http_request(settings.control_port, "POST", "/api/reload", None, 4);
            let deadline = Instant::now() + Duration::from_secs(3);
            while Instant::now() < deadline && !is_port_listening(single_port) {
                std::thread::sleep(Duration::from_millis(120));
            }
        }
        if !is_port_listening(single_port) {
            bail!(
                "账号 {} 专属桥接端口 127.0.0.1:{single_port} ({}) 未监听，已 Fail-Closed 阻断启动",
                account.email,
                proxy.name
            );
        }
        (single_port, "独立单号隔离")
    };

    // 指定别名启动且目标账号与当前主号不同时：预刷新 Token 并采用短时 RAII 借还 Keyring，
    // 让新终端完成启动鉴权后自动无损还原主号凭据，彻底避免覆盖污染运行中的 IDE 主账号。
    let mut account = account;
    let need_temp_lease = isolated_alias_mode
        && (!active_email
            .as_deref()
            .is_some_and(|e| e.eq_ignore_ascii_case(&account.email))
            || active_inst.as_deref() != Some(account.device_profile.agy_installation_id.as_str()));
    if need_temp_lease {
        if let Ok((fresh, refreshed)) =
            crate::core::oauth::ensure_fresh_token_via_bridge(&account.token, chosen_port).await
        {
            if refreshed {
                account.token = fresh;
                let _ = store.upsert_account(&account);
            }
        }
    }

    let alias_tag = if account.cli_alias.is_empty() {
        String::new()
    } else {
        format!(" [{}]", account.cli_alias)
    };
    let err_theme = Theme::stderr();
    let quota_brief = format_quota_cell(&account, err_theme);
    eprintln!(
        "{} {}{alias_tag} {} {} {} {} {}",
        err_theme.bold_cyan("◆ agyr"),
        err_theme.bold(&account.email),
        err_theme.bold_cyan(&format!("[{}]", account.tier_label())),
        err_theme.dim("→"),
        err_theme.green(&proxy.name),
        err_theme.dim(&format!("(:{chosen_port} · {mode_label})")),
        format!("{} {quota_brief}", err_theme.dim("·"))
    );

    if need_temp_lease {
        let cross_lock = crate::core::keyring_win::CrossProcessKeyringLock::acquire(15_000)?;
        let _ = crate::core::keyring_win::recover_stale_keyring_lease_if_any(
            store.data_dir(),
            cross_lock.was_abandoned(),
        );
        let (cur_em, cur_inst) =
            crate::core::switcher::detect_active_system_state_with_store(Some(&store), &settings);
        let lease = crate::core::mcp_runner::KeyringLeaseGuard::acquire_if_needed(
            &account,
            cur_em.as_deref(),
            cur_inst.as_deref(),
            Some(store.data_dir()),
        )?;
        let agy_exe = crate::core::process::find_agy_executable(&settings);
        let mut cmd = std::process::Command::new(&agy_exe);
        for (k, v) in crate::core::process::proxy_env_pairs(chosen_port) {
            cmd.env(k, v);
        }
        cmd.env("AGY_ROUTE_CLI_MODE", "isolated");
        cmd.args(&pass_args);
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                drop(lease);
                drop(cross_lock);
                bail!("执行 {} 失败: {e}", agy_exe.display());
            }
        };
        // 等待 agy 完成启动凭据加载（最长 2.5s，若子进程提前退出则立即结束），随即自动还原主号 Keyring
        let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
        let restore_handle = std::thread::spawn(move || {
            let _ = done_rx.recv_timeout(Duration::from_millis(2500));
            drop(lease);
            drop(cross_lock);
        });
        let status = child
            .wait()
            .map_err(|e| anyhow!("等待 {} 退出失败: {e}", agy_exe.display()))?;
        let _ = done_tx.send(());
        let _ = restore_handle.join();
        return Ok(status.code().unwrap_or(0));
    }

    exec_agy_inline(chosen_port, &pass_args, &settings)
}

fn cmd_statusline(rest: &[String]) -> Result<i32> {
    let sub = rest.first().map(String::as_str).unwrap_or("status");
    let json_mode = has_flag(rest, "--json");
    let theme = Theme::stdout();

    match sub {
        "install" => {
            let stack = has_flag(rest, "--stack") || has_flag(rest, "--stack-with-default");
            let st = crate::core::cli_statusline::install_statusline_config(stack)?;
            if json_mode {
                println!("{}", serde_json::to_string_pretty(&st)?);
                return Ok(0);
            }
            println!(
                "{}",
                theme.ok_line(&format!(
                    "已为 agy CLI 启用原生实时遥测状态栏（{}）",
                    st.settings_path
                ))
            );
            theme.print_kv("渲染命令", 12, &theme.cyan(&st.expected_command));
            theme.print_kv(
                "显示模式",
                12,
                if st.stack_with_default {
                    "叠加在内置状态栏下方 (--stack)"
                } else {
                    "2 行精简替代模式（上下文进度条 / tok/s / 5H&周额度 / 专属出口）"
                },
            );
            println!(
                "  {}",
                theme.dim("提示：新开或重启 `agy` / `agyr` 即可生效；也可在对话中输入 `/statusline reset` 随时还原。")
            );
            Ok(0)
        }
        "uninstall" | "remove" | "off" => {
            let st = crate::core::cli_statusline::uninstall_statusline_config()?;
            if json_mode {
                println!("{}", serde_json::to_string_pretty(&st)?);
                return Ok(0);
            }
            println!(
                "{}",
                theme.ok_line(&format!(
                    "已移除 agy CLI 自定义状态栏配置（{}），恢复默认内置状态栏",
                    st.settings_path
                ))
            );
            Ok(0)
        }
        "status" => {
            let st = crate::core::cli_statusline::inspect_statusline_config()?;
            if json_mode {
                println!("{}", serde_json::to_string_pretty(&st)?);
                return Ok(0);
            }
            theme.print_header("agy CLI 原生遥测状态栏", None);
            theme.print_kv(
                "启用状态",
                14,
                &if st.enabled && st.points_to_current_cli {
                    theme.ok_badge("已启用（指向当前 agy-route-cli）")
                } else if st.enabled {
                    theme.warn_badge("已配置（指向其他命令/旧路径，建议重装同步）")
                } else if st.configured {
                    theme.dim_badge("已配置但处于关闭状态")
                } else {
                    theme.dim_badge("未配置（执行 `agy-route-cli statusline install` 一键启用）")
                },
            );
            theme.print_kv("配置文件", 14, &theme.dim(&st.settings_path));
            if let Some(cmd) = &st.command {
                theme.print_kv("当前命令", 14, &theme.cyan(cmd));
            }
            Ok(0)
        }
        "preview" => {
            theme.print_header("agy CLI 状态栏实时预览", None);
            print!("{}", crate::core::cli_statusline::render_preview(theme));
            Ok(0)
        }
        other => bail!(
            "未知 statusline 子命令: {other}（支持 install [--stack] / uninstall / status [--json] / preview）"
        ),
    }
}

fn cmd_cli_shims(rest: &[String]) -> Result<i32> {
    let store = Store::open_default()?;
    let mut settings = store.load_settings()?;
    let sub = rest.first().map(String::as_str).unwrap_or("status");

    match sub {
        "status" => {
            let json_mode = has_flag(rest, "--json");
            let st = inspect_cli_shim_status(store.data_dir(), settings.cli_override_agy);
            if json_mode {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "installed": st.installed,
                        "override_agy": st.override_agy,
                        "shims_dir": st.shims_dir,
                        "generated_commands": st.generated_commands,
                        "legacy_ps_profile_conflict": st.legacy_ps_profile_conflict,
                    }))?
                );
                return Ok(0);
            }
            let theme = Theme::stdout();
            theme.print_header("终端启动器 (agyr)", None);
            theme.print_kv(
                "安装状态",
                12,
                &if st.installed {
                    theme.ok_badge("已安装")
                } else {
                    theme.dim_badge("未安装")
                },
            );
            theme.print_kv(
                "托管原 agy",
                12,
                &if st.override_agy {
                    theme.ok_badge("已开启")
                } else {
                    theme.dim_badge("共存模式")
                },
            );
            theme.print_kv("Shims 目录", 12, &theme.dim(&st.shims_dir));
            if !st.generated_commands.is_empty() {
                theme.print_kv("可用命令", 12, &theme.cyan(&st.generated_commands.join(", ")));
            }
            if let Some(conflict) = st.legacy_ps_profile_conflict {
                println!(
                    "\n  {}",
                    theme.warn_line(&format!(
                        "检测到旧版 10808 PowerShell Profile 包装函数: {conflict}"
                    ))
                );
                println!(
                    "    {}",
                    theme.dim("执行 `agy-route-cli cli clean-legacy-profile` 可备份并清理")
                );
            }
            Ok(0)
        }
        "install" => {
            if rest.iter().any(|a| a == "--override-agy") {
                settings.cli_override_agy = true;
                store.save_settings(&settings)?;
            } else if rest.iter().any(|a| a == "--coexist") {
                settings.cli_override_agy = false;
                store.save_settings(&settings)?;
            }
            let accs = store.list_accounts()?;
            let st = install_cli_shims(store.data_dir(), &accs, settings.cli_override_agy)?;
            println!(
                "[agy-route] 已安装终端启动器 ({})：{}",
                st.shims_dir,
                st.generated_commands.join(", ")
            );
            println!("提示：新开终端窗口后即可在任意文件夹直接输入 agyr。");
            Ok(0)
        }
        "uninstall" => {
            let _ = uninstall_cli_shims(store.data_dir())?;
            println!("[agy-route] 已卸载 agyr 终端启动器并清理用户 PATH");
            Ok(0)
        }
        "alias" => {
            if rest.len() < 3 {
                bail!("用法: agy-route-cli cli alias <序号|邮箱> <短别名|none>");
            }
            let acc = resolve_account_query(&store, &rest[1])?;
            let raw = if rest[2].eq_ignore_ascii_case("none") || rest[2] == "-" {
                ""
            } else {
                rest[2].as_str()
            };
            let saved = store.update_account_cli_alias(&acc.id, raw)?;
            let accs = store.list_accounts()?;
            sync_cli_shims_if_installed(store.data_dir(), &accs, settings.cli_override_agy);
            if saved.is_empty() {
                println!("[agy-route] 已清除 {} 的终端短别名", acc.email);
            } else {
                println!(
                    "[agy-route] 已为 {} 设置短别名 `{saved}`（终端命令：agyr-{saved}{}）",
                    acc.email,
                    if settings.cli_override_agy {
                        format!(" / agy-{saved}")
                    } else {
                        String::new()
                    }
                );
            }
            Ok(0)
        }
        "clean-legacy-profile" => {
            let msg = clean_legacy_ps_profile_agy_wrapper()?;
            println!("[agy-route] {msg}");
            Ok(0)
        }
        other => bail!(
            "未知 cli 子命令: {other}（支持 status / install [--override-agy|--coexist] / uninstall / alias / clean-legacy-profile）"
        ),
    }
}

fn cmd_mcp_config(rest: &[String]) -> Result<i32> {
    let sub = rest.first().map(String::as_str).unwrap_or("status");
    match sub {
        "status" => {
            let json_mode = has_flag(rest, "--json");
            let st = crate::core::mcp_config::inspect_mcp_config_status();
            if json_mode {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "cli_path": st.cli_path,
                        "antigravity": { "installed": st.antigravity_installed, "path": st.antigravity_config_path },
                        "claude_code": { "installed": st.claude_installed, "path": st.claude_config_path },
                        "codex": { "installed": st.codex_installed, "path": st.codex_config_path },
                    }))?
                );
                return Ok(0);
            }
            let theme = Theme::stdout();
            theme.print_header("MCP 客户端接入状态", None);
            theme.print_kv("MCP CLI", 14, &theme.dim(&st.cli_path));
            let fmt_client = |ok: bool, path: &str| {
                format!(
                    "{}  {}",
                    if ok {
                        theme.ok_badge("已配置")
                    } else {
                        theme.dim_badge("未配置")
                    },
                    theme.dim(path)
                )
            };
            theme.print_kv("Antigravity", 14, &fmt_client(st.antigravity_installed, &st.antigravity_config_path));
            theme.print_kv("Claude Code", 14, &fmt_client(st.claude_installed, &st.claude_config_path));
            theme.print_kv("Codex CLI", 14, &fmt_client(st.codex_installed, &st.codex_config_path));
            theme.print_section("标准 JSON 配置片段");
            println!("{}", theme.dim(&st.snippet_json));
            theme.print_section("Codex TOML 配置片段");
            println!("{}", theme.dim(&st.codex_toml_snippet));
            Ok(0)
        }
        "install" => {
            let target = rest.get(1).map(String::as_str).unwrap_or("antigravity");
            let msg = crate::core::mcp_config::install_mcp_to_client(target)?;
            println!("[agy-route] {msg}");
            Ok(0)
        }
        "uninstall" => {
            let target = rest.get(1).map(String::as_str).unwrap_or("antigravity");
            let msg = crate::core::mcp_config::uninstall_mcp_from_client(target)?;
            println!("[agy-route] {msg}");
            Ok(0)
        }
        other => bail!(
            "未知 mcp-config 子命令: {other}（支持 status / install <antigravity|claude|codex> / uninstall <antigravity|claude|codex>）"
        ),
    }
}

async fn cmd_ide(rest: &[String]) -> Result<i32> {
    let sub = rest.first().map(String::as_str).unwrap_or("status");
    let store = Store::open_default()?;
    let settings = store.load_settings()?;

    match sub {
        "doctor" => {
            let json_mode = has_flag(rest, "--json");
            let detected = detect_antigravity(SwitchTarget::Classic, &settings);
            let runtime = inspect_ide_runtime(SwitchTarget::Classic, settings.ide_router_port);
            let local_hops = detect_local_proxy_candidates().await;
            let camoufox = detect_camoufox(&settings, store.data_dir());
            let auto_st = autostart_status();
            let desktop_lnk = ide_shortcut_path().ok();
            let start_menu_lnk = ide_start_menu_shortcut_path();

            if json_mode {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "antigravity": {
                            "path": detected.path.as_ref().map(|p| p.display().to_string()),
                            "version": detected.version,
                            "source": detected.source,
                            "candidates": detected.candidates.len(),
                        },
                        "runtime": {
                            "running": runtime.running,
                            "managed": runtime.managed,
                            "cdp_ready": runtime.cdp_ready,
                            "pids": runtime.running_pids,
                        },
                        "shortcut": {
                            "desktop": desktop_lnk.as_ref().map(|p| p.exists()).unwrap_or(false),
                            "start_menu": start_menu_lnk.as_ref().map(|p| p.exists()).unwrap_or(false),
                        },
                        "autostart": {
                            "enabled": auto_st.enabled,
                            "path_matches": auto_st.path_matches,
                        },
                        "camoufox": {
                            "available": camoufox.available,
                            "version": camoufox.version,
                            "executable": camoufox.executable,
                        },
                        "default_local_hop": settings.default_local_hop,
                        "local_proxy_candidates": local_hops.iter().map(|h| serde_json::json!({
                            "addr": h.addr,
                            "label": h.label,
                            "latency_ms": h.latency_ms,
                        })).collect::<Vec<_>>(),
                    }))?
                );
                return Ok(0);
            }

            let theme = Theme::stdout();
            theme.print_header("环境体检 (Doctor)", None);

            match &detected.path {
                Some(p) => {
                    println!(
                        "  {}",
                        theme.ok_line(&format!(
                            "Antigravity 客户端  {} {}",
                            p.display(),
                            theme.dim(&format!(
                                "(v{} · {})",
                                detected.version.as_deref().unwrap_or("未知"),
                                detected.source.as_deref().unwrap_or("-")
                            ))
                        ))
                    );
                }
                None => {
                    println!(
                        "  {}",
                        theme.err_line("Antigravity 客户端  未找到，请确认已安装或在设置中指定路径")
                    );
                }
            }
            if detected.candidates.len() > 1 {
                for (i, c) in detected.candidates.iter().enumerate() {
                    println!(
                        "      {}",
                        theme.dim(&format!(
                            "候选 {}. {} (v{} · {})",
                            i + 1,
                            c.path.display(),
                            c.version.as_deref().unwrap_or("未知"),
                            c.source
                        ))
                    );
                }
            }

            let runtime_summary = format!(
                "运行托管状态  运行 {} · 免TUN托管 {} · CDP {} {}",
                if runtime.running {
                    theme.green("是")
                } else {
                    theme.dim("否")
                },
                if runtime.managed {
                    theme.green("是")
                } else if runtime.running {
                    theme.yellow("否")
                } else {
                    theme.dim("-")
                },
                if runtime.cdp_ready {
                    theme.green("就绪")
                } else {
                    theme.dim("未连")
                },
                if runtime.running_pids.is_empty() {
                    String::new()
                } else {
                    theme.dim(&format!("(PIDs {:?})", runtime.running_pids))
                }
            );
            if runtime.running && !runtime.managed {
                println!("  {}", theme.warn_line(&runtime_summary));
                println!(
                    "      {}",
                    theme.yellow(&format!(
                        "建议执行 `agy-route-cli ide takeover` 经 :{} 一键托管重启",
                        settings.ide_router_port
                    ))
                );
            } else {
                println!("  {}", theme.ok_line(&runtime_summary));
            }

            let desk_ok = desktop_lnk.as_ref().map(|p| p.exists()).unwrap_or(false);
            let sm_ok = start_menu_lnk.as_ref().map(|p| p.exists()).unwrap_or(false);
            let secondary_sc_label = if cfg!(target_os = "macos") {
                "~/Applications"
            } else {
                "开始菜单"
            };
            let sc_line = format!(
                "免 TUN 启动器  桌面 {} · {secondary_sc_label} {}",
                if desk_ok {
                    theme.green("已安装")
                } else {
                    theme.dim("未安装")
                },
                if sm_ok {
                    theme.green("已安装")
                } else {
                    theme.dim("未安装")
                }
            );
            println!(
                "  {}",
                if desk_ok || sm_ok {
                    theme.ok_line(&sc_line)
                } else {
                    theme.info_line(&sc_line)
                }
            );

            let auto_label = if cfg!(target_os = "macos") {
                "macOS 登录自启"
            } else {
                "Windows 开机自启"
            };
            let auto_line = format!(
                "{auto_label}  {} {}",
                if auto_st.enabled {
                    theme.green("已开启")
                } else {
                    theme.dim("未开启")
                },
                if auto_st.enabled && !auto_st.path_matches {
                    theme.yellow("(路径不匹配，建议重新开启)")
                } else {
                    String::new()
                }
            );
            println!(
                "  {}",
                if auto_st.enabled && auto_st.path_matches {
                    theme.ok_line(&auto_line)
                } else if auto_st.enabled {
                    theme.warn_line(&auto_line)
                } else {
                    theme.info_line(&auto_line)
                }
            );

            let cf_line = if camoufox.available {
                format!(
                    "隔离浏览器 Camoufox  {} {}",
                    theme.green("就绪"),
                    theme.dim(&format!(
                        "(v{} · {})",
                        camoufox.version.as_deref().unwrap_or("未知"),
                        camoufox.executable.as_deref().unwrap_or("-")
                    ))
                )
            } else {
                format!("隔离浏览器 Camoufox  {}", theme.dim("未安装"))
            };
            println!(
                "  {}",
                if camoufox.available {
                    theme.ok_line(&cf_line)
                } else {
                    theme.info_line(&cf_line)
                }
            );

            let hop_label = if settings.default_local_hop.trim().is_empty() {
                theme.dim("直连远端代理（未配置前置 hop）")
            } else {
                theme.cyan(&settings.default_local_hop)
            };
            println!("  {}", theme.info_line(&format!("前置跳板配置  {hop_label}")));

            if local_hops.is_empty() {
                println!(
                    "  {}",
                    theme.info_line(&format!("本机代理端口探测  {}", theme.dim("未发现常见端口（直连模式正常）")))
                );
            } else {
                println!(
                    "  {}",
                    theme.ok_line(&format!("本机代理端口探测  发现 {} 个可用本地端口:", local_hops.len()))
                );
                for h in local_hops {
                    println!(
                        "      {}  {} {}",
                        theme.cyan(&h.addr),
                        h.label,
                        theme.dim(&format!("({}ms)", h.latency_ms))
                    );
                }
            }
            Ok(0)
        }
        "overlay" => {
            let act = rest.get(1).map(String::as_str).unwrap_or("inject");
            match act {
                "dispose" | "off" | "remove" => {
                    dispose_page_overlay_surfaces().await?;
                    println!("[agy-route] 已从运行中的 Antigravity 页面卸载原生增强前端");
                    Ok(0)
                }
                _ => {
                    let status = probe_and_inject_once_cli(&store).await?;
                    let healthy = status["healthy"].as_bool().unwrap_or(false);
                    let mounted = status["mounted"].as_u64().unwrap_or(0);
                    let ver = status["version"].as_str().unwrap_or("-");
                    let hash = status["bundleHash"].as_str().unwrap_or("-");
                    let err = status["error"].as_str().unwrap_or("");
                    if healthy {
                        println!(
                            "[agy-route] 纯 Rust 完整原版前端已注入 Antigravity（零 Node.js · v{ver} · hash {hash} · healthy=true · mounted={mounted}）"
                        );
                        Ok(0)
                    } else {
                        bail!(
                            "注入原版前端后未报告健康状态 (version={ver}, mounted={mounted}, error={err})"
                        )
                    }
                }
            }
        }
        "takeover" => {
            ensure_daemon_running(settings.control_port)?;
            let (status, body) =
                daemon_http_request(settings.control_port, "POST", "/api/ide/takeover", None, 25)?;
            let v: serde_json::Value =
                serde_json::from_str(&body).unwrap_or_else(|_| serde_json::json!({}));
            if status == 200 && v["ok"].as_bool() == Some(true) {
                println!(
                    "[agy-route] {}",
                    v["message"].as_str().unwrap_or("已托管重启 Antigravity")
                );
                Ok(0)
            } else {
                bail!(
                    "{}",
                    v["error"].as_str().unwrap_or("一键托管重启 Antigravity 失败")
                )
            }
        }
        "status" => {
            let json_mode = has_flag(rest, "--json");
            let theme = Theme::stdout();
            if is_port_listening(settings.control_port) {
                let (_, body) =
                    daemon_http_request(settings.control_port, "GET", "/api/ide/status", None, 5)?;
                let v: serde_json::Value = serde_json::from_str(&body)?;
                if json_mode {
                    println!("{}", serde_json::to_string_pretty(&v)?);
                    return Ok(0);
                }
                let r = &v["ide_router"];
                let a = &v["auto_switch"];
                let port = r["port"].as_u64().unwrap_or(settings.ide_router_port as u64);
                let listening = r["listening"].as_bool().unwrap_or(false);
                let ide_running = v["ide_running"].as_bool().unwrap_or(false);
                let shortcut_ok = v["shortcut_installed"].as_bool().unwrap_or(false);

                theme.print_header("Antigravity 免 TUN 动态路由状态", Some(&format!("control :{}", settings.control_port)));

                theme.print_section("守护与路由");
                theme.print_kv(
                    "后台守护",
                    14,
                    &format!(
                        "{}  ·  Antigravity {}  ·  快捷方式 {}",
                        theme.ok_badge("在线"),
                        if ide_running {
                            theme.green("运行中")
                        } else {
                            theme.dim("未启动")
                        },
                        if shortcut_ok {
                            theme.green("已安装")
                        } else {
                            theme.dim("未安装")
                        }
                    ),
                );
                theme.print_kv(
                    "动态路由口",
                    14,
                    &format!(
                        "{}  {}  ·  HTTP/1.1 {}",
                        theme.cyan(&format!("127.0.0.1:{port}")),
                        if listening {
                            theme.ok_badge("监听中")
                        } else {
                            theme.err_badge("未监听")
                        },
                        if v["ide_force_http1"].as_bool().unwrap_or(true) {
                            theme.green("强制开启")
                        } else {
                            theme.dim("关闭")
                        }
                    ),
                );
                let route_email = r["account_email"].as_str().unwrap_or("未绑定 (Fail-Closed)");
                let route_proxy = r["proxy_name"].as_str().unwrap_or("-");
                let route_ip = r["egress_ip"].as_str().unwrap_or("-");
                let gen_num = r["generation"].as_u64().unwrap_or(0);
                theme.print_kv(
                    "当前路由目标",
                    14,
                    &format!(
                        "{} {} {} {}",
                        theme.bold(route_email),
                        theme.dim("→"),
                        theme.green(route_proxy),
                        theme.dim(&format!("({route_ip} · 代际 #{gen_num})"))
                    ),
                );

                theme.print_section("流量与最近命中");
                let active_c = r["active_conns"].as_u64().unwrap_or(0);
                let total_c = r["total_conns"].as_u64().unwrap_or(0);
                let failed_c = r["failed_conns"].as_u64().unwrap_or(0);
                let tx_b = r["bytes_tx"].as_u64().unwrap_or(0);
                let rx_b = r["bytes_rx"].as_u64().unwrap_or(0);
                theme.print_kv(
                    "连接统计",
                    14,
                    &format!(
                        "活跃 {}  ·  累计 {}  ·  失败 {}  ·  ↑ {} / ↓ {}",
                        theme.cyan(&active_c.to_string()),
                        total_c,
                        if failed_c > 0 {
                            theme.red(&failed_c.to_string())
                        } else {
                            theme.dim("0")
                        },
                        format_bytes(tx_b),
                        format_bytes(rx_b)
                    ),
                );
                if let Some(err) = r["last_error"].as_str() {
                    theme.print_kv("最近错误", 14, &theme.red(err));
                }
                if let Some(hosts) = r["recent_hosts"].as_array() {
                    if !hosts.is_empty() {
                        for h in hosts.iter().take(8) {
                            let proto = h["proto"].as_str().unwrap_or("-");
                            let target = h["target"].as_str().unwrap_or("-");
                            let ok = h["ok"].as_bool().unwrap_or(false);
                            println!(
                                "    {} {} {}",
                                theme.dim(&format!("[{proto}]")),
                                target,
                                if ok {
                                    theme.green("OK")
                                } else {
                                    theme.red("FAIL")
                                }
                            );
                        }
                    }
                }

                theme.print_section("自动换号与接力");
                let auto_on = a["enabled"].as_bool().unwrap_or(false);
                let group = a["quota_group"].as_str().unwrap_or("any");
                let cdp_ok = a["cdp_connected"].as_bool().unwrap_or(false);
                let running_turn = a["is_turn_running"].as_bool().unwrap_or(false);
                theme.print_kv(
                    "自动换号",
                    14,
                    &format!(
                        "{} {}  ·  CDP {}  ·  对话 {}",
                        if auto_on {
                            theme.ok_badge("已开启")
                        } else {
                            theme.dim_badge("已关闭")
                        },
                        theme.dim(&format!("(分组: {group})")),
                        if cdp_ok {
                            theme.green("已连")
                        } else {
                            theme.dim("未连")
                        },
                        if running_turn {
                            theme.yellow("执行中")
                        } else {
                            theme.dim("空闲")
                        }
                    ),
                );
                if let Some(next) = v.get("recommended_next").filter(|x| !x.is_null()) {
                    theme.print_kv(
                        "最佳下一接力",
                        14,
                        &format!(
                            "{} {} {} {} {}",
                            theme.bold(next["email"].as_str().unwrap_or("-")),
                            theme.bold_cyan(&format!("[{}]", next["tier"].as_str().unwrap_or("-"))),
                            theme.dim("→"),
                            theme.green(next["proxy_name"].as_str().unwrap_or("-")),
                            theme.dim(&format!("({})", next["reason"].as_str().unwrap_or("-")))
                        ),
                    );
                }
            } else {
                let (active_email, _) = detect_active_system_state(&settings);
                let shortcut_ok = is_ide_shortcut_installed();
                if json_mode {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&serde_json::json!({
                            "daemon_online": false,
                            "active_email": active_email,
                            "ide_router_port": settings.ide_router_port,
                            "shortcut_installed": shortcut_ok,
                        }))?
                    );
                    return Ok(0);
                }
                theme.print_header("Antigravity 免 TUN 动态路由状态", None);
                println!(
                    "  {}",
                    theme.warn_line("后台守护未运行（执行 `agy-route-cli launch-ide` 可自动拉起托盘并免 TUN 启动 Antigravity）")
                );
                theme.print_kv("当前 Keyring", 14, active_email.as_deref().unwrap_or("未登录"));
                theme.print_kv(
                    "动态路由口",
                    14,
                    &theme.cyan(&format!("127.0.0.1:{}", settings.ide_router_port)),
                );
                theme.print_kv(
                    "桌面快捷方式",
                    14,
                    &if shortcut_ok {
                        theme.ok_badge("已安装")
                    } else {
                        theme.dim_badge("未安装")
                    },
                );
            }
            Ok(0)
        }
        "next" => {
            let mut dry_run = false;
            let mut group_override: Option<String> = None;
            let mut idx = 1;
            while idx < rest.len() {
                if rest[idx] == "--dry-run" {
                    dry_run = true;
                } else if rest[idx] == "--group" && idx + 1 < rest.len() {
                    group_override = Some(rest[idx + 1].clone());
                    idx += 1;
                }
                idx += 1;
            }
            if dry_run {
                let accounts = store.list_accounts()?;
                let proxies = store.list_proxies()?;
                let (active_email, _) = detect_active_system_state(&settings);
                let ranked = crate::core::autoswitch::rank_auto_switch_candidates_with_order(
                    &accounts,
                    &proxies,
                    None,
                    active_email.as_deref(),
                    "",
                    "",
                    group_override
                        .as_deref()
                        .unwrap_or(&settings.auto_switch_quota_group),
                    settings.auto_switch_min_pct,
                    settings.auto_switch_trigger_pct,
                    &settings.auto_switch_order,
                    settings.auto_switch_fallback_pool,
                    chrono::Utc::now().timestamp(),
                );
                if ranked.is_empty() {
                    println!("当前无符合条件的接力候选账号。");
                } else {
                    println!("智能接力候选排序 (Top 5):");
                    for (i, c) in ranked.iter().take(5).enumerate() {
                        println!(
                            "  {}. {} [{}] -> {} ({}) | {}",
                            i + 1,
                            c.email,
                            c.tier,
                            c.proxy_name,
                            c.egress_ip.as_deref().unwrap_or("-"),
                            c.reason
                        );
                    }
                }
                return Ok(0);
            }
            ensure_daemon_running(settings.control_port)?;
            let req_body = serde_json::json!({
                "best_next": true,
                "group": group_override,
            })
            .to_string();
            let (status, body) = daemon_http_request(
                settings.control_port,
                "POST",
                "/api/ide/switch",
                Some(&req_body),
                35,
            )?;
            let v: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
            if status == 200 && v["ok"].as_bool() == Some(true) {
                println!(
                    "[agy-route] 已智能接力切换至 {} ({}) | 动态路由 127.0.0.1:{} | 已免 TUN 重启 Antigravity",
                    v["email"].as_str().unwrap_or("-"),
                    v["proxy_name"].as_str().unwrap_or("-"),
                    v["ide_router_port"].as_u64().unwrap_or(settings.ide_router_port as u64)
                );
                Ok(0)
            } else {
                bail!(
                    "{}",
                    v["error"].as_str().unwrap_or("智能接力切号失败")
                )
            }
        }
        "shortcut" => {
            let act = rest.get(1).map(String::as_str).unwrap_or("status");
            match act {
                "install" => {
                    let p = install_ide_shortcut(&settings)?;
                    println!("[agy-route] 已创建桌面免 TUN 直启快捷方式: {}", p.display());
                    Ok(0)
                }
                "remove" => {
                    if remove_ide_shortcut()? {
                        println!("[agy-route] 已移除桌面免 TUN 快捷方式");
                    } else {
                        println!("[agy-route] 桌面快捷方式不存在");
                    }
                    Ok(0)
                }
                "status" => {
                    let p = ide_shortcut_path()?;
                    println!(
                        "桌面免 TUN 快捷方式: {} ({})",
                        p.display(),
                        if p.exists() { "已安装" } else { "未安装" }
                    );
                    Ok(0)
                }
                other => bail!("用法: agy-route ide shortcut <install|remove|status>（未知动作: {other}）"),
            }
        }
        other => bail!("未知 ide 子命令: {other}（支持 status | next | shortcut）"),
    }
}

async fn cmd_use(rest: &[String]) -> Result<i32> {
    let mut query: Option<String> = None;
    let mut target = SwitchTarget::Agy;
    let mut agy_continue = false;
    let mut no_launch = false;
    let mut force = false;
    let mut extra_agy_args: Vec<String> = Vec::new();

    let mut i = 0;
    while i < rest.len() {
        let a = &rest[i];
        if a == "--" {
            extra_agy_args.extend_from_slice(&rest[i + 1..]);
            break;
        } else if a == "-c" || a == "--continue" {
            agy_continue = true;
        } else if a == "--no-launch" {
            no_launch = true;
        } else if a == "--force" {
            force = true;
        } else if a == "--target" && i + 1 < rest.len() {
            target = SwitchTarget::from_str_loose(&rest[i + 1]);
            i += 1;
        } else if !a.starts_with('-') && query.is_none() {
            query = Some(a.clone());
        }
        i += 1;
    }

    let query = query.ok_or_else(|| anyhow::anyhow!("用法: agy-route use <序号|邮箱>"))?;
    let store = Store::open_default()?;
    let settings = store.load_settings()?;

    // 桌面端/IDE 切号优先委托给常驻守护（自动确保 18921 动态路由口在线、原子换出口并免 TUN 重启）
    if matches!(target, SwitchTarget::Classic | SwitchTarget::Ide) && !no_launch {
        ensure_daemon_running(settings.control_port)?;
        let req_body = serde_json::json!({
            "query": query,
            "target": target.as_str(),
            "launch": true,
            "force": force,
        })
        .to_string();
        let (status, body) = daemon_http_request(
            settings.control_port,
            "POST",
            "/api/ide/switch",
            Some(&req_body),
            35,
        )?;
        let v: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
        let target_label = if target == SwitchTarget::Ide {
            "Antigravity IDE"
        } else {
            "Antigravity"
        };
        if status == 200 && v["ok"].as_bool() == Some(true) {
            println!(
                "[agy-route] 已切换 {target_label} -> {} ({}) | 动态路由 http://127.0.0.1:{} | scope_cleared={} | app_storage_synced={}",
                v["email"].as_str().unwrap_or("-"),
                v["proxy_name"].as_str().unwrap_or("-"),
                v["ide_router_port"].as_u64().unwrap_or(settings.ide_router_port as u64),
                v["scope_cleared"].as_bool().unwrap_or(false),
                v["app_storage_synced"].as_bool().unwrap_or(false),
            );
            return Ok(0);
        } else {
            bail!(
                "{}",
                v["error"]
                    .as_str()
                    .unwrap_or("委托守护切换 Antigravity 失败")
            );
        }
    }

    let acc = resolve_account_query(&store, &query)?;
    let proxy = resolve_bound_proxy(&store, &acc)?;

    // 若后台托盘守护或外部 108XX 已监听该端口，则直接复用；否则在本次 CLI 进程生命周期内临时托管该单端口
    let bridge = BridgeManager::new();
    let eff_port = proxy.effective_port();
    let hosted_locally = if is_port_listening(eff_port) {
        false
    } else {
        bridge.ensure_node_running(&proxy).await?;
        true
    };

    // 写凭据与指纹（launch_after_switch=false，因为 CLI 模式下需要直接 inline 执行 agy）
    let outcome = perform_account_switch(
        &store,
        &bridge,
        &acc.id,
        SwitchOptions {
            target,
            launch_after_switch: false,
            agy_continue,
            force_if_agy_running: force,
        },
    )
    .await?;

    println!(
        "[agy-route] 已切换至 {} ({}) | 本地代理 http://127.0.0.1:{}",
        outcome.email, outcome.proxy_name, outcome.local_port
    );
    if let Some(w) = outcome.warning {
        eprintln!("[agy-route] 警告: {w}");
    }
    notify_gui_reload(&store);

    if no_launch {
        if hosted_locally {
            println!("[agy-route] 提示：后台托盘未运行，若需持续保持 127.0.0.1:{} 在线请启动 agy-route 桌面端。", outcome.local_port);
        }
        return Ok(0);
    }

    match target {
        SwitchTarget::Agy => {
            let mut agy_args = Vec::new();
            if agy_continue {
                agy_args.push("--continue".to_string());
            }
            agy_args.extend(extra_agy_args);
            let code = exec_agy_inline(outcome.local_port, &agy_args, &settings)?;
            if hosted_locally {
                bridge.stop_all().await;
            }
            Ok(code)
        }
        SwitchTarget::Classic | SwitchTarget::Ide => {
            let launch_port = outcome.ide_router_port.unwrap_or(settings.ide_router_port);
            let exe = launch_desktop_with_proxy(target, launch_port, &settings)?;
            println!("[agy-route] 已带专属代理启动 {}", exe.display());
            Ok(0)
        }
    }
}

async fn cmd_proxy(rest: &[String]) -> Result<i32> {
    let sub = rest.first().map(String::as_str).unwrap_or("status");
    let store = Store::open_default()?;
    match sub {
        "status" => {
            let json_mode = has_flag(rest, "--json");
            let up_only = has_flag(rest, "--up");
            let proxies = store.list_proxies()?;
            let theme = Theme::stdout();
            let mut up_cnt = 0usize;
            let mut down_cnt = 0usize;
            let mut hk_cnt = 0usize;
            let mut json_rows = Vec::new();
            let mut tbl = Table::new(vec![
                ColumnSpec::left("Name"),
                ColumnSpec::left("Mode"),
                ColumnSpec::right("Port"),
                ColumnSpec::left("Listen"),
                ColumnSpec::left("CC"),
                ColumnSpec::left("Last Egress IP").max_width(39),
                ColumnSpec::left("HK"),
                ColumnSpec::left("Notes").max_width(34),
            ]);

            for p in &proxies {
                let port = p.effective_port();
                let is_up = is_port_listening(port);
                if is_up {
                    up_cnt += 1;
                } else {
                    down_cnt += 1;
                }
                if p.hk_redirected == Some(true) {
                    hk_cnt += 1;
                }
                if up_only && !is_up {
                    continue;
                }
                let mode = if p.bridge_mode == BridgeMode::External {
                    "reuse108"
                } else {
                    "managed"
                };
                if json_mode {
                    json_rows.push(serde_json::json!({
                        "name": p.name,
                        "mode": mode,
                        "port": port,
                        "listening": is_up,
                        "country_code": p.country_code,
                        "last_egress_ip": p.last_egress_ip,
                        "hk_redirected": p.hk_redirected,
                        "notes": p.notes,
                    }));
                    continue;
                }

                let name_cell = if is_up {
                    p.name.clone()
                } else {
                    theme.dim(&p.name)
                };
                let listen_cell = if is_up {
                    theme.ok_badge("UP")
                } else {
                    theme.dim_badge("DOWN")
                };
                let hk_cell = match p.hk_redirected {
                    Some(true) => theme.bold_red("✖ 送中!"),
                    Some(false) => theme.green("✓ 正常"),
                    None => theme.dim("-"),
                };
                let ip_cell = p
                    .last_egress_ip
                    .as_deref()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| theme.dim("-"));
                let notes_cell = if p.notes.trim().is_empty() {
                    String::new()
                } else {
                    theme.dim(&truncate_plain(p.notes.trim(), 34))
                };

                tbl.add_row(vec![
                    name_cell,
                    theme.dim(mode),
                    theme.cyan(&port.to_string()),
                    listen_cell,
                    p.country_code.as_deref().unwrap_or("-").to_string(),
                    ip_cell,
                    hk_cell,
                    notes_cell,
                ]);
            }

            if json_mode {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "summary": {
                            "total": proxies.len(),
                            "up": up_cnt,
                            "down": down_cnt,
                            "hk_redirected": hk_cnt,
                        },
                        "proxies": json_rows,
                    }))?
                );
                return Ok(0);
            }

            theme.print_header("出口代理池状态", None);
            if tbl.is_empty() {
                println!("  {}", theme.dim("没有匹配的代理节点"));
            } else {
                print!("{}", tbl.render(theme));
            }
            println!(
                "{}  {}  {}  {}{}",
                theme.dim(&format!("共 {} 个节点", proxies.len())),
                theme.green(&format!("● 在线 {up_cnt}")),
                theme.dim(&format!("○ 离线 {down_cnt}")),
                if hk_cnt > 0 {
                    theme.red(&format!("✖ 送中 {hk_cnt}"))
                } else {
                    theme.dim("送中 0")
                },
                if !up_only && down_cnt > 0 {
                    theme.dim("   （加 --up 仅看在线节点 · --json 输出 JSON）")
                } else {
                    String::new()
                }
            );
            Ok(0)
        }
        "sync-registry" => {
            let use_ext = rest.iter().any(|a| a == "--external" || a == "--reuse");
            let mode = if use_ext {
                BridgeMode::External
            } else {
                BridgeMode::Managed
            };
            let settings = store.load_settings()?;
            let path = PathBuf::from(&settings.browser_registry_path);
            let (added, updated, warns) =
                import_from_browser_registry(&store, &path, mode, Some(&settings.default_local_hop))?;
            println!(
                "已同步 {}（模式: {}）：新增 {added}，更新 {updated}",
                path.display(),
                mode.label()
            );
            for w in warns {
                println!("  [拦截/禁用] {w}");
            }
            Ok(0)
        }
        "probe" => {
            let key = rest
                .get(1)
                .ok_or_else(|| anyhow::anyhow!("用法: agy-route proxy probe <名称|端口>"))?;
            let proxies = store.list_proxies()?;
            let node = proxies
                .into_iter()
                .find(|p| {
                    p.name.eq_ignore_ascii_case(key)
                        || p.effective_port().to_string() == *key
                        || p.local_port.to_string() == *key
                        || p.id == *key
                })
                .ok_or_else(|| anyhow::anyhow!("未找到出口节点: {key}"))?;
            let bridge = BridgeManager::new();
            let eff_port = node.effective_port();
            let temp_hosted = if !is_port_listening(eff_port) {
                bridge.ensure_node_running(&node).await?;
                true
            } else {
                false
            };
            let res = probe_node_via_bridge(&node).await;
            store.update_proxy_probe(&res)?;
            if temp_hosted {
                bridge.stop_all().await;
            }
            println!("[probe {} :{}] ok={} | {}", node.name, eff_port, res.ok, res.detail);
            Ok(if res.ok { 0 } else { 1 })
        }
        "import" => {
            let path = rest
                .get(1)
                .ok_or_else(|| anyhow::anyhow!("用法: agy-route proxy import <路径>"))?;
            let raw = std::fs::read_to_string(path)?;
            let hop = store.load_settings()?.default_local_hop;
            let (added, skipped, warns) = import_proxies_from_text(&store, &raw, Some(&hop))?;
            println!("导入出口完成：新增 {added}，跳过 {skipped}");
            for w in warns {
                println!("  [注意] {w}");
            }
            Ok(0)
        }
        other => bail!("未知 proxy 子命令: {other}"),
    }
}

fn notify_gui_reload(store: &Store) {
    let port = store
        .load_settings()
        .map(|s| s.control_port)
        .unwrap_or(18920);
    let _ = daemon_http_request(port, "POST", "/api/reload", None, 2);
}

fn cmd_bind(rest: &[String]) -> Result<i32> {
    let acc_q = rest
        .first()
        .ok_or_else(|| anyhow::anyhow!("用法: agy-route bind <序号|邮箱> <出口名|端口|none>"))?;
    let proxy_q = rest
        .get(1)
        .ok_or_else(|| anyhow::anyhow!("用法: agy-route bind <序号|邮箱> <出口名|端口|none>"))?;
    let store = Store::open_default()?;
    let acc = resolve_account_query(&store, acc_q)?;
    if proxy_q.eq_ignore_ascii_case("none") || proxy_q == "-" {
        store.bind_account_proxy(&acc.id, None)?;
        notify_gui_reload(&store);
        println!("已解绑账号 {} 的出口代理", acc.email);
        return Ok(0);
    }
    let proxies = store.list_proxies()?;
    let node = proxies
        .into_iter()
        .find(|p| {
            p.name.eq_ignore_ascii_case(proxy_q)
                || p.effective_port().to_string() == *proxy_q
                || p.local_port.to_string() == *proxy_q
                || p.id == *proxy_q
        })
        .ok_or_else(|| anyhow::anyhow!("未找到出口节点: {proxy_q}"))?;
    store.bind_account_proxy(&acc.id, Some(&node.id))?;
    notify_gui_reload(&store);
    println!(
        "已绑定 {} -> {} (127.0.0.1:{})",
        acc.email,
        node.name,
        node.effective_port()
    );
    Ok(0)
}

async fn cmd_refresh(rest: &[String]) -> Result<i32> {
    let acc_q = rest
        .first()
        .ok_or_else(|| anyhow::anyhow!("用法: agy-route refresh <序号|邮箱>"))?;
    let store = Store::open_default()?;
    let acc = resolve_account_query(&store, acc_q)?;
    let bridge = BridgeManager::new();
    let msg = crate::daemon::refresh_single_quota_inner(&store, &bridge, &acc.id).await?;
    bridge.stop_all().await;
    notify_gui_reload(&store);
    println!("[refresh] {msg}");
    Ok(0)
}

async fn cmd_probe_ban(rest: &[String]) -> Result<i32> {
    let acc_q = rest
        .first()
        .ok_or_else(|| anyhow::anyhow!("用法: agy-route probe-ban <序号|邮箱>"))?;
    let store = Store::open_default()?;
    let acc = resolve_account_query(&store, acc_q)?;
    let bridge = BridgeManager::new();
    let msg = crate::daemon::probe_single_ban_inner(&store, &bridge, &acc.id).await?;
    bridge.stop_all().await;
    notify_gui_reload(&store);
    println!("[probe-ban] {msg}");
    Ok(0)
}

fn cmd_oauth_url() -> Result<i32> {
    let store = Store::open_default()?;
    let port = store.load_settings().map(|s| s.control_port).unwrap_or(18920);
    let redirect_uri = format!("http://127.0.0.1:{port}/oauth-callback");
    let spec = crate::core::oauth::resolve_client(None);
    let scopes = crate::core::oauth::OAUTH_SCOPES.join(" ");
    let auth_url = url::Url::parse_with_params(
        "https://accounts.google.com/o/oauth2/v2/auth",
        &[
            ("client_id", spec.client_id),
            ("redirect_uri", redirect_uri.as_str()),
            ("response_type", "code"),
            ("scope", scopes.as_str()),
            ("access_type", "offline"),
            ("prompt", "consent"),
            ("include_granted_scopes", "true"),
            ("state", "agy-route"),
        ],
    )?;
    println!("{auth_url}");
    Ok(0)
}

async fn cmd_oauth_exchange(rest: &[String]) -> Result<i32> {
    let proxy_q = rest
        .first()
        .ok_or_else(|| anyhow::anyhow!("用法: agy-route oauth-exchange <出口名|端口> <回调URL或code>"))?;
    let raw_code_or_url = rest
        .get(1)
        .ok_or_else(|| anyhow::anyhow!("用法: agy-route oauth-exchange <出口名|端口> <回调URL或code>"))?;

    let store = Store::open_default()?;
    let ctrl_port = store.load_settings().map(|s| s.control_port).unwrap_or(18920);
    let default_redirect = format!("http://127.0.0.1:{ctrl_port}/oauth-callback");

    let (code, redirect_uri) = if raw_code_or_url.starts_with("http://") || raw_code_or_url.starts_with("https://") {
        let parsed = url::Url::parse(raw_code_or_url)?;
        let c = parsed
            .query_pairs()
            .find(|(k, _)| k == "code")
            .map(|(_, v)| v.to_string())
            .ok_or_else(|| anyhow::anyhow!("回调 URL 中未包含 code 参数"))?;
        let base = format!(
            "{}://{}:{}{}",
            parsed.scheme(),
            parsed.host_str().unwrap_or("127.0.0.1"),
            parsed.port().unwrap_or(ctrl_port),
            parsed.path()
        );
        (c, base)
    } else {
        (raw_code_or_url.trim().to_string(), default_redirect)
    };

    let proxies = store.list_proxies()?;
    let proxy = proxies
        .into_iter()
        .find(|p| {
            p.name.eq_ignore_ascii_case(proxy_q)
                || p.effective_port().to_string() == *proxy_q
                || p.local_port.to_string() == *proxy_q
                || p.id == *proxy_q
        })
        .ok_or_else(|| anyhow::anyhow!("未找到出口节点: {proxy_q}"))?;

    let bridge = BridgeManager::new();
    let eff_port = proxy.effective_port();
    let temp_hosted = if !is_port_listening(eff_port) {
        bridge.ensure_node_running(&proxy).await?;
        true
    } else {
        false
    };

    let token = crate::core::oauth::exchange_code_via_bridge(&code, &redirect_uri, None, eff_port).await?;
    let userinfo = crate::core::oauth::fetch_userinfo_via_bridge(&token.access_token, eff_port).await?;
    let now = chrono::Utc::now().timestamp();

    let acc_id = if let Some(mut existing) = store.find_account_by_email(&userinfo.email)? {
        existing.token = token;
        existing.name = userinfo.display_name().or(existing.name);
        existing.bound_proxy_id = Some(proxy.id.clone());
        existing.disabled = false;
        existing.disabled_reason = None;
        let id = existing.id.clone();
        store.upsert_account(&existing)?;
        store.bind_account_proxy(&id, Some(&proxy.id))?;
        id
    } else {
        let id = uuid::Uuid::new_v4().to_string();
        let rec = crate::core::models::AccountRecord {
            id: id.clone(),
            email: userinfo.email.clone(),
            name: userinfo.display_name(),
            token,
            bound_proxy_id: Some(proxy.id.clone()),
            browser_profile_dir: None,
            device_profile: crate::core::models::DeviceProfile::generate(),
            quota: None,
            disabled: false,
            disabled_reason: None,
            created_at: now,
            last_used_at: None,
            notes: String::new(),
            cli_alias: String::new(),
            starred: false,
        };
        store.upsert_account(&rec)?;
        store.bind_account_proxy(&id, Some(&proxy.id))?;
        id
    };

    let quota_msg = crate::daemon::refresh_single_quota_inner(&store, &bridge, &acc_id)
        .await
        .unwrap_or_else(|e| format!("配额拉取待重试: {e}"));
    if temp_hosted {
        bridge.stop_all().await;
    }
    notify_gui_reload(&store);
    println!(
        "[oauth-ok] {} -> {} (127.0.0.1:{eff_port}) | {quota_msg}",
        userinfo.email, proxy.name
    );
    Ok(0)
}

async fn cmd_add_rt(args: &[String]) -> Result<i32> {
    let proxy_query = args
        .first()
        .ok_or_else(|| anyhow!("用法: agy-route add-rt <代理名|端口> <refresh_token>"))?;
    let raw_rt = args
        .get(1)
        .ok_or_else(|| anyhow!("用法: agy-route add-rt <代理名|端口> <refresh_token>"))?;

    let store = Store::open_default()?;
    let proxies = store.list_proxies()?;
    let q_lower = proxy_query.trim().to_ascii_lowercase();
    let q_port = proxy_query.trim().trim_start_matches(':').parse::<u16>().ok();
    let proxy = proxies
        .into_iter()
        .find(|p| {
            p.id == proxy_query.trim()
                || p.name.to_ascii_lowercase() == q_lower
                || q_port == Some(p.local_port)
                || q_port == Some(p.effective_port())
        })
        .ok_or_else(|| anyhow!("未找到匹配的出口代理: {proxy_query}"))?;

    let eff_port = proxy.effective_port();
    let already_up = crate::bridge::check_local_port_open("127.0.0.1", eff_port, 150)
        .await
        .is_some();
    let bridge = BridgeManager::new();
    let summary = crate::daemon::import_refresh_token_via_proxy_inner(
        &store, &bridge, &proxy.id, raw_rt, None,
    )
    .await?;
    if !already_up {
        bridge.stop_all().await;
    }
    notify_gui_reload(&store);
    println!("[add-rt-ok] {summary}");
    Ok(0)
}

fn cmd_import(rest: &[String]) -> Result<i32> {
    let p = rest.first().ok_or_else(|| {
        anyhow::anyhow!("用法: agy-route import <JSON文件|文本文件|账号目录|--cockpit|--antigravity-tools>")
    })?;
    let target_path = if p == "--cockpit" || p.eq_ignore_ascii_case("cockpit") {
        detect_cockpit_tools_accounts_dir()
    } else if p == "--antigravity-tools"
        || p == "--ag-tools"
        || p.eq_ignore_ascii_case("antigravity-tools")
    {
        detect_antigravity_tools_accounts_dir()
    } else {
        PathBuf::from(p)
    };
    let store = Store::open_default()?;
    let report = parse_accounts_from_path_report(&target_path)?;
    ensure_non_empty_import(&report)?;
    let (added, updated) = commit_imported_accounts(&store, report.accounts.clone())?;
    notify_gui_reload(&store);
    println!("{}", format_import_summary(added, updated, &report));
    Ok(0)
}

fn cmd_capture() -> Result<i32> {
    let store = Store::open_default()?;
    let item = capture_current_keyring_account()?;
    let email = item.email.clone();
    let (added, updated) = commit_imported_accounts(&store, vec![item])?;
    notify_gui_reload(&store);
    println!("已捕获当前系统 Keyring 账号 {email}（新增 {added}，更新 {updated}）");
    Ok(0)
}

fn cmd_autostart(args: &[String]) -> Result<i32> {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("status");
    match sub {
        "on" | "enable" | "install" => {
            let st = crate::core::autostart::set_autostart(true)?;
            println!(
                "已开启开机自启（静默驻留托盘）: {}",
                st.command.unwrap_or(st.expected_command)
            );
            Ok(0)
        }
        "off" | "disable" | "remove" => {
            let _ = crate::core::autostart::set_autostart(false)?;
            println!("已关闭 Windows 开机自启");
            Ok(0)
        }
        "status" => {
            let st = crate::core::autostart::autostart_status();
            if st.enabled {
                println!(
                    "开机自启: 已开启 | 命令: {} | 路径匹配: {}",
                    st.command.as_deref().unwrap_or("-"),
                    if st.path_matches { "是" } else { "否（建议重新执行 autostart on 更新路径）" }
                );
            } else {
                println!("开机自启: 未开启（可执行 agy-route-cli autostart on 开启）");
            }
            Ok(0)
        }
        other => bail!("用法: agy-route autostart <on|off|status>（未知动作: {other}）"),
    }
}

fn cmd_restore_baseline() -> Result<i32> {
    let store = Store::open_default()?;
    let restored = restore_baseline(&store)?;
    if restored.is_empty() {
        println!("未发现可恢复的基线备份");
    } else {
        println!("已恢复基线项目：{}", restored.join("、"));
    }
    Ok(0)
}

async fn cmd_browser(args: &[String]) -> Result<i32> {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("status");
    let store = Store::open_default()?;
    let settings = store.load_settings()?;

    match sub {
        "status" => {
            let json_mode = has_flag(args, "--json");
            let st = detect_camoufox(&settings, store.data_dir());
            let accounts = store.list_accounts()?;
            let bound_cnt = accounts
                .iter()
                .filter(|a| {
                    a.browser_profile_dir
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(|p| std::path::Path::new(p).is_dir())
                        .unwrap_or(false)
                })
                .count();
            let running_cnt = list_running_browser_profiles().len();
            if json_mode {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "available": st.available,
                        "executable": st.executable,
                        "version": st.version,
                        "profiles_dir": st.profiles_dir,
                        "bound_accounts": bound_cnt,
                        "total_accounts": accounts.len(),
                        "running_windows": running_cnt,
                    }))?
                );
                return Ok(0);
            }
            let theme = Theme::stdout();
            theme.print_header("隔离浏览器 (Camoufox)", None);
            theme.print_kv(
                "内核状态",
                14,
                &if st.available {
                    format!(
                        "{} {}",
                        theme.ok_badge("已就绪"),
                        theme.dim(&format!("(v{})", st.version.as_deref().unwrap_or("未知")))
                    )
                } else {
                    theme.warn_badge("未安装（可执行 `agy-route-cli browser install`）")
                },
            );
            theme.print_kv("可执行文件", 14, &theme.dim(st.executable.as_deref().unwrap_or("-")));
            theme.print_kv("Profile 目录", 14, &theme.dim(&st.profiles_dir));
            theme.print_kv(
                "账号绑定",
                14,
                &format!(
                    "{} / {}  ·  运行中窗口 {}",
                    theme.cyan(&bound_cnt.to_string()),
                    accounts.len(),
                    if running_cnt > 0 {
                        theme.green(&running_cnt.to_string())
                    } else {
                        theme.dim("0")
                    }
                ),
            );
            Ok(0)
        }
        "install" => {
            let hop = settings.default_local_hop.trim();
            let proxy_opt = if hop.is_empty() { None } else { Some(hop) };
            println!(
                "[agy-route] 准备下载官方最新版 Camoufox 内核到 {} (代理: {})",
                store.data_dir().join("camoufox").display(),
                proxy_opt.unwrap_or("直连")
            );
            let mut last_pct: i32 = -1;
            let (exe, ver) =
                install_camoufox_from_github(store.data_dir(), proxy_opt, |p| {
                    if let Some(total) = p.total_bytes.filter(|&t| t > 0) {
                        let pct = ((p.downloaded_bytes as f64 / total as f64) * 100.0).round() as i32;
                        if pct != last_pct && (pct % 5 == 0 || pct == 100) {
                            last_pct = pct;
                            println!(
                                "  [{}] {}% ({:.1} / {:.1} MB)",
                                p.stage,
                                pct,
                                p.downloaded_bytes as f64 / 1_048_576.0,
                                total as f64 / 1_048_576.0
                            );
                        }
                    } else {
                        println!("  [{}]", p.stage);
                    }
                })
                .await?;
            println!(
                "[agy-route] Camoufox 安装成功: {} (版本 {})",
                exe.display(),
                ver.as_deref().unwrap_or("未知")
            );
            Ok(0)
        }
        "sync-profiles" => {
            let reg_path = args
                .get(1)
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(&settings.browser_registry_path));
            let rep = sync_browser_profiles_from_registry(&store, &reg_path)?;
            notify_gui_reload(&store);
            println!(
                "存量 Camoufox Profile 认领完成：新绑定 {} 个，已绑定 {} 个（台账含 {} 个有效 Camoufox）",
                rep.matched_updated, rep.already_bound, rep.total_camoufox_in_registry
            );
            Ok(0)
        }
        "bind" => {
            let query = args
                .get(1)
                .ok_or_else(|| anyhow!("用法: agy-route browser bind <序号|邮箱> <目录|none>"))?;
            let dir_arg = args
                .get(2)
                .ok_or_else(|| anyhow!("用法: agy-route browser bind <序号|邮箱> <目录|none>"))?;
            let acc = resolve_account_query(&store, query)?;
            if dir_arg.eq_ignore_ascii_case("none") || dir_arg.eq_ignore_ascii_case("clear") {
                store.bind_account_browser_profile(&acc.id, None)?;
                notify_gui_reload(&store);
                println!("已解绑 {} 的浏览器 Profile", acc.email);
            } else {
                let p = PathBuf::from(dir_arg);
                if !p.is_dir() {
                    bail!("指定目录不存在: {}", p.display());
                }
                let abs = std::fs::canonicalize(&p).unwrap_or(p);
                let clean = abs
                    .to_string_lossy()
                    .trim_start_matches(r"\\?\")
                    .to_string();
                store.bind_account_browser_profile(&acc.id, Some(&clean))?;
                notify_gui_reload(&store);
                println!("已绑定 {} -> {clean}", acc.email);
            }
            Ok(0)
        }
        "open" | "appeal" => {
            let query = args.get(1).ok_or_else(|| {
                anyhow!("用法: agy-route browser {sub} <序号|邮箱> [url]")
            })?;
            let acc = resolve_account_query(&store, query)?;
            let proxy = resolve_bound_proxy(&store, &acc)?;
            let eff_port = proxy.effective_port();
            let port_alive = crate::bridge::check_local_port_open("127.0.0.1", eff_port, 150)
                .await
                .is_some();
            if !port_alive {
                eprintln!(
                    "[提示] 本地代理端口 127.0.0.1:{eff_port} ({}) 当前未监听，请保持 agy-route 桌面端在后台运行以守护代理出口。",
                    proxy.name
                );
            }
            let target_url = if sub == "appeal" {
                Some(APPEAL_URL)
            } else {
                args.get(2).map(|s| s.as_str())
            };
            let outcome = crate::core::browser::launch_account_browser(
                &store, &settings, &acc, &proxy, eff_port, target_url,
            )?;
            notify_gui_reload(&store);
            let mode_str = if outcome.reused_running {
                "复用运行中窗口"
            } else if outcome.created_profile {
                "新建并启动"
            } else {
                "冷启动"
            };
            println!(
                "[{mode_str}] {} -> 127.0.0.1:{} ({}) | Profile: {}",
                acc.email,
                outcome.local_port,
                proxy.name,
                outcome.profile_dir.display()
            );
            Ok(0)
        }
        "verify" => {
            let query = args
                .get(1)
                .ok_or_else(|| anyhow!("用法: agy-route browser verify <序号|邮箱>"))?;
            let acc = resolve_account_query(&store, query)?;
            let proxy = resolve_bound_proxy(&store, &acc)?;
            let eff_port = proxy.effective_port();
            let port_already_up = crate::bridge::check_local_port_open("127.0.0.1", eff_port, 150)
                .await
                .is_some();
            let bridge = BridgeManager::new();
            let msg = crate::daemon::verify_account_in_browser_inner(&store, &bridge, &acc.id).await?;
            if !port_already_up {
                bridge.stop_all().await;
                eprintln!(
                    "[提示] 已完成验证链接拉取并启动浏览器，但 127.0.0.1:{eff_port} 非后台常驻端口，请打开 agy-route 桌面端守护代理后再在浏览器操作。"
                );
            }
            notify_gui_reload(&store);
            println!("{msg}");
            Ok(0)
        }
        other => bail!(
            "未知 browser 子命令: {other}（支持 status / sync-profiles / open / verify / appeal / bind）"
        ),
    }
}

async fn cmd_acp(args: &[String]) -> Result<i32> {
    let store = Store::open_default()?;
    let settings = store.load_settings()?;
    let mut opts = crate::core::acp_router::AcpRouterOptions::from_settings(&settings);
    if let Ok(env_order) = std::env::var("AGY_ACP_ORDER") {
        let items: Vec<String> = env_order
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        if !items.is_empty() {
            opts.order_override = items;
        }
    }
    if let Ok(env_floor) = std::env::var("AGY_ACP_QUOTA_FLOOR") {
        if let Ok(v) = env_floor.trim().parse::<i32>() {
            opts.quota_floor_override = Some(v.clamp(0, 80));
        }
    }

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--" => {
                opts.extra_agy_args.extend(args[i + 1..].iter().cloned());
                break;
            }
            "--account" | "-a" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| anyhow!("--account 缺少参数（支持 auto | active | 别名 | 邮箱）"))?;
                opts.account_selector = val.clone();
                i += 2;
            }
            "--strategy" | "-s" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| anyhow!("--strategy 缺少参数（支持 sequential | spread）"))?;
                opts.strategy = val.replace('-', "_");
                i += 2;
            }
            "--order" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| anyhow!("--order 缺少参数（逗号分隔的邮箱/别名/ID，如 a@gmail.com,b@gmail.com）"))?;
                opts.order_override = val
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .collect();
                i += 2;
            }
            "--quota-floor" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| anyhow!("--quota-floor 缺少参数（0-80 整数百分比）"))?;
                let pct: i32 = val
                    .trim()
                    .parse()
                    .map_err(|_| anyhow!("--quota-floor 需要 0-80 的整数百分比，收到: {val}"))?;
                opts.quota_floor_override = Some(pct.clamp(0, 80));
                i += 2;
            }
            "--no-failover" => {
                opts.auto_failover = false;
                i += 1;
            }
            "--dangerously-skip-permissions" => {
                opts.dangerously_skip_permissions = true;
                i += 1;
            }
            "--stdio" => {
                i += 1;
            }
            other => {
                opts.extra_agy_args.push(other.to_string());
                i += 1;
            }
        }
    }

    crate::core::acp_router::run_stdio_acp_router(opts).await?;
    Ok(0)
}

async fn cmd_acp_test(args: &[String]) -> Result<i32> {
    let json_mode = has_flag(args, "--json");
    let mut account_query: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        if (args[i] == "--account" || args[i] == "-a") && i + 1 < args.len() {
            account_query = Some(args[i + 1].clone());
            i += 2;
        } else {
            i += 1;
        }
    }

    let store = Store::open_default()?;
    let report =
        crate::core::acp_router::run_acp_self_test(&store, account_query.as_deref()).await;
    if json_mode {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(if report.ok { 0 } else { 1 });
    }

    let theme = Theme::stdout();
    if report.ok {
        let alias = if report.account_alias.is_empty() {
            report.account_email.as_str()
        } else {
            report.account_alias.as_str()
        };
        println!(
            "{}",
            theme.ok_line(&format!(
                "ACP 自检通过 ({}ms) · agy v{} · 账号 {} · 代理 {}:{} · {} 个模型 [{}] · 模式 [{}]",
                report.latency_ms,
                report.agy_version,
                alias,
                report.proxy_name,
                report.proxy_port,
                report.models_count,
                report.sample_models.join(", "),
                report.modes.join(", ")
            ))
        );
        Ok(0)
    } else {
        eprintln!(
            "{}",
            Theme::stderr().err_line(&format!(
                "ACP 自检失败 ({}ms): {}",
                report.latency_ms,
                report.error.as_deref().unwrap_or("未知错误")
            ))
        );
        Ok(1)
    }
}

fn cmd_acp_config(args: &[String]) -> Result<i32> {
    let sub = args.first().map(String::as_str).unwrap_or("status");
    let target = args.get(1).map(String::as_str).unwrap_or("all");
    let json_mode = has_flag(args, "--json");
    let store = Store::open_default()?;
    let settings = store.load_settings()?;

    match sub {
        "status" | "show" => {
            let st = crate::core::acp_config::inspect_acp_config_status(&settings);
            if json_mode {
                println!("{}", serde_json::to_string_pretty(&st)?);
                return Ok(0);
            }
            let theme = Theme::stdout();
            theme.print_section("2ACP 聚合路由接入状态");
            println!("  统一命令: {}", theme.cyan(&st.command_line_preview));
            println!(
                "  T3 Code:   {} ({})",
                if st.t3code_installed {
                    theme.green("已配置")
                } else {
                    theme.dim("未配置")
                },
                st.t3code_config_path
            );
            println!(
                "  Orca:      {} ({})",
                if st.orca_installed {
                    theme.green("已接入")
                } else if st.orca_shim_ready {
                    theme.dim("未安装 (托管已就绪)")
                } else {
                    theme.dim("未配置")
                },
                st.orca_hint_path
            );
            println!(
                "  OpenClaw:  {} ({})",
                if st.acpx_installed {
                    theme.green("已配置")
                } else {
                    theme.dim("未配置")
                },
                st.acpx_config_path
            );
            println!(
                "  Zed:       {} ({})",
                if st.zed_installed {
                    theme.green("已配置")
                } else {
                    theme.dim("未配置")
                },
                st.zed_config_path
            );
            Ok(0)
        }
        "install" => {
            let updated = crate::core::acp_config::install_acp_to_client_with_store(
                target, &store, &settings,
            )?;
            notify_gui_reload(&store);
            for item in updated {
                println!("[agy-route] 已写入 ACP 配置: {item}");
            }
            Ok(0)
        }
        "uninstall" | "remove" => {
            let removed =
                crate::core::acp_config::uninstall_acp_from_client_with_store(target, &store)?;
            notify_gui_reload(&store);
            if removed.is_empty() {
                println!("[agy-route] 目标客户端未发现 agy-route ACP 配置");
            } else {
                for item in removed {
                    println!("[agy-route] 已移除 ACP 配置: {item}");
                }
            }
            Ok(0)
        }
        other => bail!("未知 acp-config 子命令: {other}（支持 status | install | uninstall）"),
    }
}

async fn cmd_gemini_bridge(args: &[String]) -> Result<i32> {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("status");
    let store = Store::open_default()?;
    let settings = store.load_settings()?;

    match sub {
        "status" => {
            let json_mode = has_flag(args, "--json");
            let cfx = detect_camoufox(&settings, store.data_dir());
            let sup = GeminiBridgeSupervisor::new();
            let snap = sup.snapshot(store.data_dir()).await;
            if json_mode {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "camoufox_available": cfx.available,
                        "camoufox_executable": cfx.executable,
                        "camoufox_version": cfx.version,
                        "bridge": snap,
                    }))?
                );
                return Ok(0);
            }
            let theme = Theme::stdout();
            theme.print_header("Gemini Bridge · Camoufox 物理隔离工作台", None);
            theme.print_kv(
                "Camoufox 内核",
                16,
                &if cfx.available {
                    format!(
                        "{} {}",
                        theme.ok_badge("已就绪"),
                        theme.dim(&format!("({})", cfx.executable.as_deref().unwrap_or("-")))
                    )
                } else {
                    theme.warn_badge("未安装（可执行 `agy-route-cli browser install`）")
                },
            );
            theme.print_kv(
                "Bridge 本机服务",
                16,
                &if snap.cli_available {
                    format!(
                        "{} {}",
                        theme.ok_badge("已安装"),
                        theme.dim(&format!("({})", snap.cli_path.as_deref().unwrap_or("-")))
                    )
                } else {
                    theme.warn_badge("未安装（可执行 `agy-route-cli bridge install`）")
                },
            );
            theme.print_kv(
                "Firefox 隔离扩展",
                16,
                &if snap.addon_available && snap.native_manifest_installed {
                    format!(
                        "{} {}",
                        theme.ok_badge("已就绪 + NativeHost 已注册"),
                        theme.dim(&format!("({})", snap.addon_dir.as_deref().unwrap_or("-")))
                    )
                } else {
                    theme.warn_badge("缺失扩展或 NativeHost（可执行 `agy-route-cli bridge install`）")
                },
            );
            theme.print_kv(
                "接入模式",
                16,
                &theme.cyan(settings.gemini_bridge_tunnel_mode.short_label()),
            );
            if settings.gemini_bridge_tunnel_mode.requires_cloudflared() {
                theme.print_kv(
                    "Cloudflared",
                    16,
                    &if snap.cloudflared_available {
                        format!(
                            "{} {}",
                            theme.ok_badge("已就绪"),
                            theme.dim(&format!(
                                "({})",
                                snap.cloudflared_path.as_deref().unwrap_or("-")
                            ))
                        )
                    } else {
                        theme.warn_badge("未安装（可执行 `agy-route-cli bridge install`）")
                    },
                );
            } else {
                theme.print_kv(
                    "反代通道",
                    16,
                    &if settings.gemini_bridge_ssh_tunnel_enabled {
                        if snap.ssh_available {
                            format!(
                                "{} {} ({})",
                                theme.ok_badge("本机 SSH 转发"),
                                if snap.ssh_tunnel_running {
                                    "运行中"
                                } else {
                                    "待启动"
                                },
                                settings.gemini_bridge_ssh_target
                            )
                        } else {
                            theme.warn_badge("未检测到本机 ssh 可执行文件")
                        }
                    } else {
                        theme.ok_badge("外部自管反代（无需 cloudflared）")
                    },
                );
            }
            theme.print_kv(
                "在线隧道状态",
                16,
                &if snap.service_running {
                    let pending_hint = if snap.pending_pairing_waiting_continue > 0 {
                        format!(
                            " · 待网页点 Continue ({})",
                            snap.pending_pairing_waiting_continue
                        )
                    } else if snap.pending_pairing_waiting_approve > 0 {
                        format!(
                            " · 待批准配对码 ({})",
                            snap.pending_pairing_waiting_approve
                        )
                    } else {
                        String::new()
                    };
                    format!(
                        "{} 127.0.0.1:{} · 已配对 {} · 待审批 {}{}",
                        theme.ok_badge("运行中"),
                        snap.active_port.unwrap_or(settings.gemini_bridge_port),
                        snap.paired_connections,
                        snap.pending_approvals,
                        pending_hint
                    )
                } else {
                    theme.dim("未启动（可在 agy-route「Web 桥接」页一键启动或运行 `agy-route-cli bridge tunnel`）")
                },
            );
            if let Some(ref mcp) = snap.mcp_endpoint {
                theme.print_kv("公网 MCP 地址", 16, &theme.cyan(mcp));
            }
            theme.print_section("已登记受控项目目录");
            if snap.workspaces.is_empty() {
                println!("  {}", theme.dim("（暂无已登记目录，运行 `agy-route-cli bridge add-project <路径>` 添加）"));
            } else {
                for item in &snap.workspaces {
                    let badge = if item.is_default {
                        format!(" {}", theme.cyan("[默认]"))
                    } else {
                        String::new()
                    };
                    println!("  • {}{}  {}", theme.bold(&item.id), badge, theme.dim(&item.path));
                }
            }
            println!();
            Ok(0)
        }
        "install" => {
            let hop = settings.default_local_hop.trim();
            let proxy_opt = if hop.is_empty() { None } else { Some(hop) };
            let need_cf = has_flag(args, "--with-cloudflared")
                || settings.gemini_bridge_tunnel_mode.requires_cloudflared();
            let msg = install_or_repair_components(store.data_dir(), proxy_opt, need_cf).await?;
            notify_gui_reload(&store);
            println!("{msg}");
            Ok(0)
        }
        "probe" => {
            let json_mode = has_flag(args, "--json");
            let sup = GeminiBridgeSupervisor::new();
            let snap = sup.snapshot(store.data_dir()).await;
            let hop = settings.default_local_hop.trim();
            let proxy_opt = if hop.is_empty() { None } else { Some(hop) };
            let report =
                probe_bridge_endpoint(&settings, snap.public_origin.as_deref(), proxy_opt).await;
            if json_mode {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                let theme = Theme::stdout();
                theme.print_header("Gemini Bridge 端到端连通性自检", None);
                theme.print_kv(
                    "本机端口",
                    14,
                    &if report.local_port_ok {
                        format!("{} {}", theme.ok_badge("在线"), report.local_detail)
                    } else {
                        format!("{} {}", theme.warn_badge("离线"), report.local_detail)
                    },
                );
                if !report.checked_url.is_empty() {
                    theme.print_kv("探测地址", 14, &theme.cyan(&report.checked_url));
                }
                theme.print_kv(
                    "公网回源",
                    14,
                    &if report.public_ok {
                        format!("{} {}", theme.ok_badge("通过"), report.public_detail)
                    } else {
                        format!("{} {}", theme.warn_badge("异常"), report.public_detail)
                    },
                );
                println!();
            }
            Ok(if report.local_port_ok && report.public_ok {
                0
            } else {
                1
            })
        }
        "approve" => {
            let code = args
                .get(1)
                .ok_or_else(|| anyhow!("用法: agy-route-cli bridge approve <配对码>"))?;
            let msg = approve_pairing_code(store.data_dir(), code).await?;
            notify_gui_reload(&store);
            println!("{msg}");
            Ok(0)
        }
        "add-project" => {
            let mut make_default = false;
            let mut custom_name: Option<String> = None;
            let mut folder_arg: Option<String> = None;
            let mut i = 1usize;
            while i < args.len() {
                match args[i].as_str() {
                    "--default" => make_default = true,
                    "--name" => {
                        i += 1;
                        custom_name = args.get(i).cloned();
                    }
                    other if !other.starts_with('-') && folder_arg.is_none() => {
                        folder_arg = Some(other.to_string());
                    }
                    _ => {}
                }
                i += 1;
            }
            let dir = folder_arg.ok_or_else(|| {
                anyhow!("用法: agy-route-cli bridge add-project <目录> [--name <ID>] [--default]")
            })?;
            let msg = add_bridge_workspace(
                store.data_dir(),
                &PathBuf::from(dir),
                custom_name.as_deref(),
                make_default,
            )
            .await?;
            notify_gui_reload(&store);
            println!("{msg}");
            Ok(0)
        }
        "remove-project" => {
            let pid = args
                .get(1)
                .ok_or_else(|| anyhow!("用法: agy-route-cli bridge remove-project <项目ID>"))?;
            let msg = remove_bridge_workspace(store.data_dir(), pid).await?;
            notify_gui_reload(&store);
            println!("{msg}");
            Ok(0)
        }
        "open" => {
            let query = args
                .get(1)
                .ok_or_else(|| anyhow!("用法: agy-route-cli bridge open <序号|邮箱>"))?;
            let addon_dir = detect_firefox_addon_dir(store.data_dir()).ok_or_else(|| {
                anyhow!("未找到 Gemini Bridge Firefox 扩展（请先运行 `agy-route-cli bridge install`）")
            })?;
            let acc = resolve_account_query(&store, query)?;
            let proxy = resolve_bound_proxy(&store, &acc)?;
            let eff_port = proxy.effective_port();
            let port_alive = crate::bridge::check_local_port_open("127.0.0.1", eff_port, 150)
                .await
                .is_some();
            if !port_alive {
                bail!(
                    "账号 {} 绑定的代理端口 127.0.0.1:{eff_port} ({}) 当前未监听（Fail-Closed）。请先启动 agy-route 守护代理出口后再打开",
                    acc.email,
                    proxy.name
                );
            }
            crate::bridge::probe::preflight_google_api_via_port(
                eff_port,
                crate::bridge::probe::DEFAULT_PREFLIGHT_TIMEOUT_SECS,
            )
            .await
            .map_err(|e| {
                anyhow!(
                    "已拦截打开隔离窗口：出口「{}」(127.0.0.1:{eff_port}) Google TLS 预检失败（{e}）",
                    proxy.name
                )
            })?;
            let outcome = launch_account_browser_with_addons(
                &store,
                &settings,
                &acc,
                &proxy,
                eff_port,
                Some(GEMINI_WEB_APP_URL),
                std::slice::from_ref(&addon_dir),
            )?;
            notify_gui_reload(&store);
            println!(
                "[Gemini Bridge 隔离窗口就绪] {} -> 127.0.0.1:{} ({}) | 扩展已挂载 | Profile: {}",
                acc.email,
                outcome.local_port,
                proxy.name,
                outcome.profile_dir.display()
            );
            Ok(0)
        }
        "tunnel" | "serve" => {
            let sup = GeminiBridgeSupervisor::new();
            let hop = settings.default_local_hop.trim();
            let proxy_opt = if hop.is_empty() { None } else { Some(hop) };
            let msg = sup.start(store.data_dir(), &settings, proxy_opt).await?;
            println!("{msg}");
            println!("按 Ctrl+C / SIGTERM 停止受管服务…");
            wait_for_cli_shutdown_signal().await;
            sup.stop().await;
            println!("已优雅停止 Gemini Bridge 服务。");
            Ok(0)
        }
        "patch" => {
            let count = apply_agy_route_bridge_patches(store.data_dir())?;
            println!("已校验并应用 Gemini Bridge 多隔离窗口与中间态补丁（更新文件数: {count}）。");
            Ok(0)
        }
        "relay" => cmd_bridge_relay(&store, &args[1..]).await,
        other => bail!(
            "未知 bridge 子命令: {other}（支持 status / open / tunnel / serve / probe / approve / add-project / remove-project / install / patch / relay）"
        ),
    }
}

/// 等待前台 CLI 退出信号：同时响应 Ctrl+C (`SIGINT`) 与 Unix `SIGTERM`，确保受管子进程树在退出前完整回收。
async fn wait_for_cli_shutdown_signal() {
    #[cfg(unix)]
    {
        let mut sigterm =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
        let term_fut = async {
            if let Some(ref mut s) = sigterm {
                s.recv().await;
            } else {
                std::future::pending::<()>().await;
            }
        };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term_fut => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

/// `agy-route-cli bridge relay …`：多账号接力持棒（Plan 006）。
async fn cmd_bridge_relay(store: &Store, args: &[String]) -> Result<i32> {
    use crate::core::bridge_relay::{self, RealNativeHost, SwitchReason};
    use crate::core::bridge_relay_ops as ops;
    const USAGE: &str = "用法: agy-route-cli bridge relay [status [--json] | on | off | auto <on|off> | next | none | <序号> | bind <连接尾号> <序号> | redetect | reconcile | read <allow|ask|deny> | cooldown <分钟>]";
    let sub = args.first().map(|s| s.as_str()).unwrap_or("status");
    let runtime = ops::RelayRuntime::default();
    let msg = match sub {
        "status" => {
            let settings = store.load_settings()?;
            let state = store.load_relay_state()?;
            let accounts = store.list_accounts()?;
            let (live, ready, labels) = match bridge_relay::fetch_view(&RealNativeHost).await {
                Ok(v) => {
                    let labels: Vec<(String, String)> = v.connections.clone();
                    (v.cids(), v.service_ready, labels)
                }
                Err(_) => (Default::default(), false, Vec::new()),
            };
            let unmapped: Vec<String> = labels
                .iter()
                .map(|(c, _)| c.clone())
                .filter(|c| state.account_of(c).is_none())
                .collect();
            let now = chrono::Utc::now().timestamp();
            let summary = bridge_relay::build_summary(
                &state,
                settings.gemini_bridge_relay_enabled,
                settings.gemini_bridge_relay_auto_switch,
                &accounts,
                &live,
                &unmapped,
                ready,
                0,
                now,
            );
            if has_flag(args, "--json") {
                let rows: Vec<serde_json::Value> = summary
                    .rows
                    .iter()
                    .map(|r| {
                        serde_json::json!({
                            "index": ops::account_index(&accounts, &r.account_id),
                            "account_id": r.account_id,
                            "tier": accounts.iter().find(|a| a.id == r.account_id).map(|a| a.tier_label()),
                            "connection": format!("Gemini · {}", r.cid_tail),
                            "source": r.source,
                            "holder": r.is_holder,
                        })
                    })
                    .collect();
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "enabled": summary.enabled,
                        "auto_switch": summary.auto_switch,
                        "service_ready": summary.service_ready,
                        "holder_index": summary.holder_account_id.as_deref().and_then(|id| ops::account_index(&accounts, id)),
                        "next_index": summary.next_candidate.as_deref().and_then(|id| ops::account_index(&accounts, id)),
                        "observer_read": settings.gemini_bridge_relay_observer_read,
                        "cooldown_minutes": settings.gemini_bridge_relay_cooldown_minutes,
                        "links": rows,
                        "unmapped": summary.unmapped_tails,
                        "safe_mode_reason": summary.safe_mode_reason,
                        "auto_paused_reason": summary.auto_paused_reason,
                        "last_error": summary.last_error,
                        "last_event": summary.last_event,
                    }))?
                );
                return Ok(0);
            }
            let masked = settings.privacy_mask_accounts;
            let label = |id: &str| -> String {
                match accounts.iter().find(|a| a.id == id) {
                    Some(a) => {
                        let short = if masked {
                            crate::core::privacy::mask_short_label(&a.cli_alias, &a.email)
                        } else {
                            a.short_label()
                        };
                        format!("#{} {} [{}]", ops::account_index(&accounts, id).unwrap_or(0), short, a.tier_label())
                    }
                    None => "已删除账号".into(),
                }
            };
            let theme = Theme::stdout();
            theme.print_header("Web 桥接 · 多账号接力持棒", None);
            theme.print_kv("接力", 12, if summary.enabled { "已开启" } else { "未开启（`bridge relay on` 开启）" });
            theme.print_kv("自动换棒", 12, if summary.auto_switch { "开" } else { "关" });
            theme.print_kv("服务", 12, if summary.service_ready { "在线" } else { "离线" });
            theme.print_kv(
                "当前持棒",
                12,
                &if !summary.enabled {
                    "—（接力未开启，权限由扩展面板策略决定）".into()
                } else {
                    summary.holder_account_id.as_deref().map(label).unwrap_or_else(|| "无（全员只读）".into())
                },
            );
            theme.print_kv(
                "下一位",
                12,
                &summary.next_candidate.as_deref().map(label).unwrap_or_else(|| "无可用候选".into()),
            );
            theme.print_section("连接与账号");
            if summary.rows.is_empty() {
                println!("  {}", theme.dim("（暂无已归属连接）"));
            }
            for r in &summary.rows {
                let role = if !summary.enabled {
                    theme.dim("未启用")
                } else if r.is_holder {
                    theme.ok_badge("持棒")
                } else {
                    theme.dim("只读")
                };
                println!("  • {}  Gemini · {}（{}） {}", label(&r.account_id), r.cid_tail, r.source.label(), role);
            }
            if !summary.unmapped_tails.is_empty() {
                println!("  {} 未归属（按只读处理）：{}", theme.warn_badge("!"), summary.unmapped_tails.join(", "));
            }
            for (k, v) in [
                ("安全态", &summary.safe_mode_reason),
                ("自动暂停", &summary.auto_paused_reason),
                ("最近错误", &summary.last_error),
                ("最近事件", &summary.last_event),
            ] {
                if let Some(t) = v {
                    theme.print_kv(k, 12, t);
                }
            }
            println!();
            return Ok(0);
        }
        "on" => ops::set_enabled(store, &runtime, true).await?,
        "off" => ops::set_enabled(store, &runtime, false).await?,
        "auto" => {
            let on = match args.get(1).map(|s| s.as_str()) {
                Some("on") => true,
                Some("off") => false,
                _ => bail!("{USAGE}"),
            };
            let mut s = store.load_settings()?;
            s.gemini_bridge_relay_auto_switch = on;
            store.save_settings(&s)?;
            if on {
                let mut st = store.load_relay_state()?;
                st.auto_paused_reason = None;
                st.safe_mode_reason = None;
                store.save_relay_state(&st)?;
            }
            format!("接力自动换棒已{}", if on { "开启" } else { "关闭" })
        }
        "next" => ops::hand_to_next(store).await?,
        "none" => ops::set_holder(store, None, SwitchReason::Manual).await?,
        "bind" => {
            let (Some(tail), Some(who)) = (args.get(1), args.get(2)) else {
                bail!("{USAGE}");
            };
            ops::bind_link(store, tail, who).await?
        }
        "redetect" => ops::redetect(store, &runtime).await?,
        "reconcile" => {
            let out = ops::tick(store, &runtime).await;
            if let Some(e) = out.error {
                bail!("{e}");
            }
            match out.notice {
                Some(n) => format!("对账完成：纠正 {} 条策略；{n}", out.writes),
                None => format!("对账完成：纠正 {} 条策略", out.writes),
            }
        }
        "read" => {
            let mode = args.get(1).map(|s| s.as_str()).unwrap_or("");
            if !matches!(mode, "allow" | "ask" | "deny") {
                bail!("{USAGE}");
            }
            let mut s = store.load_settings()?;
            s.gemini_bridge_relay_observer_read = mode.to_string();
            store.save_settings(&s)?;
            format!("非持棒账号 read 模式已设为 {mode}（下一次对账生效）")
        }
        "cooldown" => {
            let mins: u32 = args
                .get(1)
                .and_then(|s| s.parse().ok())
                .filter(|m| *m <= 7 * 24 * 60)
                .ok_or_else(|| anyhow!("{USAGE}（分钟数 0–10080）"))?;
            let mut s = store.load_settings()?;
            s.gemini_bridge_relay_cooldown_minutes = mins;
            store.save_settings(&s)?;
            format!("交棒冷却时长已设为 {mins} 分钟")
        }
        key => {
            let accounts = store.list_accounts()?;
            let acc = ops::resolve_account(&accounts, key).map_err(|_| anyhow!("{USAGE}"))?;
            ops::set_holder(store, Some(acc.id.clone()), SwitchReason::Manual).await?
        }
    };
    notify_gui_reload(store);
    println!("{msg}");
    Ok(0)
}

fn read_bundle_passphrase(flag_value: Option<String>, confirm: bool) -> Result<String> {
    if let Some(p) = flag_value {
        return Ok(p);
    }
    if let Ok(env_p) = std::env::var("AGY_BUNDLE_PASSPHRASE")
        && !env_p.is_empty()
    {
        return Ok(env_p);
    }
    use std::io::Write as _;
    eprint!("请输入同步包加密口令（至少 4 位，或通过环境变量 AGY_BUNDLE_PASSPHRASE 传入）: ");
    let _ = std::io::stderr().flush();
    let mut first = String::new();
    std::io::stdin().read_line(&mut first)?;
    let pass = first.trim_end_matches(&['\r', '\n'][..]).to_string();
    if confirm {
        eprint!("请再次输入口令确认: ");
        let _ = std::io::stderr().flush();
        let mut second = String::new();
        std::io::stdin().read_line(&mut second)?;
        let pass2 = second.trim_end_matches(&['\r', '\n'][..]);
        if pass != pass2 {
            bail!("两次输入的口令不一致");
        }
    }
    Ok(pass)
}

fn cmd_bundle(args: &[String]) -> Result<i32> {
    use crate::core::bundle::{
        BundleExportOptions, BundleImportMode, BundleImportOptions, export_bundle, import_bundle,
        inspect_bundle,
    };

    let sub = args.first().map(String::as_str).unwrap_or("help");
    match sub {
        "export" => {
            let mut out_path: Option<String> = None;
            let mut passphrase: Option<String> = None;
            let mut with_browser_profiles = false;
            let mut json_mode = false;
            let mut i = 1usize;
            while i < args.len() {
                match args[i].as_str() {
                    "--passphrase" | "-p" => {
                        i += 1;
                        passphrase = args.get(i).cloned();
                    }
                    "--with-browser-profiles" | "--with-profiles" => {
                        with_browser_profiles = true;
                    }
                    "--json" => json_mode = true,
                    other if !other.starts_with('-') && out_path.is_none() => {
                        out_path = Some(other.to_string());
                    }
                    other => bail!("未知参数: {other}"),
                }
                i += 1;
            }
            let out_str = out_path.ok_or_else(|| {
                anyhow!("用法: agy-route-cli bundle export <输出文件.agybundle> [--passphrase <口令>] [--with-browser-profiles]")
            })?;
            let pass = read_bundle_passphrase(passphrase, true)?;
            let store = Store::open_default()?;
            let summary = export_bundle(
                &store,
                std::path::Path::new(&out_str),
                &pass,
                &BundleExportOptions {
                    with_browser_profiles,
                    ..Default::default()
                },
            )?;
            if json_mode {
                println!("{}", serde_json::to_string_pretty(&summary)?);
            } else {
                let theme = Theme::stdout();
                println!(
                    "{}",
                    theme.ok_line(&format!(
                        "已导出加密同步包: {} ({}) · 代理 {} 个 · 账号 {} 个 · 浏览器态 {} 份",
                        summary.output_path,
                        crate::cli_style::format_bytes(summary.file_size_bytes),
                        summary.proxy_count,
                        summary.account_count,
                        summary.browser_profile_count
                    ))
                );
            }
            Ok(0)
        }
        "import" => {
            let mut in_path: Option<String> = None;
            let mut passphrase: Option<String> = None;
            let mut mode = BundleImportMode::Merge;
            let mut sync_local_hop = false;
            let mut sync_settings = true;
            let mut json_mode = false;
            let mut i = 1usize;
            while i < args.len() {
                match args[i].as_str() {
                    "--passphrase" | "-p" => {
                        i += 1;
                        passphrase = args.get(i).cloned();
                    }
                    "--merge" => mode = BundleImportMode::Merge,
                    "--replace" => mode = BundleImportMode::Replace,
                    "--sync-hop" => sync_local_hop = true,
                    "--no-settings" => sync_settings = false,
                    "--json" => json_mode = true,
                    other if !other.starts_with('-') && in_path.is_none() => {
                        in_path = Some(other.to_string());
                    }
                    other => bail!("未知参数: {other}"),
                }
                i += 1;
            }
            let in_str = in_path.ok_or_else(|| {
                anyhow!("用法: agy-route-cli bundle import <同步包.agybundle> [--passphrase <口令>] [--merge|--replace] [--sync-hop]")
            })?;
            let pass = read_bundle_passphrase(passphrase, false)?;
            let store = Store::open_default()?;
            let summary = import_bundle(
                &store,
                std::path::Path::new(&in_str),
                &pass,
                &BundleImportOptions {
                    mode: Some(mode),
                    sync_local_hop,
                    sync_settings,
                },
            )?;
            notify_gui_reload(&store);
            if json_mode {
                println!("{}", serde_json::to_string_pretty(&summary)?);
            } else {
                let theme = Theme::stdout();
                println!(
                    "{}",
                    theme.ok_line(&format!(
                        "同步包导入完成 (来源 {} · 模式 {})：代理 +{} / 更新 {} · 账号 +{} / 更新 {} · 浏览器态 {} 份",
                        summary.source_os,
                        summary.mode,
                        summary.proxies_added,
                        summary.proxies_updated,
                        summary.accounts_added,
                        summary.accounts_updated,
                        summary.browser_profiles_restored
                    ))
                );
            }
            Ok(0)
        }
        "inspect" => {
            let json_mode = has_flag(args, "--json");
            let in_str = args
                .iter()
                .skip(1)
                .find(|a| !a.starts_with('-'))
                .ok_or_else(|| {
                    anyhow!("用法: agy-route-cli bundle inspect <同步包.agybundle> [--json]")
                })?;
            let hdr = inspect_bundle(std::path::Path::new(in_str))?;
            if json_mode {
                println!("{}", serde_json::to_string_pretty(&hdr)?);
            } else {
                let theme = Theme::stdout();
                theme.print_header("agy-route 加密同步包检视", None);
                theme.print_kv("格式版本", 14, &hdr.format);
                theme.print_kv(
                    "来源平台",
                    14,
                    &format!("{} / {}", hdr.source_os, hdr.source_arch),
                );
                theme.print_kv("导出时间", 14, &hdr.created_at);
                theme.print_kv("代理节点", 14, &format!("{} 个", hdr.proxy_count));
                theme.print_kv("账号数量", 14, &format!("{} 个", hdr.account_count));
                theme.print_kv(
                    "浏览器登录态",
                    14,
                    &format!("{} 份", hdr.browser_profile_count),
                );
                theme.print_kv(
                    "加密算法",
                    14,
                    &format!("{} ({} 次) + AES-256-GCM", hdr.kdf, hdr.iterations),
                );
                println!();
            }
            Ok(0)
        }
        other => bail!("未知 bundle 子命令: {other}（支持 export / import / inspect）"),
    }
}

async fn cmd_daemon(args: &[String]) -> Result<i32> {
    let sub = args.first().map(String::as_str).unwrap_or("run");

    if sub == "reset-web-key" {
        let mut revoke_devices = false;
        for arg in &args[1..] {
            match arg.as_str() {
                "--revoke-devices" | "--revoke-all" => revoke_devices = true,
                other => bail!("未知 reset-web-key 参数: {other}"),
            }
        }
        let store = Store::open_default()?;
        let (new_key, rec) =
            crate::core::web_ui::reset_web_access_key(store.data_dir(), revoke_devices)?;
        let theme = Theme::stdout();
        theme.print_header(
            "已生成新的 256-bit Web 访问密钥",
            Some(&format!(
                "哈希文件: {} (0600，不落明文)",
                store.data_dir().join(".web_key.json").display()
            )),
        );
        theme.print_kv("访问密钥", 12, &theme.bold(&new_key));
        theme.print_kv("密钥标识", 12, &rec.key_id);
        theme.print_kv(
            "存储算法",
            12,
            &format!("PBKDF2-HMAC-SHA256 ({} 轮加盐哈希)", rec.iterations),
        );
        theme.print_kv(
            "受信任设备",
            12,
            if revoke_devices {
                "已清空全部旧设备，所有浏览器需凭新密钥重新绑定"
            } else {
                "保留现有受信任设备（如需全踢请加 --revoke-devices）"
            },
        );
        println!(
            "  {}",
            theme.warn_badge("请立即复制保存上述密钥：终端仅此一次展示明文，后续不会再次打印。")
        );
        println!();
        return Ok(0);
    }

    if sub == "revoke-web-devices" {
        let store = Store::open_default()?;
        let prev = crate::core::web_ui::load_trusted_devices(store.data_dir()).len();
        crate::core::web_ui::save_trusted_devices(store.data_dir(), &[])?;
        let theme = Theme::stdout();
        theme.print_header("已吊销全部 Web 受信任设备", None);
        theme.print_kv("清理设备数", 12, &format!("{prev} 台"));
        println!(
            "  {}",
            theme.dim(
                "若 daemon 正在运行，请重启 daemon 或在 Web 控制台「设置 → 已信任设备」中实时踢出。"
            )
        );
        println!();
        return Ok(0);
    }

    if sub != "run" && !sub.starts_with('-') {
        bail!("未知 daemon 子命令: {sub}（支持 run / reset-web-key / revoke-web-devices）");
    }

    let mut no_refresh = false;
    let mut no_bridge = false;
    let mut web_bind_raw: Option<String> = None;
    let mut web_key: Option<String> = None;
    let mut web_no_auth = false;

    let mut i = if sub == "run" { 1 } else { 0 };
    while i < args.len() {
        match args[i].as_str() {
            "--no-refresh" => {
                no_refresh = true;
                i += 1;
            }
            "--no-bridge" => {
                no_bridge = true;
                i += 1;
            }
            "--web" => {
                if let Some(next) = args.get(i + 1)
                    && !next.starts_with('-')
                {
                    web_bind_raw = Some(next.clone());
                    i += 2;
                } else {
                    web_bind_raw = Some(format!(
                        "127.0.0.1:{}",
                        crate::core::web_ui::DEFAULT_WEB_UI_PORT
                    ));
                    i += 1;
                }
            }
            "--web-key" | "--web-token" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| anyhow!("{} 缺少访问密钥参数（至少 24 字符）", args[i]))?;
                web_key = Some(val.clone());
                i += 2;
            }
            "--web-no-auth" => {
                web_no_auth = true;
                i += 1;
            }
            other => bail!("未知 daemon 参数: {other}"),
        }
    }

    let store = Store::open_default()?;
    let settings = store.load_settings()?;
    let bridge = BridgeManager::new();

    let mut web_handle: Option<tokio::task::JoinHandle<()>> = None;
    let mut web_started_info: Option<crate::core::web_ui::WebUiStarted> = None;
    if let Some(ref raw_bind) = web_bind_raw {
        let bind_addr = crate::core::web_ui::parse_web_bind_addr(raw_bind)?;
        let explicit_key = web_key.or_else(|| {
            std::env::var("AGY_WEB_KEY")
                .ok()
                .or_else(|| std::env::var("AGY_WEB_TOKEN").ok())
                .filter(|s| !s.trim().is_empty())
        });
        let (started, handle) = crate::core::web_ui::spawn_web_ui_server(
            store.clone(),
            bridge.clone(),
            crate::core::web_ui::WebUiConfig {
                bind_addr,
                explicit_key,
                allow_no_auth_loopback: web_no_auth,
            },
        )
        .await?;
        web_started_info = Some(started);
        web_handle = Some(handle);
    }

    let proxies = store.list_proxies()?;
    let mut ok_cnt = 0usize;
    let mut err_cnt = 0usize;
    if !no_bridge {
        let sync_results = bridge.sync_nodes(&proxies).await;
        for (id, res) in &sync_results {
            match res {
                Ok(_) => ok_cnt += 1,
                Err(e) => {
                    err_cnt += 1;
                    eprintln!("[daemon] 代理桥接 {id} 启动失败: {e}");
                }
            }
        }
    }

    let accounts = store.list_accounts()?;
    let theme = Theme::stdout();
    theme.print_header(
        "agy-route 后台代理守护与 Web 控制台",
        Some(&format!("数据目录: {}", store.data_dir().display())),
    );
    theme.print_kv(
        "代理桥接池",
        14,
        &format!(
            "{} 在线 {} 个 / 失败 {} 个（共 {} 个节点）",
            theme.ok_badge("已同步"),
            ok_cnt,
            err_cnt,
            proxies.len()
        ),
    );
    theme.print_kv("账号池规模", 14, &format!("{} 个账号", accounts.len()));
    theme.print_kv(
        "自动额度巡检",
        14,
        &if no_refresh || !settings.quota_auto_refresh_enabled {
            "已关闭".to_string()
        } else {
            format!(
                "每 {} 分钟静默刷新非封禁号",
                settings.quota_auto_refresh_interval_mins
            )
        },
    );
    if let Some(ref info) = web_started_info {
        let display_host = if info.bind_addr.ip().is_unspecified() {
            format!(
                "http://<本机局域网IP>:{} (本机 http://127.0.0.1:{})",
                info.bind_addr.port(),
                info.bind_addr.port()
            )
        } else {
            format!("http://{}", info.bind_addr)
        };
        theme.print_kv("Web 控制台", 14, &theme.cyan(&display_host));
        if !info.auth_enabled {
            theme.print_kv("登录鉴权", 14, &theme.warn_badge("仅本机 127.0.0.1 免密模式"));
        } else if let Some(ref once_key) = info.generated_key_once {
            theme.print_kv(
                "首次访问密钥",
                14,
                &format!("{} {}", theme.ok_badge("256-bit 已生成"), theme.bold(once_key)),
            );
            println!(
                "  {}",
                theme.warn_badge(
                    "请立即保存上述密钥（仅本次打印，磁盘只存加盐哈希）；在浏览器勾选「记住此设备」即可 30 天免输。"
                )
            );
        } else {
            theme.print_kv(
                "访问密钥",
                14,
                &format!(
                    "{} 标识 {} · 已信任 {} 台设备（如需重置请运行 `daemon reset-web-key`）",
                    theme.ok_badge("256-bit 密钥 + 设备绑定"),
                    info.key_id.as_deref().unwrap_or("-"),
                    info.trusted_device_count
                ),
            );
        }
    }
    println!(
        "  {}",
        theme.dim(
            "提示：守护运行期间可直接并发调用 `agy-route-cli acp` / `agy-route-cli ls`；按 Ctrl+C / SIGTERM 优雅退出。"
        )
    );
    println!();

    let mut sync_tick = tokio::time::interval(std::time::Duration::from_secs(15));
    sync_tick.tick().await;
    let refresh_mins = settings.quota_auto_refresh_interval_mins.max(15);
    let mut quota_tick = tokio::time::interval(std::time::Duration::from_secs(refresh_mins * 60));
    quota_tick.tick().await;

    let mut sigterm =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();

    loop {
        let term_fut = async {
            if let Some(ref mut s) = sigterm {
                s.recv().await;
            } else {
                std::future::pending::<()>().await;
            }
        };

        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                println!("\n[daemon] 收到 Ctrl+C，正在优雅关闭全部代理桥接…");
                break;
            }
            _ = term_fut => {
                println!("\n[daemon] 收到 SIGTERM，正在优雅关闭全部代理桥接…");
                break;
            }
            _ = sync_tick.tick(), if !no_bridge => {
                if let Ok(latest_proxies) = store.list_proxies() {
                    let _ = bridge.sync_nodes(&latest_proxies).await;
                }
            }
            _ = quota_tick.tick(), if !no_refresh => {
                if let Ok(cur_settings) = store.load_settings()
                    && cur_settings.quota_auto_refresh_enabled
                    && let Ok(accs) = store.list_accounts()
                {
                    let mut refreshed = 0usize;
                    for acc in accs {
                        if acc.disabled || acc.bound_proxy_id.is_none() {
                            continue;
                        }
                        if acc.quota.as_ref().is_some_and(|q| q.is_banned()) {
                            continue;
                        }
                        if crate::daemon::refresh_single_quota_inner(&store, &bridge, &acc.id)
                            .await
                            .is_ok()
                        {
                            refreshed += 1;
                        }
                    }
                    if refreshed > 0 {
                        println!("[daemon] 定时静默巡检完成：已更新 {refreshed} 个健康账号额度");
                    }
                }
            }
        }
    }

    if let Some(h) = web_handle {
        h.abort();
    }
    bridge.stop_all().await;
    println!("[daemon] 已释放全部本地代理监听端口，安全退出。");
    Ok(0)
}
