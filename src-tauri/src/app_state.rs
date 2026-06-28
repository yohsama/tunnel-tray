use crate::{config, models::AppConfig, tunnel::TunnelManager};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct AppState {
    pub manager: Arc<TunnelManager>,
    config: Arc<Mutex<AppConfig>>,
}

impl AppState {
    pub fn new() -> Self {
        let config = config::load_config().unwrap_or_default();
        Self {
            manager: Arc::new(TunnelManager::default()),
            config: Arc::new(Mutex::new(config)),
        }
    }

    pub fn current_config(&self) -> AppConfig {
        self.config
            .lock()
            .map(|config| config.clone())
            .unwrap_or_default()
    }

    pub fn reload_config(&self) -> Result<AppConfig, String> {
        let config = config::load_config()?;
        self.set_config(config.clone());
        Ok(config)
    }

    pub fn set_config(&self, config: AppConfig) {
        if let Ok(mut current) = self.config.lock() {
            *current = config;
        }
    }
}
