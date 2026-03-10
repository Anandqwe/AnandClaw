use async_trait::async_trait;
use tokio::io::{self, AsyncBufReadExt, BufReader};
use tokio::sync::mpsc;
use tracing::info;

use anandclaw_core::traits::channel::*;

/// CLI stdin/stdout channel — the simplest channel implementation.
pub struct CliChannel {
    #[allow(dead_code)]
    streaming: bool,
    running: bool,
}

impl CliChannel {
    pub fn new(streaming: bool) -> Self {
        Self {
            streaming,
            running: false,
        }
    }
}

#[async_trait]
impl Channel for CliChannel {
    fn id(&self) -> &str {
        "cli"
    }

    fn name(&self) -> &str {
        "CLI"
    }

    async fn start(&mut self, sender: mpsc::Sender<InboundMessage>) -> anyhow::Result<()> {
        self.running = true;
        info!("CLI channel started. Type your messages below.");

        let sender = sender.clone();
        tokio::spawn(async move {
            let stdin = io::stdin();
            let reader = BufReader::new(stdin);
            let mut lines = reader.lines();
            let mut msg_counter = 0u64;

            while let Ok(Some(line)) = lines.next_line().await {
                let line = line.trim().to_string();
                if line.is_empty() {
                    continue;
                }
                if line == "/quit" || line == "/exit" {
                    break;
                }

                msg_counter += 1;
                let msg = InboundMessage {
                    id: format!("cli-{}", msg_counter),
                    channel: "cli".to_string(),
                    sender: "user".to_string(),
                    sender_name: Some("User".to_string()),
                    text: line,
                    is_group: false,
                    group_id: None,
                    attachments: Vec::new(),
                };

                if sender.send(msg).await.is_err() {
                    break;
                }
            }
        });

        Ok(())
    }

    async fn send(&self, message: OutboundMessage) -> anyhow::Result<()> {
        println!("\n{}\n", message.text);
        Ok(())
    }

    fn is_allowed(&self, _sender: &str) -> bool {
        true // CLI is always local
    }

    async fn stop(&mut self) -> anyhow::Result<()> {
        self.running = false;
        Ok(())
    }
}
