use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct XdgPaths {
    pub home: PathBuf,
    pub config_home: PathBuf,
    pub cache_home: PathBuf,
    pub data_home: PathBuf,
    pub state_home: PathBuf,
    pub data_dirs: Vec<PathBuf>,
    pub app_data_dir: PathBuf,
    pub backup_dir: PathBuf,
    pub db_path: PathBuf,
}

impl XdgPaths {
    pub fn detect() -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/tmp"));
        let config_home = dirs::config_dir().unwrap_or_else(|| home.join(".config"));
        let cache_home = dirs::cache_dir().unwrap_or_else(|| home.join(".cache"));
        let data_home = dirs::data_dir().unwrap_or_else(|| home.join(".local/share"));
        let state_home = dirs::state_dir().unwrap_or_else(|| home.join(".local/state"));

        let data_dirs = std::env::var_os("XDG_DATA_DIRS")
            .map(|v| std::env::split_paths(&v).collect::<Vec<_>>())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| {
                vec![
                    PathBuf::from("/usr/local/share"),
                    PathBuf::from("/usr/share"),
                ]
            });

        let app_data_dir = data_home.join("linux-uninstaller");
        let backup_dir = app_data_dir.join("backups");
        let db_path = app_data_dir.join("state.db");

        Self {
            home,
            config_home,
            cache_home,
            data_home,
            state_home,
            data_dirs,
            app_data_dir,
            backup_dir,
            db_path,
        }
    }

    pub fn desktop_entry_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = vec![
            self.data_home.join("applications"),
            PathBuf::from("/usr/local/share/applications"),
            PathBuf::from("/usr/share/applications"),
        ];
        for dir in &self.data_dirs {
            let apps = dir.join("applications");
            if !dirs.contains(&apps) {
                dirs.push(apps);
            }
        }
        dirs
    }

    pub fn autostart_dirs(&self) -> Vec<PathBuf> {
        vec![
            self.config_home.join("autostart"),
            PathBuf::from("/etc/xdg/autostart"),
        ]
    }

    pub fn appimage_search_dirs(&self) -> Vec<PathBuf> {
        vec![
            self.home.join("Applications"),
            self.home.join(".local/bin"),
            self.home.join("Downloads"),
        ]
    }
}
