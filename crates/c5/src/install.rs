//! `c5 install`: writes the harness integrations that are embedded in the binary.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use c5_core::env::{display_path, expand_tilde};
use clap::Subcommand;

const MARKETPLACE: &str = include_str!("../../../integrations/claude/.claude-plugin/marketplace.json");
const PLUGIN: &str = include_str!("../../../integrations/claude/c5/.claude-plugin/plugin.json");
const HOOKS: &str = include_str!("../../../integrations/claude/c5/hooks/hooks.json");
const HOOK_SH: &str = include_str!("../../../integrations/claude/c5/hooks/c5-hook.sh");
const README: &str = include_str!("../../../integrations/claude/c5/README.md");
const SKILL: &str = include_str!("../../../integrations/claude/c5/skills/c5/SKILL.md");
const INIT_CMD: &str = include_str!("../../../integrations/claude/c5/commands/init.md");
const AGENTS_MD: &str = include_str!("../../../integrations/agents-md/c5.md");

const BEGIN: &str = "<!-- c5:begin -->";
const END: &str = "<!-- c5:end -->";

#[derive(Subcommand)]
pub enum InstallCmd {
    /// Write the Claude Code plugin (a local marketplace) and print the commands that add it.
    Claude {
        /// Where to write it. Default: ~/.c5/integrations/claude.
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Show c5 in Claude Code's status line (project, focus, what needs you) by adding `statusLine` to its
    /// settings. Leaves an existing status line alone and says how to add c5 to it.
    Statusline {
        /// Default: ~/.claude/settings.json.
        #[arg(long)]
        settings: Option<PathBuf>,
    },
    /// Add or update the c5 section of an AGENTS.md (Codex and other agents that read one).
    AgentsMd {
        /// Default: ~/.codex/AGENTS.md (Codex's global instructions).
        #[arg(long)]
        file: Option<PathBuf>,
        /// Only print the section.
        #[arg(long)]
        print: bool,
    },
}

fn write(path: &Path, content: &str) -> Result<()> {
    if let Some(d) = path.parent() {
        fs::create_dir_all(d).with_context(|| format!("creating {}", d.display()))?;
    }
    fs::write(path, content).with_context(|| format!("writing {}", path.display()))
}

/// Adds a `statusLine` entry running `command` to the text of a Claude Code settings file, keeping the rest of
/// the file as written. `Err` holds the command of a status line that is already there.
fn add_statusline(text: &str, command: &str) -> Result<std::result::Result<String, String>> {
    let text = if text.trim().is_empty() { "{}" } else { text };
    let parsed: serde_json::Value = serde_json::from_str(text).context("the settings file is not valid JSON")?;
    let obj = parsed.as_object().context("the settings file is not a JSON object")?;
    if let Some(existing) = obj.get("statusLine") {
        let cmd = existing.get("command").and_then(|c| c.as_str()).unwrap_or("").to_string();
        return Ok(Err(cmd));
    }
    let end = text.rfind('}').context("the settings file is not a JSON object")?;
    let head = text[..end].trim_end();
    let comma = if head.ends_with('{') { "" } else { "," };
    let entry = serde_json::json!({ "type": "command", "command": command });
    let entry = serde_json::to_string_pretty(&entry)?.replace('\n', "\n  ");
    let out = format!("{head}{comma}\n  \"statusLine\": {entry}\n{}", &text[end..]);
    serde_json::from_str::<serde_json::Value>(&out).context("could not add statusLine cleanly")?;
    Ok(Ok(out))
}

/// Replaces the marked c5 section of `text`, or appends it.
pub fn upsert_section(text: &str, section: &str) -> String {
    let section = section.trim_end();
    if let (Some(b), Some(e)) = (text.find(BEGIN), text.find(END))
        && b < e
    {
        return format!("{}{section}{}", &text[..b], &text[e + END.len()..]);
    }
    let mut out = text.trim_end().to_string();
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    out.push_str(section);
    out.push('\n');
    out
}

pub fn run(env: &c5_core::Env, cmd: InstallCmd) -> Result<()> {
    match cmd {
        InstallCmd::Claude { dir } => {
            let dir = dir.unwrap_or_else(|| env.integrations_dir().join("claude"));
            write(&dir.join(".claude-plugin/marketplace.json"), MARKETPLACE)?;
            let p = dir.join("c5");
            write(&p.join(".claude-plugin/plugin.json"), PLUGIN)?;
            write(&p.join("hooks/hooks.json"), HOOKS)?;
            write(&p.join("hooks/c5-hook.sh"), HOOK_SH)?;
            write(&p.join("skills/c5/SKILL.md"), SKILL)?;
            write(&p.join("commands/init.md"), INIT_CMD)?;
            write(&p.join("README.md"), README)?;
            let shown = display_path(&dir);
            println!("Wrote the c5 Claude Code plugin to {shown}\n");
            println!("Add it from a shell:");
            println!("  claude plugin marketplace add {}", dir.display());
            println!("  claude plugin install c5@c5\n");
            println!("or inside Claude Code: /plugin marketplace add {shown}, then /plugin install c5@c5");
            println!("Re-run `c5 install claude` after upgrading c5, then `claude plugin marketplace update c5`.");
            println!("Then run /c5:init in a project folder to set it up.");
            println!("Optional: `c5 install statusline` shows the project and what needs you under the prompt.");
        }
        InstallCmd::Statusline { settings } => {
            let file = settings.unwrap_or_else(|| expand_tilde("~/.claude/settings.json"));
            let exe = std::env::current_exe().context("finding the c5 binary")?;
            let command = format!("'{}' hook claude statusline", exe.display());
            let existing = fs::read_to_string(&file).unwrap_or_default();
            match add_statusline(&existing, &command).with_context(|| display_path(&file))? {
                Ok(updated) => {
                    if !existing.is_empty() {
                        write(&file.with_extension("json.bak"), &existing)?;
                    }
                    write(&file, &updated)?;
                    println!("Added the c5 status line to {}", display_path(&file));
                    println!(
                        "It shows in new Claude Code sessions. Remove `statusLine` from that file to turn it off."
                    );
                }
                Err(cmd) if cmd.contains("statusline") && cmd.contains("c5") => {
                    println!("{} already shows the c5 status line", display_path(&file));
                }
                Err(cmd) => {
                    println!("{} already has a status line, so it was left alone:\n  {cmd}", display_path(&file));
                    println!("To show c5 in it, have that script run `c5 hook claude statusline` with the same input");
                    println!("(Claude Code's JSON on stdin) and print its line next to yours.");
                }
            }
        }
        InstallCmd::AgentsMd { file, print } => {
            if print {
                print!("{AGENTS_MD}");
                return Ok(());
            }
            let file = file.unwrap_or_else(|| expand_tilde("~/.codex/AGENTS.md"));
            let existing = fs::read_to_string(&file).unwrap_or_default();
            let updated = upsert_section(&existing, AGENTS_MD);
            if updated == existing {
                println!("{} already has the current c5 section", display_path(&file));
            } else {
                write(&file, &updated)?;
                println!("Updated the c5 section in {}", display_path(&file));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_is_appended_then_replaced() {
        let once = upsert_section("# Mine\n", AGENTS_MD);
        assert!(once.starts_with("# Mine\n\n<!-- c5:begin -->"));
        assert_eq!(upsert_section(&once, AGENTS_MD), once);
        let edited = once.replace("First thing in every session", "OLD");
        let fixed = upsert_section(&edited, AGENTS_MD);
        assert_eq!(fixed, once);
    }

    #[test]
    fn statusline_is_added_and_existing_ones_are_kept() {
        let cmd = "c5 hook claude statusline";
        let empty = add_statusline("", cmd).unwrap().unwrap();
        let v: serde_json::Value = serde_json::from_str(&empty).unwrap();
        assert_eq!(v["statusLine"]["command"], cmd);

        let mine = "{\n  \"theme\": \"dark\",\n  \"model\": \"opus\"\n}\n";
        let added = add_statusline(mine, cmd).unwrap().unwrap();
        assert!(added.starts_with("{\n  \"theme\": \"dark\",\n  \"model\": \"opus\",\n  \"statusLine\": {"));
        assert!(added.ends_with("}\n"));

        let theirs = "{ \"statusLine\": { \"type\": \"command\", \"command\": \"~/bin/line.sh\" } }";
        assert_eq!(add_statusline(theirs, cmd).unwrap(), Err("~/bin/line.sh".to_string()));
        assert!(add_statusline("not json", cmd).is_err());
    }

    #[test]
    fn embedded_json_is_valid() {
        for j in [MARKETPLACE, PLUGIN, HOOKS] {
            serde_json::from_str::<serde_json::Value>(j).unwrap();
        }
    }
}
