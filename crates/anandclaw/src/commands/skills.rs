use anandclaw_core::config::AppConfig;
use anandclaw_tools::skills::SkillRegistry;

/// Install a skill from a directory path.
pub async fn install(config: &AppConfig, path: &str) -> anyhow::Result<()> {
    let mut registry = SkillRegistry::new(&config.data_dir())?;
    let name = registry.install(std::path::Path::new(path))?;
    println!("Skill installed: {}", name);
    Ok(())
}

/// List all installed skills.
pub async fn list(config: &AppConfig) -> anyhow::Result<()> {
    let registry = SkillRegistry::new(&config.data_dir())?;
    let skills = registry.list();

    if skills.is_empty() {
        println!("No skills installed.");
        println!("Install skills with: anandclaw skills install <path>");
        return Ok(());
    }

    println!("{:<20} {:<10} DESCRIPTION", "NAME", "VERSION");
    println!("{}", "-".repeat(60));
    for skill in &skills {
        println!(
            "{:<20} {:<10} {}",
            skill.manifest.skill.name,
            skill.manifest.skill.version,
            skill.manifest.skill.description
        );
        for tool in &skill.manifest.tools {
            println!("  └─ tool: {} — {}", tool.name, tool.description);
        }
    }
    println!("\n{} skill(s) installed.", skills.len());
    Ok(())
}

/// Remove a skill by name.
pub async fn remove(config: &AppConfig, name: &str) -> anyhow::Result<()> {
    let mut registry = SkillRegistry::new(&config.data_dir())?;
    registry.remove(name)?;
    println!("Skill removed: {}", name);
    Ok(())
}

/// Audit a skill directory for security issues.
pub async fn audit(_config: &AppConfig, path: &str) -> anyhow::Result<()> {
    let issues = SkillRegistry::audit(std::path::Path::new(path))?;
    if issues.is_empty() {
        println!("✓ No security issues found.");
    } else {
        println!("⚠ Security issues found:");
        for issue in &issues {
            println!("  - {}", issue);
        }
        std::process::exit(1);
    }
    Ok(())
}
