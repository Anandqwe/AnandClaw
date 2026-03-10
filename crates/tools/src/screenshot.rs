use async_trait::async_trait;
use serde_json::json;
use tracing::debug;

use anandclaw_core::traits::tool::{Tool, ToolResult};

/// Screenshot tool — captures screenshots via headless Chrome/Chromium.
///
/// Uses the same Chrome discovery as BrowserTool but focuses solely
/// on screen capture at configurable viewports.
pub struct ScreenshotTool {
    chrome_path: Option<String>,
}

impl Default for ScreenshotTool {
    fn default() -> Self {
        Self::new()
    }
}

impl ScreenshotTool {
    pub fn new() -> Self {
        let chrome_path = find_chrome();
        Self { chrome_path }
    }
}

fn find_chrome() -> Option<String> {
    let candidates = [
        "chromium",
        "chromium-browser",
        "google-chrome",
        "google-chrome-stable",
    ];

    for name in &candidates {
        if let Ok(output) = std::process::Command::new("which").arg(name).output() {
            if output.status.success() {
                let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !path.is_empty() {
                    return Some(path);
                }
            }
        }
    }
    None
}

#[async_trait]
impl Tool for ScreenshotTool {
    fn name(&self) -> &str {
        "screenshot"
    }

    fn description(&self) -> &str {
        "Capture a screenshot of a webpage. Returns a base64-encoded PNG image."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "url": {
                    "type": "string",
                    "description": "The URL to capture"
                },
                "width": {
                    "type": "integer",
                    "description": "Viewport width in pixels (default: 1280)"
                },
                "height": {
                    "type": "integer",
                    "description": "Viewport height in pixels (default: 720)"
                },
                "output_path": {
                    "type": "string",
                    "description": "File path to save the screenshot (default: /tmp/screenshot.png)"
                }
            },
            "required": ["url"]
        })
    }

    async fn execute(&self, arguments: serde_json::Value) -> anyhow::Result<ToolResult> {
        let chrome = match &self.chrome_path {
            Some(p) => p.clone(),
            None => {
                return Ok(ToolResult {
                    success: false,
                    output: "Chrome/Chromium not found. Install chromium or google-chrome."
                        .to_string(),
                    data: None,
                });
            }
        };

        let url = arguments
            .get("url")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'url' argument"))?;

        // Validate URL scheme
        let parsed: url::Url = url
            .parse()
            .map_err(|e| anyhow::anyhow!("Invalid URL: {}", e))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Ok(ToolResult {
                success: false,
                output: "Only http and https URLs are supported.".to_string(),
                data: None,
            });
        }

        let width = arguments
            .get("width")
            .and_then(|v| v.as_u64())
            .unwrap_or(1280);
        let height = arguments
            .get("height")
            .and_then(|v| v.as_u64())
            .unwrap_or(720);
        let output_path = arguments
            .get("output_path")
            .and_then(|v| v.as_str())
            .unwrap_or("/tmp/screenshot.png");

        let window_size = format!("--window-size={},{}", width, height);

        debug!(url = %url, output = %output_path, "Taking screenshot");

        let screenshot_arg = format!("--screenshot={}", output_path);
        let output = tokio::process::Command::new(&chrome)
            .args([
                "--headless",
                "--disable-gpu",
                "--no-sandbox",
                "--disable-software-rasterizer",
                &window_size,
                &screenshot_arg,
                url,
            ])
            .output()
            .await?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Ok(ToolResult {
                success: false,
                output: format!("Chrome screenshot failed: {}", stderr),
                data: None,
            });
        }

        // Check file was created, read and encode as base64
        let path = std::path::Path::new(output_path);
        if !path.exists() {
            return Ok(ToolResult {
                success: false,
                output: "Screenshot file was not created.".to_string(),
                data: None,
            });
        }

        let file_size = std::fs::metadata(path)?.len();
        let base64_data = if file_size <= 2 * 1024 * 1024 {
            // Only base64-encode if under 2MB
            use base64::Engine;
            let bytes = std::fs::read(path)?;
            Some(base64::engine::general_purpose::STANDARD.encode(&bytes))
        } else {
            None
        };

        Ok(ToolResult {
            success: true,
            output: format!("Screenshot saved to {} ({} bytes)", output_path, file_size),
            data: Some(json!({
                "path": output_path,
                "size": file_size,
                "width": width,
                "height": height,
                "base64": base64_data,
            })),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_chrome_returns_option() {
        // Just ensure it doesn't panic
        let _ = find_chrome();
    }
}
