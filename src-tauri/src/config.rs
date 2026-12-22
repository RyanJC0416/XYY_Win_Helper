use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const APP_NAME: &str = "XYY_Win_Helper";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Default GitHub repository for release update checks (can be overridden in Settings).
pub const DEFAULT_GITHUB_REPO: &str = "RyanJC0416/XYY_Win_Helper";
pub const DEFAULT_RELEASE_ASSET: &str = "XYY_Win_Helper_win64.zip";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    // Workspace & Unity
    pub unity_project_path: String,
    pub unity_editor_binary: String,

    // Perforce
    pub p4_binary: String,
    pub p4_port: String,
    pub p4_client: String,
    pub p4_user: String,
    pub p4_password: String,
    pub default_changelist: String,

    // Launcher (Windows native)
    pub launcher_storage_root: String,
    pub launcher_branch: String,
    pub launcher_auto_clean_others: bool,
    pub launcher_unity_gfx: String,
    pub launcher_window_mode: String,
    pub launcher_extra_args: String,

    // UI & Updates
    pub dark_mode: bool,
    pub github_repo: String,
    pub github_token: String,

    // Python override (optional; empty = auto-detect bundled python/python.exe -> PATH)
    pub python_binary: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            unity_project_path: String::new(),
            unity_editor_binary: String::new(),
            p4_binary: String::new(),
            p4_port: String::new(),
            p4_client: String::new(),
            p4_user: String::new(),
            p4_password: String::new(),
            default_changelist: String::new(),
            launcher_storage_root: String::new(),
            launcher_branch: "trunk".to_string(),
            launcher_auto_clean_others: true,
            launcher_unity_gfx: "auto".to_string(),
            launcher_window_mode: "900p".to_string(),
            launcher_extra_args: String::new(),
            dark_mode: false,
            github_repo: DEFAULT_GITHUB_REPO.to_string(),
            github_token: String::new(),
            python_binary: String::new(),
        }
    }
}

impl AppConfig {
    pub fn app_data_dir() -> PathBuf {
        #[cfg(windows)]
        {
            if let Ok(appdata) = std::env::var("APPDATA") {
                if !appdata.trim().is_empty() {
                    return PathBuf::from(appdata).join(APP_NAME);
                }
            }
        }
        if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
            return PathBuf::from(home).join(".config").join(APP_NAME);
        }
        PathBuf::from(".").join(APP_NAME)
    }

    pub fn config_path() -> PathBuf {
        Self::app_data_dir().join("config.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(text) = fs::read_to_string(&path) {
            let clean = text.trim_start_matches('\u{feff}');
            if let Ok(cfg) = serde_json::from_str::<AppConfig>(clean) {
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败: {e}"))?;
        }
        let body = serde_json::to_string_pretty(self).map_err(|e| format!("序列化配置失败: {e}"))?;
        fs::write(&path, body).map_err(|e| format!("写入配置失败: {e}"))?;
        Ok(())
    }

    /// Infer workspace root from `unity_project_path` (`.../client/unity` -> `...`).
    pub fn workspace_root(&self) -> String {
        let raw = self.unity_project_path.trim();
        if raw.is_empty() {
            return String::new();
        }
        let p = Path::new(raw);
        let is_unity = p
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.eq_ignore_ascii_case("unity"))
            .unwrap_or(false);
        if is_unity {
            if let Some(parent) = p.parent() {
                let is_client = parent
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(|s| s.eq_ignore_ascii_case("client"))
                    .unwrap_or(false);
                if is_client {
                    if let Some(ws) = parent.parent() {
                        return ws.to_string_lossy().to_string();
                    }
                }
            }
        }
        raw.to_string()
    }

    pub fn unity_project_dir(&self) -> String {
        let raw = self.unity_project_path.trim();
        if raw.is_empty() {
            return String::new();
        }
        let p = Path::new(raw);
        let candidate = p.join("client").join("unity");
        if candidate.is_dir() {
            return candidate.to_string_lossy().to_string();
        }
        raw.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_root_infers_parent_of_client_unity() {
        let mut cfg = AppConfig::default();
        cfg.unity_project_path = "/work/ProjectXYY/client/unity".to_string();
        assert_eq!(cfg.workspace_root(), "/work/ProjectXYY");
    }

    #[test]
    fn config_default_has_no_hardcoded_secrets() {
        let cfg = AppConfig::default();
        assert!(cfg.p4_port.is_empty());
        assert!(cfg.p4_user.is_empty());
        assert!(cfg.p4_password.is_empty());
        assert!(cfg.unity_project_path.is_empty());
    }
}
