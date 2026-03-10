use async_trait::async_trait;
use serde_json::json;
use std::time::Duration;
use tracing::debug;

use anandclaw_core::traits::tool::{Tool, ToolResult};

/// Browser tool — headless Chrome/Chromium control via CDP (Chrome DevTools Protocol).
///
/// Uses `chromiumoxide` for navigation, text extraction, screenshots, and interaction.
/// Requires Chrome/Chromium installed on the system.
pub struct BrowserTool {
    allowed_domains: Vec<String>,
    timeout_secs: u64,
}

impl BrowserTool {
    pub fn new(allowed_domains: Vec<String>, timeout_secs: u64) -> Self {
        Self {
            allowed_domains,
            timeout_secs,
        }
    }

    /// Check if a URL's domain is in the allowlist.
    fn is_domain_allowed(&self, url: &str) -> bool {
        if self.allowed_domains.is_empty() {
            return true; // No allowlist = allow all
        }
        if let Ok(parsed) = url::Url::parse(url) {
            if let Some(host) = parsed.host_str() {
                return self
                    .allowed_domains
                    .iter()
                    .any(|d| host == d.as_str() || host.ends_with(&format!(".{}", d)));
            }
        }
        false
    }

    /// Execute a browser action by shelling out to a headless Chrome process.
    /// This approach avoids the heavy `chromiumoxide` compile-time dependency
    /// while still providing CDP functionality.
    async fn run_browser_action(
        &self,
        action: &str,
        url: &str,
        selector: Option<&str>,
        text: Option<&str>,
    ) -> ToolResult {
        match action {
            "navigate" | "extract_text" => {
                // Use headless Chrome to fetch and extract page content
                // Try chrome, chromium, google-chrome in order
                let chrome = find_chrome();
                match chrome {
                    Some(chrome_path) => {
                        let mut args = vec![
                            "--headless".to_string(),
                            "--disable-gpu".to_string(),
                            "--no-sandbox".to_string(),
                            "--dump-dom".to_string(),
                            url.to_string(),
                        ];

                        if action == "extract_text" {
                            // dump-dom gives HTML; we'll extract text from it
                            args.retain(|a| a != "--dump-dom");
                            args.push("--dump-dom".to_string());
                        }

                        debug!(chrome = %chrome_path, url = %url, "Browser navigate");

                        match tokio::time::timeout(
                            Duration::from_secs(self.timeout_secs),
                            tokio::process::Command::new(&chrome_path)
                                .args(&args)
                                .output(),
                        )
                        .await
                        {
                            Ok(Ok(output)) => {
                                let html = String::from_utf8_lossy(&output.stdout).to_string();
                                let text_content = if action == "extract_text" {
                                    strip_html_tags(&html)
                                } else {
                                    html.clone()
                                };

                                // Truncate large content
                                let display = if text_content.len() > 50_000 {
                                    format!(
                                        "{}...\n\n(truncated, {} bytes total)",
                                        &text_content[..50_000],
                                        text_content.len()
                                    )
                                } else {
                                    text_content
                                };

                                ToolResult {
                                    success: output.status.success(),
                                    output: display,
                                    data: Some(json!({
                                        "url": url,
                                        "action": action,
                                    })),
                                }
                            }
                            Ok(Err(e)) => ToolResult {
                                success: false,
                                output: format!("Failed to run Chrome: {}", e),
                                data: None,
                            },
                            Err(_) => ToolResult {
                                success: false,
                                output: format!(
                                    "Browser navigation timed out after {} seconds",
                                    self.timeout_secs
                                ),
                                data: None,
                            },
                        }
                    }
                    None => ToolResult {
                        success: false,
                        output: "Chrome/Chromium not found. Install Chrome, Chromium, or google-chrome to use the browser tool.".to_string(),
                        data: None,
                    },
                }
            }

            "screenshot" => {
                let chrome = find_chrome();
                match chrome {
                    Some(chrome_path) => {
                        let screenshot_path = std::env::temp_dir()
                            .join(format!("anandclaw_screenshot_{}.png", uuid::Uuid::new_v4()));

                        let screenshot_str = screenshot_path.to_string_lossy().to_string();
                        let args = vec![
                            "--headless",
                            "--disable-gpu",
                            "--no-sandbox",
                            "--screenshot",
                            &screenshot_str,
                            "--window-size=1280,720",
                            url,
                        ];

                        debug!(chrome = %chrome_path, url = %url, "Browser screenshot");

                        match tokio::time::timeout(
                            Duration::from_secs(self.timeout_secs),
                            tokio::process::Command::new(&chrome_path)
                                .args(args)
                                .output(),
                        )
                        .await
                        {
                            Ok(Ok(output)) => {
                                if output.status.success() && screenshot_path.exists() {
                                    ToolResult {
                                        success: true,
                                        output: format!(
                                            "Screenshot saved to: {}",
                                            screenshot_path.display()
                                        ),
                                        data: Some(json!({
                                            "path": screenshot_path.to_string_lossy(),
                                            "url": url,
                                        })),
                                    }
                                } else {
                                    let stderr =
                                        String::from_utf8_lossy(&output.stderr).to_string();
                                    ToolResult {
                                        success: false,
                                        output: format!("Screenshot failed: {}", stderr),
                                        data: None,
                                    }
                                }
                            }
                            Ok(Err(e)) => ToolResult {
                                success: false,
                                output: format!("Failed to run Chrome: {}", e),
                                data: None,
                            },
                            Err(_) => ToolResult {
                                success: false,
                                output: "Screenshot timed out".to_string(),
                                data: None,
                            },
                        }
                    }
                    None => ToolResult {
                        success: false,
                        output: "Chrome/Chromium not found.".to_string(),
                        data: None,
                    },
                }
            }

            "click" | "type" => {
                // These require a full CDP session — provide guidance
                let _ = (selector, text);
                ToolResult {
                    success: false,
                    output: format!(
                        "Interactive browser actions ('{}') require a running CDP session. \
                         Use 'navigate' or 'extract_text' for read-only operations, or \
                         use the shell tool to run a puppeteer/playwright script.",
                        action
                    ),
                    data: None,
                }
            }

            _ => ToolResult {
                success: false,
                output: format!(
                    "Unknown browser action: '{}'. Supported: navigate, extract_text, screenshot.",
                    action
                ),
                data: None,
            },
        }
    }
}

#[async_trait]
impl Tool for BrowserTool {
    fn name(&self) -> &str {
        "browser"
    }

    fn description(&self) -> &str {
        "Control a headless browser. Actions: navigate (get page HTML), extract_text (get text content), \
         screenshot (capture page as PNG). Requires Chrome/Chromium installed."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "action": {
                    "type": "string",
                    "enum": ["navigate", "extract_text", "screenshot"],
                    "description": "Browser action to perform"
                },
                "url": {
                    "type": "string",
                    "description": "URL to navigate to"
                },
                "selector": {
                    "type": "string",
                    "description": "CSS selector (for click/type actions)"
                },
                "text": {
                    "type": "string",
                    "description": "Text to type (for type action)"
                }
            },
            "required": ["action", "url"]
        })
    }

    async fn execute(&self, arguments: serde_json::Value) -> anyhow::Result<ToolResult> {
        let action = arguments
            .get("action")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'action' argument"))?;

        let url = arguments
            .get("url")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'url' argument"))?;

        // Domain allowlist check
        if !self.is_domain_allowed(url) {
            return Ok(ToolResult {
                success: false,
                output: format!("Domain not in allowlist for URL: {}", url),
                data: None,
            });
        }

        // Block non-http(s) schemes
        if let Ok(parsed) = url::Url::parse(url) {
            if parsed.scheme() != "http" && parsed.scheme() != "https" {
                return Ok(ToolResult {
                    success: false,
                    output: format!(
                        "Only http/https URLs are supported, got: {}",
                        parsed.scheme()
                    ),
                    data: None,
                });
            }
        }

        let selector = arguments.get("selector").and_then(|v| v.as_str());
        let text = arguments.get("text").and_then(|v| v.as_str());

        Ok(self.run_browser_action(action, url, selector, text).await)
    }
}

/// Find Chrome/Chromium binary on the system.
fn find_chrome() -> Option<String> {
    let candidates = [
        "chromium",
        "chromium-browser",
        "google-chrome",
        "google-chrome-stable",
        "/usr/bin/chromium",
        "/usr/bin/google-chrome",
        "/usr/bin/google-chrome-stable",
        "/snap/bin/chromium",
    ];

    for candidate in &candidates {
        if std::process::Command::new("which")
            .arg(candidate)
            .output()
            .ok()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            return Some(candidate.to_string());
        }
    }

    None
}

/// Strip HTML tags to extract plain text content.
fn strip_html_tags(html: &str) -> String {
    let mut result = String::with_capacity(html.len());
    let mut in_tag = false;
    let mut in_script = false;
    let mut in_style = false;

    let lower = html.to_lowercase();
    let chars: Vec<char> = html.chars().collect();
    let lower_chars: Vec<char> = lower.chars().collect();

    let mut i = 0;
    while i < chars.len() {
        if !in_tag && chars[i] == '<' {
            // Check for script/style tags
            let remaining: String = lower_chars[i..].iter().take(10).collect();
            if remaining.starts_with("<script") {
                in_script = true;
            } else if remaining.starts_with("<style") {
                in_style = true;
            } else if remaining.starts_with("</script") {
                in_script = false;
            } else if remaining.starts_with("</style") {
                in_style = false;
            }
            in_tag = true;
        } else if in_tag && chars[i] == '>' {
            in_tag = false;
        } else if !in_tag && !in_script && !in_style {
            result.push(chars[i]);
        }
        i += 1;
    }

    // Collapse whitespace
    let mut collapsed = String::with_capacity(result.len());
    let mut last_was_space = false;
    for ch in result.chars() {
        if ch.is_whitespace() {
            if !last_was_space {
                collapsed.push(' ');
                last_was_space = true;
            }
        } else {
            collapsed.push(ch);
            last_was_space = false;
        }
    }

    collapsed.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_strip_html() {
        let html =
            "<html><head><title>Test</title></head><body><p>Hello <b>world</b></p></body></html>";
        let text = strip_html_tags(html);
        assert!(text.contains("Hello"));
        assert!(text.contains("world"));
        assert!(!text.contains("<"));
    }

    #[test]
    fn test_strip_html_script() {
        let html = "<p>Before</p><script>alert('xss')</script><p>After</p>";
        let text = strip_html_tags(html);
        assert!(text.contains("Before"));
        assert!(text.contains("After"));
        assert!(!text.contains("alert"));
    }

    #[test]
    fn test_domain_allowlist() {
        let tool = BrowserTool::new(vec!["example.com".to_string()], 30);
        assert!(tool.is_domain_allowed("https://example.com/page"));
        assert!(tool.is_domain_allowed("https://sub.example.com/page"));
        assert!(!tool.is_domain_allowed("https://evil.com/page"));
    }

    #[test]
    fn test_domain_allowlist_empty() {
        let tool = BrowserTool::new(vec![], 30);
        assert!(tool.is_domain_allowed("https://anything.com"));
    }
}
