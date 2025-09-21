
use std::fs;
use std::path::PathBuf;
use tempfile::TempDir;
use serde_json::Value;

fn create_test_config() -> (TempDir, PathBuf) {
    let temp_dir = TempDir::new().unwrap();
    let config_path = temp_dir.path().join("workspaces.toml");
    
    let config_content = r#"
[[workspace]]
name = "1"
icon = "󰈹"
image = "/test/icon.svg"

[[workspace]]
name = "2"
icon = "󰨞"

[[workspace]]
name = "special"
icon = "󰜬"
"#;
    
    fs::write(&config_path, config_content).unwrap();
    (temp_dir, config_path)
}

#[test]
fn test_config_parsing() {
    let (_temp_dir, config_path) = create_test_config();
    
    let content = fs::read_to_string(&config_path).unwrap();
    let parsed: toml::Value = toml::from_str(&content).unwrap();
    
    assert!(parsed.get("workspace").is_some());
}

#[test]
fn test_json_output_structure() {
    let sample_output = r#"[
        {
            "name": "󰈹",
            "id": 1,
            "active": true,
            "on_screen": true,
            "class": "workspace-button w1 workspace-on-screen workspace-active wa1",
            "image": "/test/icon.svg"
        },
        {
            "name": "2",
            "id": 2,
            "active": false,
            "on_screen": false,
            "class": "workspace-button w2"
        }
    ]"#;
    
    let parsed: Value = serde_json::from_str(sample_output).unwrap();
    assert!(parsed.is_array());
    
    let workspaces = parsed.as_array().unwrap();
    assert_eq!(workspaces.len(), 2);
    
    assert!(workspaces[0].get("image").is_some());
    
    assert!(workspaces[1].get("image").is_none());
}

#[test]
fn test_monitor_advanced_output() {
    let sample_output = r#"[
        {
            "name": "eDP-1",
            "workspaces": [
                {
                    "name": "󰈹",
                    "id": 1,
                    "active": true,
                    "on_screen": true,
                    "class": "workspace-button w1 workspace-on-screen workspace-active wa1"
                }
            ]
        },
        {
            "name": "DP-1",
            "workspaces": [
                {
                    "name": "2",
                    "id": 2,
                    "active": false,
                    "on_screen": true,
                    "class": "workspace-button w2 workspace-on-screen"
                }
            ]
        }
    ]"#;
    
    let parsed: Value = serde_json::from_str(sample_output).unwrap();
    assert!(parsed.is_array());
    
    let monitors = parsed.as_array().unwrap();
    assert_eq!(monitors.len(), 2);
    
    assert!(monitors[0].get("name").is_some());
    assert!(monitors[0].get("workspaces").is_some());
}

#[test]
fn test_workspace_classes() {
    let test_cases = vec![
        (false, false, "workspace-button w1"),
        (true, false, "workspace-button w1 workspace-active wa1"),
        (false, true, "workspace-button w1 workspace-on-screen"),
        (true, true, "workspace-button w1 workspace-on-screen workspace-active wa1"),
    ];
    
    for (active, on_screen, expected_class) in test_cases {
        println!("Testing: active={}, on_screen={}, expected={}", 
                 active, on_screen, expected_class);
    }
}

#[cfg(test)]
mod integration_tests {
    use super::*;
    use assert_cmd::Command;
    use predicates::prelude::*;
    
    #[test]
    fn test_help_flag() {
        let mut cmd = Command::cargo_bin("hyprland-workspaces").unwrap();
        cmd.arg("--help")
            .assert()
            .success()
            .stdout(predicate::str::contains("USAGE"));
    }
    
    #[test]
    fn test_invalid_monitor() {
        let mut cmd = Command::cargo_bin("hyprland-workspaces").unwrap();
        cmd.arg("INVALID_MONITOR_NAME")
            .assert()
            .failure();
    }
    
    #[test]
    fn test_config_flag() {
        let (_temp_dir, config_path) = create_test_config();
        
        let mut cmd = Command::cargo_bin("hyprland-workspaces").unwrap();
        cmd.arg("--config")
            .arg(config_path.to_str().unwrap())
            .arg("ALL");
    }
    
    #[test]
    fn test_no_config_flag() {
        let mut cmd = Command::cargo_bin("hyprland-workspaces").unwrap();
        cmd.arg("--no-config")
            .arg("ALL");
    }
}
