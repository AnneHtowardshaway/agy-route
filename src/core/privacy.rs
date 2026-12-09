//! 账号隐私一键遮蔽（纯展示层脱敏引擎）。
//!
//! 所有函数均为纯函数、无副作用且 UTF-8 安全，仅用于桌面 UI 展示、事件正文与 Toast 脱敏，
//! 不修改数据库底层账号数据，亦不影响账号搜索、路由绑定或切号协议匹配。

/// 脱敏邮箱用户名部分（`@` 前）：
/// - 长度 >= 4：保留前 2 字符 + `***`
/// - 长度 2..=3：保留首字符 + `***`
/// - 长度 <= 1：`***`
pub fn mask_email_local(local: &str) -> String {
    let trimmed = local.trim();
    if trimmed.is_empty() {
        return "***".to_string();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    match chars.len() {
        0 | 1 => "***".to_string(),
        2 | 3 => format!("{}***", chars[0]),
        _ => format!("{}{}***", chars[0], chars[1]),
    }
}

/// 脱敏邮箱域名部分（`@` 后）：
/// 保留主机名首字符与顶级域（如 `gmail.com` -> `g***.com`、`corp.co.uk` -> `c***.uk`），
/// 既保留邮箱结构辨识感，又隐藏自定义企业/个人域名。
pub fn mask_email_domain(domain: &str) -> String {
    let trimmed = domain.trim();
    if trimmed.is_empty() {
        return "***".to_string();
    }
    if let Some((host, tld)) = trimmed.rsplit_once('.') {
        let tld_len = tld.chars().count();
        if !host.is_empty()
            && !tld.is_empty()
            && tld_len <= 10
            && tld.chars().all(|c| c.is_ascii_alphanumeric())
        {
            if let Some(first) = host.chars().next() {
                return format!("{first}***.{tld}");
            }
        }
    }
    "***".to_string()
}

/// 将完整邮箱脱敏为 `xx***@y***.tld` 形式；非标准格式则按用户名规则兜底。
pub fn mask_email(email: &str) -> String {
    let trimmed = email.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Some((local, domain)) = trimmed.split_once('@') {
        format!("{}@{}", mask_email_local(local), mask_email_domain(domain))
    } else {
        mask_email_local(trimmed)
    }
}

/// 脱敏紧凑短标签：
/// - 若用户已显式设置终端短别名（且不含 `@`），直接保留代号以便顺位辨识；
/// - 若未设短别名而回退到邮箱前缀，则仅展示脱敏前缀（如 `pr***`）。
pub fn mask_short_label(cli_alias: &str, email: &str) -> String {
    let alias = cli_alias.trim();
    if !alias.is_empty() {
        if alias.contains('@') {
            return mask_email(alias);
        }
        return alias.to_string();
    }
    let local = email.split('@').next().unwrap_or(email);
    mask_email_local(local)
}

/// 脱敏敏感标识（Project ID、双层设备指纹 UUID 等）：
/// 短于等于 6 字符全掩码，更长则仅保留尾 4 位用于区分。
pub fn mask_sensitive_id(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "-" {
        return trimmed.to_string();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 6 {
        "••••••".to_string()
    } else {
        let tail: String = chars[chars.len() - 4..].iter().collect();
        format!("••••{tail}")
    }
}

fn is_email_local_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'%' | b'+' | b'-')
}

fn is_email_domain_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-')
}

/// 扫描一段可读文本（如事件日志、Toast 通知、剪贴板日志），将其中的邮箱子串逐一脱敏，
/// 同时完整保留中文说明、端口号、代理节点名及形如 `user:pass@203.0.113.10:12324` 的代理 IP 地址。
pub fn mask_emails_in_text(text: &str) -> String {
    let bytes = text.as_bytes();
    if !bytes.contains(&b'@') {
        return text.to_string();
    }

    let mut out = String::with_capacity(text.len());
    let mut cursor = 0usize;
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] != b'@' {
            i += 1;
            continue;
        }

        // 向左扫描 local-part（限定在已消费游标之后，且剥离前导点号）
        let mut start = i;
        while start > cursor && is_email_local_byte(bytes[start - 1]) {
            start -= 1;
        }
        while start < i && bytes[start] == b'.' {
            start += 1;
        }

        // 向右扫描 domain-part（剥离尾部点号或连字符，避免吞掉句末标点）
        let mut end = i + 1;
        while end < bytes.len() && is_email_domain_byte(bytes[end]) {
            end += 1;
        }
        while end > i + 1 && matches!(bytes[end - 1], b'.' | b'-') {
            end -= 1;
        }

        if start < i && end > i + 1 {
            let domain = &text[i + 1..end];
            if let Some((host, tld)) = domain.rsplit_once('.') {
                let valid_host = !host.is_empty() && host.bytes().any(|b| b.is_ascii_alphanumeric());
                let valid_tld = (2..=12).contains(&tld.len())
                    && tld.bytes().all(|b| b.is_ascii_alphabetic());
                if valid_host && valid_tld {
                    out.push_str(&text[cursor..start]);
                    out.push_str(&mask_email(&text[start..end]));
                    cursor = end;
                    i = end;
                    continue;
                }
            }
        }

        i += 1;
    }

    out.push_str(&text[cursor..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_email_covers_standard_short_and_custom_domains() {
        assert_eq!(mask_email("pro-user@gmail.com"), "pr***@g***.com");
        assert_eq!(mask_email("ark@secretcorp.io"), "a***@s***.io");
        assert_eq!(mask_email("ab@mail.co.uk"), "a***@m***.uk");
        assert_eq!(mask_email("x@b.cn"), "***@b***.cn");
        assert_eq!(mask_email("plain-user"), "pl***");
        assert_eq!(mask_email("   "), "");
    }

    #[test]
    fn mask_short_label_keeps_clean_alias_and_masks_email_fallback() {
        assert_eq!(mask_short_label("pro1", "ark@gmail.com"), "pro1");
        assert_eq!(mask_short_label("", "pro-user@gmail.com"), "pr***");
        assert_eq!(mask_short_label("   ", "ark@gmail.com"), "a***");
        assert_eq!(
            mask_short_label("alias@corp.io", "ark@gmail.com"),
            "al***@c***.io"
        );
    }

    #[test]
    fn mask_sensitive_id_hides_prefix_and_keeps_minimal_tail() {
        assert_eq!(
            mask_sensitive_id("c0b08007-f661-4100-855f-288c9348111e"),
            "••••111e"
        );
        assert_eq!(mask_sensitive_id("short"), "••••••");
        assert_eq!(mask_sensitive_id("-"), "-");
        assert_eq!(mask_sensitive_id(""), "");
    }

    #[test]
    fn mask_emails_in_text_preserves_chinese_punctuation_and_proxy_ips() {
        let s1 = "已切换 ide -> pro-user@gmail.com (动态路由 127.0.0.1:18921 -> us-home-1 :10901)";
        assert_eq!(
            mask_emails_in_text(s1),
            "已切换 ide -> pr***@g***.com (动态路由 127.0.0.1:18921 -> us-home-1 :10901)"
        );

        let s2 = "顺带捕获本机当前已登录账号（ark@company.io）与 second.user+1@sub.example.co.uk.";
        assert_eq!(
            mask_emails_in_text(s2),
            "顺带捕获本机当前已登录账号（a***@c***.io）与 se***@s***.uk."
        );

        // 不误伤代理地址中的 user:pass@IP
        let s3 = "上游节点 socks5://u:p@203.0.113.10:12324 探测正常";
        assert_eq!(mask_emails_in_text(s3), s3);
    }
}
