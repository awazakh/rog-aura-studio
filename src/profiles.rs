//! Lighting profiles management and persistence.
//!
//! Provides saving, loading, creating, and switching of lighting profiles,
//! storing the active profile state in `%LOCALAPPDATA%\RogAuraStudio\profiles.json`.

#![forbid(unsafe_code)]

use std::path::PathBuf;
use serde::{Deserialize, Serialize};
use crate::model::{
    CaseLayout, CaseOverrides, RgbColor, SpatialDirection, UnifiedEffect,
};

/// A complete lighting configuration profile.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct LightingProfile {
    pub name: String,
    pub effect: UnifiedEffect,
    pub color: RgbColor,
    pub hue: u16,
    pub saturation: u8,
    pub brightness: u8,
    pub speed: u8,
    pub smoothness: u8,
    pub spatial_dir: SpatialDirection,
    pub case_layout: CaseLayout,
    pub case_overrides: CaseOverrides,
}

impl LightingProfile {
    /// Default factory preset: Dynamic 2D Rainbow across all components.
    #[must_use]
    pub fn default_preset() -> Self {
        Self {
            name: "По умолчанию".to_string(),
            effect: UnifiedEffect::Rainbow,
            color: RgbColor::new(0xFF, 0x00, 0x00),
            hue: 0,
            saturation: 100,
            brightness: 100,
            speed: 50,
            smoothness: 85,
            spatial_dir: SpatialDirection::TopToBottom,
            case_layout: CaseLayout::atx_preset(),
            case_overrides: CaseOverrides::default(),
        }
    }

    /// Signature ASUS ROG Crimson Red static theme.
    #[must_use]
    pub fn rog_red_preset() -> Self {
        Self {
            name: "ROG Красный".to_string(),
            effect: UnifiedEffect::Static,
            color: RgbColor::new(0xE1, 0x1D, 0x48),
            hue: 347,
            saturation: 87,
            brightness: 88,
            speed: 50,
            smoothness: 85,
            spatial_dir: SpatialDirection::TopToBottom,
            case_layout: CaseLayout::atx_preset(),
            case_overrides: CaseOverrides::default(),
        }
    }

    /// Neon Cyberpunk style with cyan and magenta spatial gradients.
    #[must_use]
    pub fn cyberpunk_preset() -> Self {
        Self {
            name: "Киберпанк".to_string(),
            effect: UnifiedEffect::Twilight,
            color: RgbColor::new(0x06, 0xB6, 0xD4),
            hue: 187,
            saturation: 96,
            brightness: 83,
            speed: 60,
            smoothness: 90,
            spatial_dir: SpatialDirection::LeftToRight,
            case_layout: CaseLayout::atx_preset(),
            case_overrides: CaseOverrides::default(),
        }
    }

    /// Subtle amber breathing profile at gentle 25% brightness for night sessions.
    #[must_use]
    pub fn night_preset() -> Self {
        Self {
            name: "Ночной".to_string(),
            effect: UnifiedEffect::Breathing,
            color: RgbColor::new(0xF5, 0x9E, 0x0B),
            hue: 37,
            saturation: 95,
            brightness: 25,
            speed: 25,
            smoothness: 85,
            spatial_dir: SpatialDirection::TopToBottom,
            case_layout: CaseLayout::atx_preset(),
            case_overrides: CaseOverrides::default(),
        }
    }

    /// Ensures all case layout nodes have Russian label pointers restored.
    pub fn ensure_labels(&mut self) {
        self.case_layout.ensure_labels();
    }
}

/// Persistent store holding the collection of lighting profiles and the active profile name.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ProfileStore {
    pub active_profile: String,
    pub profiles: Vec<LightingProfile>,
}

impl Default for ProfileStore {
    fn default() -> Self {
        Self {
            active_profile: "По умолчанию".to_string(),
            profiles: vec![
                LightingProfile::default_preset(),
                LightingProfile::rog_red_preset(),
                LightingProfile::cyberpunk_preset(),
                LightingProfile::night_preset(),
            ],
        }
    }
}

impl ProfileStore {
    /// Returns `%LOCALAPPDATA%\RogAuraStudio` base directory.
    #[must_use]
    pub fn storage_dir() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("RogAuraStudio");
        let _ = std::fs::create_dir_all(&base);
        base
    }

    /// Full path to `profiles.json`.
    #[must_use]
    pub fn storage_path() -> PathBuf {
        Self::storage_dir().join("profiles.json")
    }

    /// Loads profiles from disk or initializes defaults if not present or corrupt.
    #[must_use]
    pub fn load() -> Self {
        let path = Self::storage_path();
        if path.exists() {
            if let Ok(content) = std::fs::read_to_string(&path) {
                if let Ok(mut store) = serde_json::from_str::<Self>(&content) {
                    if !store.profiles.is_empty() {
                        for p in &mut store.profiles {
                            p.ensure_labels();
                        }
                        if !store.profiles.iter().any(|p| p.name == store.active_profile) {
                            store.active_profile = store.profiles[0].name.clone();
                        }
                        return store;
                    }
                }
            }
        }

        let store = Self::default();
        let _ = store.save();
        store
    }

    /// Atomically persists profile store to disk as indented JSON.
    pub fn save(&self) -> Result<(), String> {
        let path = Self::storage_path();
        let tmp = path.with_extension("tmp");
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Ошибка сериализации профилей: {e}"))?;

        std::fs::write(&tmp, &json).map_err(|e| format!("Ошибка записи во временный файл: {e}"))?;
        if std::fs::rename(&tmp, &path).is_err() {
            std::fs::write(&path, &json).map_err(|e| format!("Ошибка сохранения профилей: {e}"))?;
            let _ = std::fs::remove_file(&tmp);
        }
        Ok(())
    }

    /// Returns a reference to the active profile.
    #[must_use]
    pub fn active(&self) -> &LightingProfile {
        self.profiles
            .iter()
            .find(|p| p.name == self.active_profile)
            .unwrap_or(&self.profiles[0])
    }

    /// Returns a mutable reference to the active profile.
    pub fn active_mut(&mut self) -> &mut LightingProfile {
        let active_name = self.active_profile.clone();
        if let Some(idx) = self.profiles.iter().position(|p| p.name == active_name) {
            &mut self.profiles[idx]
        } else {
            &mut self.profiles[0]
        }
    }

    /// Switches the active profile by name and automatically persists to disk.
    pub fn switch_to(&mut self, name: &str) -> Option<&LightingProfile> {
        if self.profiles.iter().any(|p| p.name == name) {
            self.active_profile = name.to_string();
            let _ = self.save();
            Some(self.active())
        } else {
            None
        }
    }

    /// Updates the active profile's configuration and persists to disk.
    pub fn update_active(&mut self, mut updated: LightingProfile) {
        updated.name = self.active_profile.clone();
        updated.ensure_labels();
        if let Some(idx) = self.profiles.iter().position(|p| p.name == self.active_profile) {
            self.profiles[idx] = updated;
        } else {
            self.profiles.push(updated);
        }
        let _ = self.save();
    }

    /// Creates a new profile with the given name based on `from` and sets it as active.
    pub fn create_profile(&mut self, name: String, mut from: LightingProfile) -> Result<(), String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Имя профиля не может быть пустым".to_string());
        }
        if self.profiles.iter().any(|p| p.name.eq_ignore_ascii_case(trimmed)) {
            return Err(format!("Профиль с именем «{}» уже существует", trimmed));
        }

        from.name = trimmed.to_string();
        from.ensure_labels();
        self.profiles.push(from);
        self.active_profile = trimmed.to_string();
        self.save()
    }

    /// Deletes a profile by name. Fails if only one profile remains.
    pub fn delete_profile(&mut self, name: &str) -> Result<(), String> {
        if self.profiles.len() <= 1 {
            return Err("Нельзя удалить единственный профиль подсветки".to_string());
        }

        let before = self.profiles.len();
        self.profiles.retain(|p| p.name != name);
        if self.profiles.len() == before {
            return Err(format!("Профиль «{}» не найден", name));
        }

        if self.active_profile == name {
            self.active_profile = self.profiles[0].name.clone();
        }
        self.save()
    }
}
