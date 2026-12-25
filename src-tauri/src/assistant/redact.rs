//! Best-effort secret redaction for activity records, tool output and prompts.
//! Pattern matching can miss unknown formats; it is a second layer behind the
//! file-name denylist, not proof that text is free of credentials.

const MARK: &str = "[redacted]";
/// Prefix, minimum number of token characters that must follow it.
const PREFIXES: &[(&str, usize)] = &[
    ("github_pat_", 20),
    ("ghp_", 20),
    ("gho_", 20),
    ("ghs_", 20),
    ("ghu_", 20),
    ("ghr_", 20),
    ("glpat-", 16),
    ("sk-", 16),
    ("xai-", 20),
    ("gsk_", 20),
    ("sk_live_", 12),
    ("rk_live_", 12),
    ("xoxb-", 10),
    ("xoxp-", 10),
    ("AKIA", 16),
    ("ASIA", 16),
    ("AIza", 30),
    ("AQ.", 30),
    ("eyJ", 40),
];
const NAMES: &[&str] = &[
    "password", "passwd", "secret", "token", "api_key", "apikey", "api-key", "access_key",
    "private_key", "client_secret", "connection_string", "authorization",
];
fn token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | '+' | '=')
}

pub(crate) fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut key_block = false;
    for (index, line) in text.split('\n').enumerate() {
        if key_block {
            if line.contains("-----END") {
                key_block = false;
            }
            continue;
        }
        if index > 0 {
            out.push('\n');
        }
        if line.contains("-----BEGIN") && line.contains("PRIVATE KEY") {
            key_block = !line.contains("-----END");
            out.push_str("[redacted private key]");
            continue;
        }
        out.push_str(&assignments(&prefixes(line)));
    }
    out
}

fn prefixes(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    let mut previous: Option<char> = None;
    'scan: while let Some(c) = rest.chars().next() {
        if !previous.is_some_and(|p| p.is_ascii_alphanumeric() || p == '_') {
            for (prefix, minimum) in PREFIXES {
                if let Some(tail) = rest.strip_prefix(prefix) {
                    let length: usize = tail.chars().take_while(|c| token_char(*c)).map(char::len_utf8).sum();
                    if length >= *minimum {
                        out.push_str(MARK);
                        rest = &tail[length..];
                        previous = Some(']');
                        continue 'scan;
                    }
                }
            }
            // user:password@host inside a URL
        }
        if let Some(tail) = rest.strip_prefix("://") {
            let authority = &tail[..tail.find(|c: char| c == '/' || c.is_whitespace() || c == '"' || c == '\'').unwrap_or(tail.len())];
            if let Some(at) = authority.rfind('@') {
                if authority[..at].contains(':') {
                    out.push_str("://");
                    out.push_str(MARK);
                    rest = &tail[at..];
                    previous = Some(']');
                    continue;
                }
            }
        }
        out.push(c);
        previous = Some(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// `NAME=value` and `"name": "value"` where the name looks like a credential.
/// Only literal-looking values (8+ token characters, containing a digit or a
/// quote) are removed so ordinary source code stays readable.
fn assignments(line: &str) -> String {
    let mut line = line.to_owned();
    let mut from = 0;
    while let Some(separator) = line[from..].find(['=', ':']).map(|i| i + from) {
        from = separator + 1;
        let name = line[..separator].trim_end_matches(['"', '\'', ' ']).to_ascii_lowercase();
        if !NAMES.iter().any(|n| name.ends_with(n)) {
            continue;
        }
        let value = &line[from..];
        let start = value.find(|c: char| !c.is_whitespace()).unwrap_or(value.len());
        let body = &value[start..];
        let quoted = body.starts_with(['"', '\'']);
        let inner = if quoted { &body[1..] } else { body };
        let end = if quoted {
            inner.find(['"', '\'']).unwrap_or(inner.len())
        } else {
            inner.find(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '"' | '\'' | '`' | ')' | ']' | '}' | '>')).unwrap_or(inner.len())
        };
        let secret = &inner[..end];
        let literal = secret.len() >= 8
            && !secret.starts_with(MARK)
            && (quoted || secret.chars().all(token_char) && secret.chars().any(|c| c.is_ascii_digit()));
        if literal {
            let head = from + start + usize::from(quoted);
            line.replace_range(head..head + end, MARK);
            from = head + MARK.len();
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn removes_known_tokens_assignments_urls_and_key_blocks() {
        let github = format!("ghp_{}", "a1".repeat(18));
        assert_eq!(redact(&format!("push {github} ok")), "push [redacted] ok");
        assert_eq!(redact("DB_PASSWORD=hunter2hunter2"), "DB_PASSWORD=[redacted]");
        assert_eq!(redact("  \"api_key\": \"abcdefghijk\","), "  \"api_key\": \"[redacted]\",");
        assert_eq!(redact("postgres://u:p4ss@db/x"), "postgres://[redacted]@db/x");
        assert_eq!(redact("src/a.rs:2: let x: u8 = 1; let password = \"hunter2hunter2\";"), "src/a.rs:2: let x: u8 = 1; let password = \"[redacted]\";");
        assert_eq!(redact("he said (\"password = hunter2hunter2\")"), "he said (\"password = [redacted]\")");
        let block = "a\n-----BEGIN RSA PRIVATE KEY-----\nMII\nabc\n-----END RSA PRIVATE KEY-----\nb";
        assert_eq!(redact(block), "a\n[redacted private key]\nb");
    }
    #[test]
    fn leaves_ordinary_source_and_unicode_alone() {
        for text in ["let token = next_token();", "password: string", "مرحبا بالعالم é", "task-list sk-short", "https://example.com/a:b@c"] {
            assert_eq!(redact(text), text);
        }
    }
}
