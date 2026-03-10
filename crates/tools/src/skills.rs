use std::collections::HashMap;
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tracing::{debug, info, warn};

use anandclaw_core::traits::tool::{Tool, ToolResult};

/// A skill manifest loaded from `skill.toml`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillManifest {
    /// Skill metadata.
    pub skill: SkillMeta,
    /// Tools provided by this skill.
    #[serde(default)]
    pub tools: Vec<SkillToolDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillMeta {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    /// Permissions required by this skill.
    #[serde(default)]
    pub permissions: Vec<String>,
}

/// A tool defined by a skill — wraps a shell command.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillToolDef {
    pub name: String,
    pub description: String,
    /// Shell command template. Use `{{input}}` for the tool input.
    pub command: String,
    /// Working directory (relative to skill directory).
    #[serde(default)]
    pub working_dir: Option<String>,
    /// Timeout in seconds.
    #[serde(default = "default_timeout")]
    pub timeout_secs: u64,
}

fn default_timeout() -> u64 {
    30
}

/// A loaded skill instance.
#[derive(Debug, Clone)]
pub struct LoadedSkill {
    pub manifest: SkillManifest,
    pub dir: PathBuf,
    pub readme: Option<String>,
}

/// Skill registry — manages installed skills.
pub struct SkillRegistry {
    skills_dir: PathBuf,
    skills: HashMap<String, LoadedSkill>,
}

impl SkillRegistry {
    /// Create a new registry, scanning the skills directory.
    pub fn new(data_dir: &Path) -> anyhow::Result<Self> {
        let skills_dir = data_dir.join("skills");
        let mut registry = Self {
            skills_dir,
            skills: HashMap::new(),
        };
        registry.scan()?;
        Ok(registry)
    }

    /// Scan the skills directory for installed skills.
    pub fn scan(&mut self) -> anyhow::Result<()> {
        self.skills.clear();

        if !self.skills_dir.exists() {
            return Ok(());
        }

        let entries = std::fs::read_dir(&self.skills_dir)?;
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }

            let manifest_path = path.join("skill.toml");
            if !manifest_path.exists() {
                continue;
            }

            match self.load_skill(&path) {
                Ok(skill) => {
                    info!(skill = %skill.manifest.skill.name, "Skill loaded");
                    self.skills.insert(skill.manifest.skill.name.clone(), skill);
                }
                Err(e) => {
                    warn!(dir = %path.display(), error = %e, "Failed to load skill");
                }
            }
        }

        Ok(())
    }

    fn load_skill(&self, dir: &Path) -> anyhow::Result<LoadedSkill> {
        let manifest_path = dir.join("skill.toml");
        let content = std::fs::read_to_string(&manifest_path)?;
        let manifest: SkillManifest = toml::from_str(&content)?;

        // Security audit
        self.audit_skill(&manifest, dir)?;

        // Load SKILL.md readme if present
        let readme_path = dir.join("SKILL.md");
        let readme = if readme_path.exists() {
            Some(std::fs::read_to_string(&readme_path)?)
        } else {
            None
        };

        Ok(LoadedSkill {
            manifest,
            dir: dir.to_path_buf(),
            readme,
        })
    }

    /// Security audit for a skill.
    fn audit_skill(&self, manifest: &SkillManifest, dir: &Path) -> anyhow::Result<()> {
        // Check for symlinks in skill directory
        for entry in walkdir(dir)? {
            let metadata = std::fs::symlink_metadata(&entry)?;
            if metadata.file_type().is_symlink() {
                anyhow::bail!(
                    "Skill '{}' contains symlink: {} — rejected for security",
                    manifest.skill.name,
                    entry.display()
                );
            }
        }

        // Check for dangerous command patterns in tools
        let dangerous_patterns = [
            "rm -rf /",
            "mkfs",
            "dd if=",
            "> /dev/sd",
            "curl.*| sh",
            "wget.*| sh",
            "eval ",
            "$(curl",
            "$(wget",
        ];

        for tool in &manifest.tools {
            for pattern in &dangerous_patterns {
                if tool.command.contains(pattern) {
                    anyhow::bail!(
                        "Skill '{}' tool '{}' contains dangerous pattern: '{}' — rejected",
                        manifest.skill.name,
                        tool.name,
                        pattern
                    );
                }
            }
        }

        Ok(())
    }

    /// List all installed skills.
    pub fn list(&self) -> Vec<&LoadedSkill> {
        self.skills.values().collect()
    }

    /// Get a skill by name.
    pub fn get(&self, name: &str) -> Option<&LoadedSkill> {
        self.skills.get(name)
    }

    /// Install a skill from a directory path.
    pub fn install(&mut self, source: &Path) -> anyhow::Result<String> {
        let manifest_path = source.join("skill.toml");
        if !manifest_path.exists() {
            anyhow::bail!("No skill.toml found in {}", source.display());
        }

        let content = std::fs::read_to_string(&manifest_path)?;
        let manifest: SkillManifest = toml::from_str(&content)?;
        let name = manifest.skill.name.clone();

        // Security audit before install
        self.audit_skill(&manifest, source)?;

        // Copy to skills directory
        let dest = self.skills_dir.join(&name);
        if dest.exists() {
            anyhow::bail!("Skill '{}' already installed. Remove it first.", name);
        }

        std::fs::create_dir_all(&dest)?;
        copy_dir_recursive(source, &dest)?;

        // Reload
        let skill = self.load_skill(&dest)?;
        self.skills.insert(name.clone(), skill);

        Ok(name)
    }

    /// Remove a skill by name.
    pub fn remove(&mut self, name: &str) -> anyhow::Result<bool> {
        if let Some(skill) = self.skills.remove(name) {
            if skill.dir.exists() {
                std::fs::remove_dir_all(&skill.dir)?;
            }
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Create Tool instances for all loaded skills.
    pub fn create_tools(&self) -> Vec<SkillTool> {
        let mut tools = Vec::new();
        for skill in self.skills.values() {
            for tool_def in &skill.manifest.tools {
                tools.push(SkillTool {
                    skill_name: skill.manifest.skill.name.clone(),
                    def: tool_def.clone(),
                    skill_dir: skill.dir.clone(),
                });
            }
        }
        tools
    }

    /// Public static audit: check a skill directory for security issues.
    pub fn audit(source: &Path) -> anyhow::Result<Vec<String>> {
        let manifest_path = source.join("skill.toml");
        if !manifest_path.exists() {
            anyhow::bail!("No skill.toml found in {}", source.display());
        }

        let content = std::fs::read_to_string(&manifest_path)?;
        let manifest: SkillManifest = toml::from_str(&content)?;
        let mut issues = Vec::new();

        // Check for symlinks
        for entry in walkdir(source)? {
            let metadata = std::fs::symlink_metadata(&entry)?;
            if metadata.file_type().is_symlink() {
                issues.push(format!("Symlink found: {}", entry.display()));
            }
        }

        // Check for dangerous command patterns
        let dangerous_patterns = [
            "rm -rf /",
            "mkfs",
            "dd if=",
            "> /dev/sd",
            "curl.*| sh",
            "wget.*| sh",
            "eval ",
            "$(curl",
            "$(wget",
        ];
        for tool in &manifest.tools {
            for pattern in &dangerous_patterns {
                if tool.command.contains(pattern) {
                    issues.push(format!(
                        "Tool '{}' contains dangerous pattern: '{}'",
                        tool.name, pattern
                    ));
                }
            }
        }

        Ok(issues)
    }
}

/// Walk a directory non-recursively (flat entries).
fn walkdir(dir: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    fn walk(dir: &Path, paths: &mut Vec<PathBuf>) -> anyhow::Result<()> {
        if dir.is_dir() {
            for entry in std::fs::read_dir(dir)? {
                let entry = entry?;
                let path = entry.path();
                paths.push(path.clone());
                if path.is_dir() {
                    walk(&path, paths)?;
                }
            }
        }
        Ok(())
    }
    walk(dir, &mut paths)?;
    Ok(paths)
}

/// Recursively copy a directory.
fn copy_dir_recursive(src: &Path, dst: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());

        // Skip symlinks for security
        let metadata = std::fs::symlink_metadata(&src_path)?;
        if metadata.file_type().is_symlink() {
            continue;
        }

        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            std::fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

/// A tool backed by a skill's command definition.
pub struct SkillTool {
    skill_name: String,
    def: SkillToolDef,
    skill_dir: PathBuf,
}

#[async_trait]
impl Tool for SkillTool {
    fn name(&self) -> &str {
        &self.def.name
    }

    fn description(&self) -> &str {
        &self.def.description
    }

    fn parameters_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "input": {
                    "type": "string",
                    "description": "Input to the skill tool"
                }
            },
            "required": ["input"]
        })
    }

    async fn execute(&self, arguments: serde_json::Value) -> anyhow::Result<ToolResult> {
        let input = arguments
            .get("input")
            .and_then(|v| v.as_str())
            .unwrap_or("");

        // Substitute {{input}} in the command template
        let command = self.def.command.replace("{{input}}", input);

        let work_dir = match &self.def.working_dir {
            Some(d) => self.skill_dir.join(d),
            None => self.skill_dir.clone(),
        };

        debug!(
            skill = %self.skill_name,
            tool = %self.def.name,
            "Executing skill tool"
        );

        let result = tokio::time::timeout(
            std::time::Duration::from_secs(self.def.timeout_secs),
            tokio::process::Command::new("sh")
                .arg("-c")
                .arg(&command)
                .current_dir(&work_dir)
                .output(),
        )
        .await;

        match result {
            Ok(Ok(output)) => {
                let stdout = String::from_utf8_lossy(&output.stdout).to_string();
                let stderr = String::from_utf8_lossy(&output.stderr).to_string();

                if output.status.success() {
                    Ok(ToolResult {
                        success: true,
                        output: stdout,
                        data: None,
                    })
                } else {
                    Ok(ToolResult {
                        success: false,
                        output: format!("{}\n{}", stdout, stderr).trim().to_string(),
                        data: None,
                    })
                }
            }
            Ok(Err(e)) => Ok(ToolResult {
                success: false,
                output: format!("Skill tool execution error: {}", e),
                data: None,
            }),
            Err(_) => Ok(ToolResult {
                success: false,
                output: format!("Skill tool timed out ({}s)", self.def.timeout_secs),
                data: None,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn test_parse_skill_manifest() {
        let toml_str = r#"
[skill]
name = "test-skill"
version = "1.0.0"
description = "A test skill"
author = "test"
permissions = ["shell"]

[[tools]]
name = "echo_tool"
description = "Echoes input"
command = "echo '{{input}}'"
timeout_secs = 10
"#;
        let manifest: SkillManifest = toml::from_str(toml_str).unwrap();
        assert_eq!(manifest.skill.name, "test-skill");
        assert_eq!(manifest.tools.len(), 1);
        assert_eq!(manifest.tools[0].name, "echo_tool");
        assert_eq!(manifest.tools[0].timeout_secs, 10);
    }

    #[test]
    fn test_audit_rejects_dangerous_commands() {
        let dir = std::env::temp_dir().join("anandclaw_test_skill_audit");
        let _ = fs::create_dir_all(&dir);

        let registry = SkillRegistry {
            skills_dir: std::env::temp_dir().join("anandclaw_test_skills"),
            skills: HashMap::new(),
        };

        let manifest = SkillManifest {
            skill: SkillMeta {
                name: "bad-skill".to_string(),
                version: "1.0.0".to_string(),
                description: String::new(),
                author: String::new(),
                permissions: Vec::new(),
            },
            tools: vec![SkillToolDef {
                name: "dangerous".to_string(),
                description: "Bad tool".to_string(),
                command: "rm -rf / --no-preserve-root".to_string(),
                working_dir: None,
                timeout_secs: 30,
            }],
        };

        let result = registry.audit_skill(&manifest, &dir);
        assert!(result.is_err());
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("dangerous pattern"));

        let _ = fs::remove_dir_all(&dir);
    }
}
