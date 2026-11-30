use rog_aura_core::model::{
    CaseLayout, CaseNodeKind, CaseOverrides, DeviceSyncMode, RgbColor, SpatialDirection,
    UnifiedEffect,
};
use rog_aura_core::profiles::{LightingProfile, ProfileStore};

#[test]
fn default_profile_store_has_expected_presets() {
    let store = ProfileStore::default();
    assert_eq!(store.active_profile, "По умолчанию");
    assert!(store.profiles.len() >= 4);

    let active = store.active();
    assert_eq!(active.name, "По умолчанию");
    assert_eq!(active.effect, UnifiedEffect::Rainbow);
    assert_eq!(active.brightness, 100);
}

#[test]
fn profile_store_serializes_and_deserializes_cleanly() {
    let mut store = ProfileStore::default();

    // Customize active profile with specific spatial layout and component override
    {
        let act = store.active_mut();
        act.effect = UnifiedEffect::Comet;
        act.color = RgbColor::new(0x00, 0xE5, 0xFF);
        act.hue = 185;
        act.saturation = 90;
        act.brightness = 75;
        act.speed = 65;
        act.smoothness = 92;
        act.spatial_dir = SpatialDirection::LeftToRight;

        // Turn GPU override to Custom and RAM to Off
        let ov_gpu = act.case_overrides.get_mut(CaseNodeKind::Gpu);
        ov_gpu.mode = DeviceSyncMode::Custom;
        ov_gpu.effect = UnifiedEffect::Voltage;
        ov_gpu.set_from_hsv(340, 95, 80);

        let ov_ram = act.case_overrides.get_mut(CaseNodeKind::Ram);
        ov_ram.mode = DeviceSyncMode::Off;
    }

    let json = serde_json::to_string_pretty(&store).expect("Failed to serialize ProfileStore");
    assert!(json.contains("По умолчанию"));
    assert!(json.contains("Comet"));
    assert!(json.contains("LeftToRight"));

    let mut restored: ProfileStore =
        serde_json::from_str(&json).expect("Failed to deserialize ProfileStore");
    for p in &mut restored.profiles {
        p.ensure_labels();
    }

    assert_eq!(restored.active_profile, "По умолчанию");
    let res_act = restored.active();
    assert_eq!(res_act.effect, UnifiedEffect::Comet);
    assert_eq!(res_act.color, RgbColor::new(0x00, 0xE5, 0xFF));
    assert_eq!(res_act.spatial_dir, SpatialDirection::LeftToRight);

    let gpu_ov = res_act.case_overrides.get(CaseNodeKind::Gpu);
    assert_eq!(gpu_ov.mode, DeviceSyncMode::Custom);
    assert_eq!(gpu_ov.effect, UnifiedEffect::Voltage);

    let ram_ov = res_act.case_overrides.get(CaseNodeKind::Ram);
    assert_eq!(ram_ov.mode, DeviceSyncMode::Off);
}

#[test]
fn switching_profiles_updates_active_reference() {
    let mut store = ProfileStore::default();
    assert!(store.switch_to("ROG Красный").is_some());
    assert_eq!(store.active_profile, "ROG Красный");
    assert_eq!(store.active().name, "ROG Красный");
    assert_eq!(store.active().effect, UnifiedEffect::Static);
}

#[test]
fn profile_creation_and_deletion_work_correctly() {
    let mut store = ProfileStore::default();
    let initial_count = store.profiles.len();

    let custom = LightingProfile {
        name: "Мой Спектр".to_string(),
        effect: UnifiedEffect::Prism,
        color: RgbColor::new(0x10, 0xB9, 0x81),
        hue: 160,
        saturation: 85,
        brightness: 90,
        speed: 40,
        smoothness: 80,
        spatial_dir: SpatialDirection::RadialOut,
        case_layout: CaseLayout::atx_preset(),
        case_overrides: CaseOverrides::default(),
    };

    // Creating new profile sets it active
    store
        .create_profile("Мой Спектр".to_string(), custom)
        .expect("Failed to create profile");
    assert_eq!(store.profiles.len(), initial_count + 1);
    assert_eq!(store.active_profile, "Мой Спектр");
    assert_eq!(store.active().effect, UnifiedEffect::Prism);

    // Duplicate name rejected
    let dup_err = store.create_profile("Мой Спектр".to_string(), LightingProfile::default_preset());
    assert!(dup_err.is_err());

    // Deleting active switches to another valid profile
    store
        .delete_profile("Мой Спектр")
        .expect("Failed to delete profile");
    assert_eq!(store.profiles.len(), initial_count);
    assert_ne!(store.active_profile, "Мой Спектр");
}
