//! `keyala-agent`: pair a local coding agent with Keyala, then serve it over MCP (stdio).
//! Every call still needs the person's approval on their phone. Design: docs/keyala-for-agents.md §14.
mod core;
mod mcp;

use crate::core::*;
use serde_json::{json, Value};
use std::io::{BufRead, IsTerminal};
use std::time::Duration;

const DEFAULT_SERVER: &str = "https://app.keyala.io";

const USAGE: &str = "keyala-agent — call an AI vendor through Keyala; you approve each call on your phone

usage:
  keyala-agent pair --vendor <openai|openrouter|gemini|xai> [--server URL] [--label TEXT]
  keyala-agent status
  keyala-agent mcp        (started by Claude Code or Codex, not by hand)

The server defaults to https://app.keyala.io; pass --server https://staging.keyala.io for staging.";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        Some("pair") => pair(&args[1..]),
        Some("status") => status(),
        Some("mcp") => {
            mcp::serve();
            Ok(())
        }
        Some("--version") => {
            println!("keyala-agent {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    };
    if let Err(e) = r {
        eprintln!("keyala-agent: {e}");
        std::process::exit(1);
    }
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

/// Account, vendor and key of a grant, for the person to check.
pub fn describe(g: &Value) -> String {
    let key = match g["key"].as_object() {
        Some(k) => format!("{} (…{})", k["name"].as_str().unwrap_or("?"), k["last4"].as_str().unwrap_or("?")),
        None => "—".into(),
    };
    let models: Vec<&str> = g["models"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    format!(
        "  account  {}\n  vendor   {}\n  key      {key}\n  models   {}\n  label    {}\n  expires  {}",
        g["account"].as_str().unwrap_or("?"),
        g["vendor"].as_str().unwrap_or("?"),
        models.join(", "),
        g["client_label"].as_str().unwrap_or("?"),
        g["expires_at"].as_str().unwrap_or("?"),
    )
}

fn pair(args: &[String]) -> Res<()> {
    // A speed bump against an agent running this through its shell; the real guarantee is the phone approval.
    if !std::io::stdin().is_terminal() || !std::io::stderr().is_terminal() {
        return Err("pair must be run by you in an interactive terminal".into());
    }
    let vendor = flag(args, "--vendor").ok_or("missing --vendor (openai, openrouter, gemini or xai)")?;
    let server = check_server(&flag(args, "--server").unwrap_or_else(|| DEFAULT_SERVER.into()))?;
    let label = flag(args, "--label").unwrap_or_else(|| "keyala-agent".into());

    let anon = Api::new(&server, None);
    let body = json!({"vendor": vendor, "client_label": label}).to_string();
    let r = anon.send("POST", "/v1/agent/connect", Some(body.as_bytes()), &[])?;
    if r.status != 200 {
        return Err(format!("could not start pairing: {}", r.err_text()));
    }
    let code = r.body["connect_code"].as_str().ok_or("no connect_code")?.to_string();
    let secret = r.body["connect_secret"].as_str().ok_or("no connect_secret")?.to_string();
    eprintln!(
        "\nOpen Keyala on your phone and enter this code (valid 10 minutes):\n\n    {code}\n\nor open {}\n\nWaiting for approval…",
        r.body["connect_url"].as_str().unwrap_or("")
    );

    let claim = Api::new(&server, Some(secret));
    let token = loop {
        std::thread::sleep(Duration::from_secs(2));
        let r = match claim.get(&format!("/v1/connect/{code}")) {
            Ok(r) => r,
            Err(_) => continue,
        };
        match (r.status, r.body["status"].as_str(), r.body["grant_token"].as_str()) {
            (200, Some("pending"), _) => continue,
            (200, Some("approved"), Some(t)) => break t.to_string(),
            (200, Some("approved"), None) => return Err("this code was already claimed; pair again".into()),
            (200, Some(s), _) => return Err(format!("pairing {s}")),
            _ => return Err(format!("pairing failed: {}", r.err_text())),
        }
    };

    let g = Api::new(&server, Some(token.clone())).get("/v1/agent/grant")?;
    if g.status != 200 {
        return Err(format!("could not read the new connection: {}", g.err_text()));
    }
    eprintln!("\nApproved. Check that this is your account and key:\n\n{}\n", describe(&g.body));
    eprint!("Press Enter to save this connection, or type n to cancel: ");
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).map_err(|e| e.to_string())?;
    if !line.trim().is_empty() {
        return Err("cancelled; nothing saved. Revoke this connection in Keyala on your phone.".into());
    }
    store_token(&server, &token)?;
    save_config(&Config {
        server,
        grant_id: g.body["grant_id"].as_str().unwrap_or("").into(),
        vendor: g.body["vendor"].as_str().unwrap_or(&vendor).into(),
    })?;
    eprintln!("Saved. Claude Code or Codex can now use the keyala MCP server.");
    Ok(())
}

fn status() -> Res<()> {
    print_update_notice();
    let c = load_config().ok_or("not paired; run keyala-agent pair")?;
    let token = load_token(&c.server).ok_or("no saved token; run keyala-agent pair")?;
    let g = Api::new(&c.server, Some(token)).get("/v1/agent/grant")?;
    if g.status != 200 {
        return Err(format!("{}: {}", c.server, g.err_text()));
    }
    println!("{}\n{}", c.server, describe(&g.body));
    for e in unresolved(&c) {
        println!("  unresolved call: operation {} request {} ({})", e["op"], e["request_id"], e["status"]);
    }
    Ok(())
}

/// Release tags look like `keyala-agent-v0.1.0`; the rest of the repo's releases are ignored.
const RELEASES: &str = "/repos/iamjoseph331/Keyala/releases?per_page=30";

/// `status` only (never `mcp`): tells the person when a newer release exists. Silent on any failure.
fn print_update_notice() {
    let Ok(r) = Api::new("https://api.github.com", None).get(RELEASES) else { return };
    let latest = r.body.as_array().into_iter().flatten().find_map(|rel| {
        let draft_or_pre = rel["draft"].as_bool() == Some(true) || rel["prerelease"].as_bool() == Some(true);
        rel["tag_name"].as_str()?.strip_prefix("keyala-agent-v").filter(|_| !draft_or_pre).map(str::to_string)
    });
    if let Some(v) = latest.filter(|v| newer(v, env!("CARGO_PKG_VERSION"))) {
        println!("keyala-agent {v} is available (you have {}): brew upgrade --cask keyala-agent\n", env!("CARGO_PKG_VERSION"));
    }
}

fn newer(a: &str, b: &str) -> bool {
    let parse = |s: &str| s.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    parse(a) > parse(b)
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_compare() {
        assert!(super::newer("0.1.10", "0.1.9") && super::newer("1.0.0", "0.9.9"));
        assert!(!super::newer("0.1.0", "0.1.0") && !super::newer("0.0.9", "0.1.0"));
    }
}
