//! 零依赖终端样式与宽字符表格渲染模块。
//!
//! - 自动检测 TTY（`std::io::IsTerminal`），支持 `NO_COLOR` / `CLICOLOR=0` / `CLICOLOR_FORCE=1`。
//! - Windows 下首次输出时自动开启 `ENABLE_VIRTUAL_TERMINAL_PROCESSING`，兼容 PowerShell 5.1 / WT / CMD。
//! - 管道重定向或非 TTY 环境下自动退化为纯文本，绝不污染 `env` / `mcp` / `--json` 机器输出。
//! - 内置 ANSI-aware CJK 东亚宽字符显示宽度计算与截断，保证中英文与 IPv6 混排表格严格齐列。

use std::io::IsTerminal;
use std::sync::Once;

static VT_INIT: Once = Once::new();

pub fn init_terminal_vt() {
    VT_INIT.call_once(|| {
        #[cfg(windows)]
        {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn GetStdHandle(n_std_handle: u32) -> isize;
                fn GetConsoleMode(h_console_handle: isize, lp_mode: *mut u32) -> i32;
                fn SetConsoleMode(h_console_handle: isize, dw_mode: u32) -> i32;
            }
            const STD_OUTPUT_HANDLE: u32 = (-11i32) as u32;
            const STD_ERROR_HANDLE: u32 = (-12i32) as u32;
            const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;

            for std_id in [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
                unsafe {
                    let h = GetStdHandle(std_id);
                    if h != 0 && h != -1 {
                        let mut mode: u32 = 0;
                        if GetConsoleMode(h, &mut mode) != 0 {
                            let _ = SetConsoleMode(h, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
                        }
                    }
                }
            }
        }
    });
}

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub color: bool,
}

impl Theme {
    pub fn stdout() -> Self {
        init_terminal_vt();
        Self {
            color: should_color(std::io::stdout().is_terminal()),
        }
    }

    pub fn stderr() -> Self {
        init_terminal_vt();
        Self {
            color: should_color(std::io::stderr().is_terminal()),
        }
    }

    pub fn plain() -> Self {
        Self { color: false }
    }

    pub fn styled(&self, code: &str, text: &str) -> String {
        if self.color {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }

    pub fn bold(&self, text: &str) -> String {
        self.styled("1", text)
    }

    pub fn dim(&self, text: &str) -> String {
        self.styled("2", text)
    }

    pub fn cyan(&self, text: &str) -> String {
        self.styled("36", text)
    }

    pub fn bold_cyan(&self, text: &str) -> String {
        self.styled("1;36", text)
    }

    pub fn green(&self, text: &str) -> String {
        self.styled("32", text)
    }

    pub fn bold_green(&self, text: &str) -> String {
        self.styled("1;32", text)
    }

    pub fn yellow(&self, text: &str) -> String {
        self.styled("33", text)
    }

    pub fn bold_yellow(&self, text: &str) -> String {
        self.styled("1;33", text)
    }

    pub fn red(&self, text: &str) -> String {
        self.styled("31", text)
    }

    pub fn bold_red(&self, text: &str) -> String {
        self.styled("1;31", text)
    }

    pub fn blue(&self, text: &str) -> String {
        self.styled("34", text)
    }

    pub fn magenta(&self, text: &str) -> String {
        self.styled("35", text)
    }

    /// 顶部标题栏：`◆ agy-route · <title>  <subtitle>` + 细分割线
    pub fn print_header(&self, title: &str, subtitle: Option<&str>) {
        let mark = self.bold_cyan("◆");
        let brand = self.bold("agy-route");
        let sep = self.dim("·");
        let title_str = self.bold(title);
        if let Some(sub) = subtitle.filter(|s| !s.is_empty()) {
            println!("{mark} {brand} {sep} {title_str}  {}", self.dim(sub));
        } else {
            println!("{mark} {brand} {sep} {title_str}");
        }
        println!("{}", self.dim(&"─".repeat(72)));
    }

    /// 区块小标题
    pub fn print_section(&self, title: &str) {
        println!("\n{} {}", self.cyan("▸"), self.bold(title));
    }

    /// 对齐的键值对行（label 按宽字符对齐到 `label_width` 列）
    pub fn print_kv(&self, label: &str, label_width: usize, value: &str) {
        let padded = pad_right_visible(label, label_width);
        println!("  {}  {}", self.dim(&padded), value);
    }

    pub fn ok_badge(&self, text: &str) -> String {
        self.green(&format!("● {text}"))
    }

    pub fn warn_badge(&self, text: &str) -> String {
        self.yellow(&format!("▲ {text}"))
    }

    pub fn err_badge(&self, text: &str) -> String {
        self.red(&format!("✖ {text}"))
    }

    pub fn dim_badge(&self, text: &str) -> String {
        self.dim(&format!("○ {text}"))
    }

    pub fn ok_line(&self, msg: &str) -> String {
        format!("{} {msg}", self.bold_green("✓"))
    }

    pub fn warn_line(&self, msg: &str) -> String {
        format!("{} {msg}", self.bold_yellow("!"))
    }

    pub fn err_line(&self, msg: &str) -> String {
        format!("{} {msg}", self.bold_red("✖"))
    }

    pub fn info_line(&self, msg: &str) -> String {
        format!("{} {msg}", self.bold_cyan("i"))
    }
}

fn should_color(is_tty: bool) -> bool {
    if std::env::var_os("NO_COLOR").is_some() {
        return false;
    }
    if let Ok(v) = std::env::var("CLICOLOR") {
        if v.trim() == "0" {
            return false;
        }
    }
    if let Ok(v) = std::env::var("CLICOLOR_FORCE") {
        if v.trim() != "0" && !v.trim().is_empty() {
            return true;
        }
    }
    if let Ok(v) = std::env::var("FORCE_COLOR") {
        if v.trim() != "0" && !v.trim().is_empty() {
            return true;
        }
    }
    is_tty
}

/// 单个 Unicode 字符在等宽终端中的显示列宽（东亚宽字符占 2 列，组合音标占 0 列）。
pub fn char_display_width(ch: char) -> usize {
    let cp = ch as u32;
    if cp == 0 || cp < 0x20 || (0x7F..=0x9F).contains(&cp) {
        return 0;
    }
    // 常见零宽组合字符
    if (0x0300..=0x036F).contains(&cp)
        || (0x1AB0..=0x1AFF).contains(&cp)
        || (0x200B..=0x200F).contains(&cp)
        || (0xFE00..=0xFE0F).contains(&cp)
    {
        return 0;
    }
    // CJK 统一表意文字、标点、全角字符、假名、谚文、常见 Emoji
    let is_wide = (0x1100..=0x115F).contains(&cp)
        || (0x2E80..=0x303E).contains(&cp)
        || (0x3040..=0x33FF).contains(&cp)
        || (0x3400..=0x4DBF).contains(&cp)
        || (0x4E00..=0x9FFF).contains(&cp)
        || (0xA000..=0xA4CF).contains(&cp)
        || (0xAC00..=0xD7A3).contains(&cp)
        || (0xF900..=0xFAFF).contains(&cp)
        || (0xFE10..=0xFE19).contains(&cp)
        || (0xFE30..=0xFE6F).contains(&cp)
        || (0xFF01..=0xFF60).contains(&cp)
        || (0xFFE0..=0xFFE6).contains(&cp)
        || (0x1F300..=0x1FAFF).contains(&cp)
        || (0x20000..=0x2FFFD).contains(&cp);
    if is_wide { 2 } else { 1 }
}

/// 计算字符串去除 ANSI CSI 序列后的终端可见列宽。
pub fn visible_width(s: &str) -> usize {
    let mut width = 0usize;
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for esc in chars.by_ref() {
                if ('@'..='~').contains(&esc) {
                    break;
                }
            }
            continue;
        }
        width += char_display_width(ch);
    }
    width
}

/// 右侧补齐空格至指定可见列宽（保留内部 ANSI 序列）。
pub fn pad_right_visible(s: &str, target_width: usize) -> String {
    let w = visible_width(s);
    if w >= target_width {
        s.to_string()
    } else {
        format!("{s}{}", " ".repeat(target_width - w))
    }
}

/// 左侧补齐空格至指定可见列宽（保留内部 ANSI 序列）。
pub fn pad_left_visible(s: &str, target_width: usize) -> String {
    let w = visible_width(s);
    if w >= target_width {
        s.to_string()
    } else {
        format!("{}{s}", " ".repeat(target_width - w))
    }
}

/// 按终端可见列宽截断纯文本（超长时末尾追加 `…`）。
pub fn truncate_plain(s: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }
    if visible_width(s) <= max_width {
        return s.to_string();
    }
    if max_width == 1 {
        return "…".to_string();
    }
    let budget = max_width - 1;
    let mut out = String::new();
    let mut used = 0usize;
    for ch in s.chars() {
        let cw = char_display_width(ch);
        if used + cw > budget {
            break;
        }
        out.push(ch);
        used += cw;
    }
    out.push('…');
    out
}

/// 格式化字节数为人类可读单位（B / KB / MB / GB）。
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < MB {
        format!("{:.1} KB", b / KB)
    } else if b < GB {
        format!("{:.2} MB", b / MB)
    } else {
        format!("{:.2} GB", b / GB)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Right,
}

pub struct ColumnSpec {
    pub header: String,
    pub align: Align,
    pub max_width: Option<usize>,
}

impl ColumnSpec {
    pub fn left(header: impl Into<String>) -> Self {
        Self {
            header: header.into(),
            align: Align::Left,
            max_width: None,
        }
    }

    pub fn right(header: impl Into<String>) -> Self {
        Self {
            header: header.into(),
            align: Align::Right,
            max_width: None,
        }
    }

    pub fn max_width(mut self, w: usize) -> Self {
        self.max_width = Some(w);
        self
    }
}

/// 轻量宽字符对齐表格（自动计算列宽，带柔和表头分割线）。
pub struct Table {
    columns: Vec<ColumnSpec>,
    rows: Vec<Vec<String>>,
}

impl Table {
    pub fn new(columns: Vec<ColumnSpec>) -> Self {
        Self {
            columns,
            rows: Vec::new(),
        }
    }

    pub fn add_row(&mut self, row: Vec<String>) {
        self.rows.push(row);
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn render(&self, theme: Theme) -> String {
        let col_count = self.columns.len();
        let mut widths: Vec<usize> = self
            .columns
            .iter()
            .map(|c| visible_width(&c.header))
            .collect();

        for row in &self.rows {
            for (i, cell) in row.iter().take(col_count).enumerate() {
                let w = visible_width(cell);
                if w > widths[i] {
                    widths[i] = w;
                }
            }
        }
        for (i, col) in self.columns.iter().enumerate() {
            if let Some(max_w) = col.max_width {
                if widths[i] > max_w {
                    widths[i] = max_w;
                }
            }
        }

        let mut out = String::new();

        // 表头行
        let mut header_parts = Vec::with_capacity(col_count);
        for (i, col) in self.columns.iter().enumerate() {
            let aligned = match col.align {
                Align::Left => pad_right_visible(&col.header, widths[i]),
                Align::Right => pad_left_visible(&col.header, widths[i]),
            };
            header_parts.push(theme.dim(&theme.bold(&aligned)));
        }
        out.push_str(&header_parts.join("  "));
        out.push('\n');

        // 细分割线
        let total_w: usize = widths.iter().sum::<usize>() + col_count.saturating_sub(1) * 2;
        out.push_str(&theme.dim(&"─".repeat(total_w)));
        out.push('\n');

        // 数据行
        for row in &self.rows {
            let mut parts = Vec::with_capacity(col_count);
            for (i, col) in self.columns.iter().enumerate() {
                let raw = row.get(i).map(String::as_str).unwrap_or("");
                let cell = if let Some(max_w) = col.max_width {
                    if !raw.contains('\x1b') && visible_width(raw) > max_w {
                        truncate_plain(raw, max_w)
                    } else {
                        raw.to_string()
                    }
                } else {
                    raw.to_string()
                };
                // 最后一列左侧对齐时不追加尾随空格，避免终端软换行
                let is_last = i + 1 == col_count;
                let formatted = match col.align {
                    Align::Left => {
                        if is_last {
                            cell
                        } else {
                            pad_right_visible(&cell, widths[i])
                        }
                    }
                    Align::Right => pad_left_visible(&cell, widths[i]),
                };
                parts.push(formatted);
            }
            out.push_str(&parts.join("  "));
            out.push('\n');
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_width_handles_cjk_and_ansi_codes() {
        assert_eq!(visible_width("hello"), 5);
        assert_eq!(visible_width("未绑定"), 6);
        assert_eq!(visible_width("TOS封禁"), 7);
        assert_eq!(visible_width("\x1b[32m● 正常\x1b[0m"), 6);
        assert_eq!(visible_width("\x1b[1;31m送中!\x1b[0m"), 5);
    }

    #[test]
    fn truncate_plain_respects_cjk_boundaries() {
        assert_eq!(truncate_plain("us-node-v6-1", 12), "us-node-v6-1");
        assert_eq!(truncate_plain("us-node-v6-12325", 10), "us-node-v…");
        assert_eq!(truncate_plain("中文测试截断", 7), "中文测…");
    }

    #[test]
    fn table_aligns_mixed_cjk_and_colored_cells() {
        let theme = Theme::plain();
        let mut tbl = Table::new(vec![
            ColumnSpec::right("#"),
            ColumnSpec::left("Proxy"),
            ColumnSpec::left("Status"),
        ]);
        tbl.add_row(vec!["1".into(), "未绑定".into(), "正常".into()]);
        tbl.add_row(vec!["13".into(), "us-node-1 (:10904)".into(), "TOS封禁".into()]);
        let rendered = tbl.render(theme);
        let lines: Vec<&str> = rendered.lines().collect();
        assert_eq!(lines.len(), 4);
        // 第 1 行与第 2 行 Status 列起始列宽一致
        let pos1 = visible_width(lines[2].split("正常").next().unwrap());
        let pos2 = visible_width(lines[3].split("TOS封禁").next().unwrap());
        assert_eq!(pos1, pos2);
    }

    #[test]
    fn format_bytes_humanizes_units() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(3 * 1024 * 1024), "3.00 MB");
    }
}
