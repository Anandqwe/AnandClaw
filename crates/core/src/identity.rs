use std::collections::HashMap;
use std::path::Path;
use tracing::debug;

use crate::config::IdentityConfig;

/// A named agent persona parsed from AGENTS.md.
#[derive(Debug, Clone)]
pub struct AgentPersona {
    pub name: String,
    pub description: String,
    pub system_prompt_extra: String,
}

/// Loads identity files (IDENTITY.md, SOUL.md, USER.md, AGENTS.md, etc.)
/// and constructs the system prompt from them.
pub struct Identity {
    /// Loaded identity file contents, keyed by filename.
    pub files: Vec<(String, String)>,
    /// Named agent personas parsed from AGENTS.md (if present).
    pub personas: Vec<AgentPersona>,
}

impl Identity {
    /// Load identity files from the workspace directory.
    pub fn load(config: &IdentityConfig, data_dir: &Path) -> anyhow::Result<Self> {
        let workspace_dir = config
            .workspace_dir
            .clone()
            .unwrap_or_else(|| data_dir.join("workspace"));

        // Ensure the workspace directory exists
        if !workspace_dir.exists() {
            std::fs::create_dir_all(&workspace_dir)?;
            debug!(dir = %workspace_dir.display(), "Created identity workspace directory");
        }

        let mut files = Vec::new();

        // Always include these default files if they exist, even if not in config.files
        let default_files = ["IDENTITY.md", "SOUL.md", "USER.md", "AGENTS.md"];
        let mut to_load: Vec<String> = config.files.clone();
        for df in &default_files {
            let s = df.to_string();
            if !to_load.contains(&s) {
                to_load.push(s);
            }
        }

        for filename in &to_load {
            let path = workspace_dir.join(filename);
            if path.exists() {
                let content = std::fs::read_to_string(&path)?;
                debug!(file = %filename, "Loaded identity file");
                files.push((filename.clone(), content));
            } else {
                debug!(file = %filename, "Identity file not found, skipping");
            }
        }

        // Parse personas from AGENTS.md if present
        let personas = files
            .iter()
            .find(|(name, _)| name == "AGENTS.md")
            .map(|(_, content)| Self::parse_agents_md(content))
            .unwrap_or_default();

        Ok(Self { files, personas })
    }

    /// Parse AGENTS.md into named personas.
    ///
    /// Format:
    /// ```markdown
    /// ## AgentName
    /// Description line
    ///
    /// System prompt / instructions block...
    /// ```
    fn parse_agents_md(content: &str) -> Vec<AgentPersona> {
        let mut personas = Vec::new();
        let mut current_name: Option<String> = None;
        let mut current_desc = String::new();
        let mut current_body = String::new();
        let mut desc_taken = false;

        for line in content.lines() {
            if let Some(heading) = line.strip_prefix("## ") {
                // Save previous persona
                if let Some(name) = current_name.take() {
                    personas.push(AgentPersona {
                        name,
                        description: current_desc.trim().to_string(),
                        system_prompt_extra: current_body.trim().to_string(),
                    });
                }
                current_name = Some(heading.trim().to_string());
                current_desc = String::new();
                current_body = String::new();
                desc_taken = false;
            } else if current_name.is_some() {
                if !desc_taken && !line.trim().is_empty() {
                    current_desc = line.trim().to_string();
                    desc_taken = true;
                } else {
                    current_body.push_str(line);
                    current_body.push('\n');
                }
            }
        }

        // Save last persona
        if let Some(name) = current_name {
            personas.push(AgentPersona {
                name,
                description: current_desc.trim().to_string(),
                system_prompt_extra: current_body.trim().to_string(),
            });
        }

        personas
    }

    /// Get a specific persona by name.
    pub fn get_persona(&self, name: &str) -> Option<&AgentPersona> {
        self.personas
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
    }

    /// Build system prompt from loaded identity files, with optional template
    /// variable substitution and persona selection.
    pub fn build_system_prompt(&self, template: Option<&str>) -> String {
        self.build_system_prompt_with_persona(template, None)
    }

    /// Build system prompt with an optional persona name to inject.
    pub fn build_system_prompt_with_persona(
        &self,
        template: Option<&str>,
        persona_name: Option<&str>,
    ) -> String {
        // Build variable map from identity files
        let mut vars: HashMap<String, String> = HashMap::new();
        for (name, content) in &self.files {
            // e.g., IDENTITY.md -> {{IDENTITY_MD}}
            let key = name.replace('.', "_").to_uppercase();
            vars.insert(key, content.clone());
        }

        // Add built-in variables
        vars.insert(
            "DATE".to_string(),
            chrono::Local::now().format("%Y-%m-%d").to_string(),
        );
        vars.insert(
            "TIME".to_string(),
            chrono::Local::now().format("%H:%M").to_string(),
        );
        vars.insert(
            "PERSONA".to_string(),
            persona_name
                .and_then(|n| self.get_persona(n))
                .map(|p| {
                    format!(
                        "## Persona: {}\n{}\n\n{}",
                        p.name, p.description, p.system_prompt_extra
                    )
                })
                .unwrap_or_default(),
        );

        if let Some(template) = template {
            let mut prompt = template.to_string();
            for (key, value) in &vars {
                let placeholder = format!("{{{{{}}}}}", key);
                prompt = prompt.replace(&placeholder, value);
            }
            prompt
        } else {
            // Default: concatenate all identity files (except AGENTS.md) with headers
            let mut sections = Vec::new();
            for (name, content) in &self.files {
                if name == "AGENTS.md" {
                    continue; // Personas are injected separately
                }
                sections.push(format!("# {}\n\n{}", name, content));
            }

            // Inject persona if requested
            if let Some(persona) = persona_name.and_then(|n| self.get_persona(n)) {
                sections.push(format!(
                    "# Active Persona: {}\n\n{}\n\n{}",
                    persona.name, persona.description, persona.system_prompt_extra
                ));
            }

            if sections.is_empty() {
                "You are AnandClaw, a helpful personal AI assistant.".to_string()
            } else {
                sections.join("\n\n---\n\n")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_agents_md() {
        let content = "# Agents\n\n## Coder\nA coding-focused persona\n\nYou are an expert programmer.\nAlways write clean code.\n\n## Writer\nA writing-focused persona\n\nYou are a skilled technical writer.\n";
        let personas = Identity::parse_agents_md(content);
        assert_eq!(personas.len(), 2);
        assert_eq!(personas[0].name, "Coder");
        assert_eq!(personas[0].description, "A coding-focused persona");
        assert!(personas[0]
            .system_prompt_extra
            .contains("expert programmer"));
        assert_eq!(personas[1].name, "Writer");
    }

    #[test]
    fn test_build_prompt_no_files() {
        let identity = Identity {
            files: vec![],
            personas: vec![],
        };
        let prompt = identity.build_system_prompt(None);
        assert!(prompt.contains("AnandClaw"));
    }

    #[test]
    fn test_build_prompt_with_template() {
        let identity = Identity {
            files: vec![("IDENTITY.md".to_string(), "I am AnandClaw.".to_string())],
            personas: vec![],
        };
        let prompt = identity.build_system_prompt(Some("System: {{IDENTITY_MD}}"));
        assert_eq!(prompt, "System: I am AnandClaw.");
    }
}
