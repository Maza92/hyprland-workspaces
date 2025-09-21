use anyhow::{Context, Result};
use flexi_logger::{FileSpec, Logger};
use hyprland::data::{Monitors, Workspace, Workspaces};
use hyprland::event_listener::EventListener;
use hyprland::shared::{HyprData, HyprDataActive};
use log;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

const HELP: &str = "\
hyprland-workspaces: a multi monitor aware hyprland workspaces json widget generator for eww.

USAGE:
  hyprland-workspaces [OPTIONS] MONITOR

FLAGS:
  -h, --help            Prints help information
  -c, --config PATH     Use custom config file (default: ~/.config/hyprland/workspaces.toml)
  --no-config           Disable config file loading

ARGS:
  <MONITOR>             Monitor to track windows/workspaces on
                        Use ALL to track all monitors
                        Use _ to track all monitors with monitor info
";

#[derive(Debug, Deserialize, Clone)]
struct Config {
    #[serde(rename = "workspace")]
    workspaces: Vec<WorkspaceRule>,
}

#[derive(Debug, Deserialize, Clone)]
struct WorkspaceRule {
    name: String,
    icon: String,
    #[serde(default)]
    image: Option<String>,
}

#[derive(Serialize, Debug)]
struct WorkspaceCustom {
    pub name: String,
    pub id: i32,
    pub active: bool,
    pub on_screen: bool,
    pub class: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
}

#[derive(Serialize)]
struct MonitorCustom {
    pub name: String,
    pub workspaces: Vec<WorkspaceCustom>,
}

struct AppState {
    monitor: String,
    workspace_rules: HashMap<String, WorkspaceRule>,
}

impl AppState {
    fn new(monitor: String, config_path: Option<PathBuf>) -> Result<Self> {
        let workspace_rules = if let Some(path) = config_path {
            load_config(&path)?
        } else {
            // Try default config location
            let default_path = get_default_config_path()?;
            if default_path.exists() {
                log::info!("Loading config from: {:?}", default_path);
                load_config(&default_path).unwrap_or_else(|e| {
                    log::warn!("Failed to load config: {}. Using defaults.", e);
                    HashMap::new()
                })
            } else {
                log::info!("No config file found at {:?}. Using defaults.", default_path);
                HashMap::new()
            }
        };

        Ok(Self {
            monitor,
            workspace_rules,
        })
    }
}

fn get_default_config_path() -> Result<PathBuf> {
    let mut path = dirs::config_dir()
        .context("Failed to get config directory")?;
    path.push("hyprland");
    path.push("workspaces.toml");
    Ok(path)
}

fn load_config(path: &PathBuf) -> Result<HashMap<String, WorkspaceRule>> {
    let contents = fs::read_to_string(path)
        .with_context(|| format!("Failed to read config file: {:?}", path))?;
    
    let config: Config = toml::from_str(&contents)
        .with_context(|| format!("Failed to parse TOML config: {:?}", path))?;
    
    // Convert to HashMap for O(1) lookups
    let mut rules_map = HashMap::new();
    for rule in config.workspaces {
        // Validate image path if provided
        if let Some(ref image_path) = rule.image {
            let path = PathBuf::from(image_path);
            if !path.exists() {
                log::warn!("Image path does not exist: {}", image_path);
            }
        }
        rules_map.insert(rule.name.clone(), rule);
    }
    
    log::info!("Loaded {} workspace rules", rules_map.len());
    Ok(rules_map)
}

fn get_workspace_windows(monitor: &str, rules: &HashMap<String, WorkspaceRule>) -> Result<Vec<WorkspaceCustom>> {
    // Get all workspaces
    let mut workspaces: Vec<_> = Workspaces::get()
        .map_err(|e| anyhow::anyhow!("Failed to get workspaces: {}", e))?
        .into_iter()
        .collect();
    workspaces.sort_by_key(|w| w.id);

    // Get active workspace
    let active_workspace_id: i32 = if monitor == "ALL" || monitor == "_" {
        Workspace::get_active()
            .map_err(|e| anyhow::anyhow!("Failed to get active workspace: {}", e))?
            .id
    } else {
        Monitors::get()
            .map_err(|e| anyhow::anyhow!("Failed to get monitors: {}", e))?
            .into_iter()
            .find(|m| m.name == monitor)
            .ok_or_else(|| {
                log::error!("No monitor found with name: {}", monitor);
                anyhow::anyhow!("No monitor found: {}", monitor)
            })?
            .active_workspace
            .id
    };
    
    // Get active monitor name
    let active_monitor_name = Monitors::get()
        .map_err(|e| anyhow::anyhow!("Failed to get monitors: {}", e))?
        .into_iter()
        .find(|m| m.focused)
        .ok_or_else(|| {
            log::error!("No active monitor found.");
            anyhow::anyhow!("No active monitor found")
        })?
        .name;
    
    let on_screen_workspaces: Vec<i32> = Monitors::get()
        .map_err(|e| anyhow::anyhow!("Failed to get monitors: {}", e))?
        .into_iter()
        .map(|m| m.active_workspace.id)
        .collect();
    
    let mut out_workspaces: Vec<WorkspaceCustom> = Vec::new();

    for workspace in workspaces
        .iter()
        .filter(|w| w.monitor == monitor || monitor == "ALL" || monitor == "_")
    {
        let on_screen = on_screen_workspaces.contains(&workspace.id);
        let mut class = format!(
            "workspace-button w{}{}",
            workspace.id,
            if on_screen { " workspace-on-screen" } else { "" }
        );
        
        let mut active = false;
        if active_workspace_id == workspace.id 
            && (active_monitor_name == monitor || monitor == "ALL" || monitor == "_") {
            class = format!("{} workspace-active wa{}", class, workspace.id);
            active = true;
        }

        // Apply workspace rule if exists
        let (display_name, image) = if let Some(rule) = rules.get(&workspace.name) {
            (rule.icon.clone(), rule.image.clone())
        } else {
            (workspace.name.clone(), None)
        };

        let ws = WorkspaceCustom {
            name: display_name,
            id: workspace.id,
            active,
            on_screen,
            class,
            image,
        };
        out_workspaces.push(ws);
    }
    
    Ok(out_workspaces)
}

fn get_all_advanced(rules: &HashMap<String, WorkspaceRule>) -> Result<Vec<MonitorCustom>> {
    let monitors = Monitors::get()
        .map_err(|e| anyhow::anyhow!("Failed to get monitors: {}", e))?;
    
    let mut out_monitors: Vec<MonitorCustom> = Vec::new();
    for m in monitors {
        let workspaces = get_workspace_windows(&m.name, rules)?;
        let mc = MonitorCustom {
            name: m.name,
            workspaces,
        };
        out_monitors.push(mc);
    }
    Ok(out_monitors)
}

fn output(state: &AppState) {
    if state.monitor == "_" {
        let result = get_all_advanced(&state.workspace_rules)
            .unwrap_or_else(|err| {
                log::error!("Advanced get failed: {}", err);
                Vec::new()
            });
        println!("{}", json!(result).to_string());
    } else {
        let result = get_workspace_windows(&state.monitor, &state.workspace_rules)
            .unwrap_or_else(|err| {
                log::error!("Basic get failed: {}", err);
                Vec::new()
            });
        println!("{}", json!(result).to_string());
    }
}

fn parse_args() -> Result<(String, Option<PathBuf>, bool)> {
    let args: Vec<String> = env::args().collect();
    
    if args.len() < 2 || args[1] == "-h" || args[1] == "--help" {
        println!("{}", HELP);
        std::process::exit(0);
    }
    
    let mut monitor = String::new();
    let mut config_path = None;
    let mut use_config = true;
    let mut i = 1;
    
    while i < args.len() {
        match args[i].as_str() {
            "-c" | "--config" => {
                if i + 1 >= args.len() {
                    anyhow::bail!("--config requires a path argument");
                }
                config_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--no-config" => {
                use_config = false;
                i += 1;
            }
            _ => {
                if monitor.is_empty() {
                    monitor = args[i].clone();
                } else {
                    anyhow::bail!("Unexpected argument: {}", args[i]);
                }
                i += 1;
            }
        }
    }
    
    if monitor.is_empty() {
        anyhow::bail!("Monitor argument is required");
    }
    
    Ok((monitor, if use_config { config_path } else { Some(PathBuf::new()) }, use_config))
}

fn main() -> Result<()> {
    // Parse command line arguments
    let (monitor, config_path, use_config) = parse_args()?;
    
    // Initialize logger
    let _logger = Logger::try_with_str("info")
        .context("Failed to initialize logger")?
        .log_to_file(
            FileSpec::default()
                .directory("/tmp")
                .basename("hyprland-workspaces"),
        )
        .start()
        .context("Failed to start logger")?;
    
    // Validate monitor
    let monitors = Monitors::get()
        .context("Unable to get monitors")?;
    
    if !monitors.iter().any(|m| {
        m.name == monitor || monitor == "ALL" || monitor == "_"
    }) {
        log::error!("Unable to find monitor: {}", monitor);
        anyhow::bail!("Monitor not found: {}", monitor);
    }
    
    // Create application state
    let state = Arc::new(AppState::new(
        monitor.clone(),
        if use_config { config_path } else { None }
    )?);
    
    log::info!("Started with monitor: {}", state.monitor);
    output(&state);
    
    // Create event listener
    let mut event_listener = EventListener::new();
    
    // Register all event handlers
    let events = [
        "workspace_change", "workspace_added", "workspace_destroy",
        "workspace_moved", "monitor_added", "monitor_removed",
        "window_close", "window_open", "active_monitor_change",
        "active_window_change", "fullscreen_state_change",
        "window_moved", "layer_open", "layer_closed",
        "urgent_state", "window_title_change"
    ];
    
    for event in &events {
        let state_clone = Arc::clone(&state);
        match *event {
            "workspace_change" => {
                event_listener.add_workspace_change_handler(move |_| output(&state_clone));
            }
            "workspace_added" => {
                event_listener.add_workspace_added_handler(move |_| output(&state_clone));
            }
            "workspace_destroy" => {
                event_listener.add_workspace_destroy_handler(move |_| output(&state_clone));
            }
            "workspace_moved" => {
                event_listener.add_workspace_moved_handler(move |_| output(&state_clone));
            }
            "monitor_added" => {
                event_listener.add_monitor_added_handler(move |_| output(&state_clone));
            }
            "monitor_removed" => {
                event_listener.add_monitor_removed_handler(move |_| output(&state_clone));
            }
            "window_close" => {
                event_listener.add_window_close_handler(move |_| output(&state_clone));
            }
            "window_open" => {
                event_listener.add_window_open_handler(move |_| output(&state_clone));
            }
            "active_monitor_change" => {
                event_listener.add_active_monitor_change_handler(move |_| output(&state_clone));
            }
            "active_window_change" => {
                event_listener.add_active_window_change_handler(move |_| output(&state_clone));
            }
            "fullscreen_state_change" => {
                event_listener.add_fullscreen_state_change_handler(move |_| output(&state_clone));
            }
            "window_moved" => {
                event_listener.add_window_moved_handler(move |_| output(&state_clone));
            }
            "layer_open" => {
                event_listener.add_layer_open_handler(move |_| output(&state_clone));
            }
            "layer_closed" => {
                event_listener.add_layer_closed_handler(move |_| output(&state_clone));
            }
            "urgent_state" => {
                event_listener.add_urgent_state_handler(move |_| output(&state_clone));
            }
            "window_title_change" => {
                event_listener.add_window_title_change_handler(move |_| output(&state_clone));
            }
            _ => {}
        }
    }
    
    event_listener.start_listener()
        .map_err(|e| anyhow::anyhow!("Event listener failed: {}", e))
}
