use async_trait::async_trait;
use serde_json::json;
use tracing::debug;

use anandclaw_core::traits::tool::{Tool, ToolResult};

/// HTTP request tool — allows the agent to make HTTP GET/POST/PUT/DELETE requests.
pub struct HttpTool {
    client: reqwest::Client,
    timeout_secs: u64,
}

impl HttpTool {
    pub fn new(timeout_secs: u64) -> Self {
        Self {
            client: reqwest::Client::new(),
            timeout_secs,
        }
    }
}

#[async_trait]
impl Tool for HttpTool {
    fn name(&self) -> &str {
        "http"
    }

    fn description(&self) -> &str {
        "Make HTTP requests (GET, POST, PUT, DELETE). Returns status code, headers, and body. \
         Use for calling APIs, fetching web pages, or webhooks."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "method": {
                    "type": "string",
                    "enum": ["GET", "POST", "PUT", "DELETE", "PATCH", "HEAD"],
                    "description": "HTTP method"
                },
                "url": {
                    "type": "string",
                    "description": "The URL to request"
                },
                "headers": {
                    "type": "object",
                    "description": "Optional headers as key-value pairs",
                    "additionalProperties": { "type": "string" }
                },
                "body": {
                    "type": "string",
                    "description": "Optional request body (for POST/PUT/PATCH)"
                },
                "json": {
                    "type": "object",
                    "description": "Optional JSON body (for POST/PUT/PATCH). Mutually exclusive with 'body'."
                }
            },
            "required": ["method", "url"]
        })
    }

    async fn execute(&self, arguments: serde_json::Value) -> anyhow::Result<ToolResult> {
        let method_str = arguments
            .get("method")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'method' argument"))?;

        let url = arguments
            .get("url")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'url' argument"))?;

        // Validate URL to prevent SSRF — block private/internal IPs
        if let Ok(parsed) = url::Url::parse(url) {
            if let Some(host) = parsed.host_str() {
                if is_private_host(host) {
                    return Ok(ToolResult {
                        success: false,
                        output:
                            "Blocked: cannot make requests to private/internal network addresses."
                                .to_string(),
                        data: None,
                    });
                }
            }
            // Only allow http/https
            if parsed.scheme() != "http" && parsed.scheme() != "https" {
                return Ok(ToolResult {
                    success: false,
                    output: format!(
                        "Blocked: unsupported scheme '{}'. Only http/https allowed.",
                        parsed.scheme()
                    ),
                    data: None,
                });
            }
        } else {
            return Ok(ToolResult {
                success: false,
                output: format!("Invalid URL: {}", url),
                data: None,
            });
        }

        let method = match method_str.to_uppercase().as_str() {
            "GET" => reqwest::Method::GET,
            "POST" => reqwest::Method::POST,
            "PUT" => reqwest::Method::PUT,
            "DELETE" => reqwest::Method::DELETE,
            "PATCH" => reqwest::Method::PATCH,
            "HEAD" => reqwest::Method::HEAD,
            _ => {
                return Ok(ToolResult {
                    success: false,
                    output: format!("Unsupported HTTP method: {}", method_str),
                    data: None,
                });
            }
        };

        debug!(method = %method, url = %url, "HTTP request");

        let mut request = self
            .client
            .request(method, url)
            .timeout(std::time::Duration::from_secs(self.timeout_secs));

        // Add headers
        if let Some(headers) = arguments.get("headers").and_then(|v| v.as_object()) {
            for (key, val) in headers {
                if let Some(val_str) = val.as_str() {
                    if let (Ok(name), Ok(value)) = (
                        reqwest::header::HeaderName::from_bytes(key.as_bytes()),
                        reqwest::header::HeaderValue::from_str(val_str),
                    ) {
                        request = request.header(name, value);
                    }
                }
            }
        }

        // Add body
        if let Some(json_body) = arguments.get("json") {
            request = request.json(json_body);
        } else if let Some(body) = arguments.get("body").and_then(|v| v.as_str()) {
            request = request.body(body.to_string());
        }

        match request.send().await {
            Ok(response) => {
                let status = response.status().as_u16();
                let headers: serde_json::Map<String, serde_json::Value> = response
                    .headers()
                    .iter()
                    .map(|(k, v)| {
                        (
                            k.to_string(),
                            serde_json::Value::String(v.to_str().unwrap_or("").to_string()),
                        )
                    })
                    .collect();

                let body = response
                    .text()
                    .await
                    .unwrap_or_else(|e| format!("(failed to read body: {})", e));

                // Truncate large bodies
                let body_display = if body.len() > 50_000 {
                    format!(
                        "{}...\n\n(truncated, {} bytes total)",
                        &body[..50_000],
                        body.len()
                    )
                } else {
                    body.clone()
                };

                Ok(ToolResult {
                    success: status < 400,
                    output: format!(
                        "HTTP {} {}\n\n{}",
                        status,
                        if status < 400 { "OK" } else { "Error" },
                        body_display
                    ),
                    data: Some(json!({
                        "status": status,
                        "headers": headers,
                        "body_length": body.len(),
                    })),
                })
            }
            Err(e) => Ok(ToolResult {
                success: false,
                output: format!("HTTP request failed: {}", e),
                data: None,
            }),
        }
    }
}

/// Check if a hostname resolves to a private/internal network address.
fn is_private_host(host: &str) -> bool {
    // Block obvious private hostnames
    let lower = host.to_lowercase();
    if lower == "localhost"
        || lower == "127.0.0.1"
        || lower == "::1"
        || lower == "0.0.0.0"
        || lower.ends_with(".local")
        || lower.ends_with(".internal")
    {
        return true;
    }

    // Block private IP ranges
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return match ip {
            std::net::IpAddr::V4(v4) => {
                v4.is_loopback()
                    || v4.is_private()
                    || v4.is_link_local()
                    || v4.is_broadcast()
                    || v4.is_unspecified()
                    || v4.octets()[0] == 169 && v4.octets()[1] == 254 // link-local
            }
            std::net::IpAddr::V6(v6) => v6.is_loopback() || v6.is_unspecified(),
        };
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_private_host_detection() {
        assert!(is_private_host("localhost"));
        assert!(is_private_host("127.0.0.1"));
        assert!(is_private_host("::1"));
        assert!(is_private_host("192.168.1.1"));
        assert!(is_private_host("10.0.0.1"));
        assert!(is_private_host("172.16.0.1"));
        assert!(!is_private_host("example.com"));
        assert!(!is_private_host("8.8.8.8"));
        assert!(!is_private_host("1.1.1.1"));
    }
}
