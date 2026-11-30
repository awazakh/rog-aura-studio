use proptest::prelude::*;
use rog_aura_core::backends::aura_usb::{
    decode_config_table, decode_config_table_for_firmware, decode_firmware, encode_commit,
    encode_direct_frame, encode_effect_color, encode_effect_mode, encode_set_gen1,
    AuraCodecError, AURA_MAINBOARD_CHANNEL,
};
use rog_aura_core::backends::openrgb::{parse_controller_data, OrgbError};
use rog_aura_core::model::{
    animation_cycle_secs, animation_frame_ms, eval_effect_wave, eval_spatial_color,
    translate_orgb_mode_name, CaseLayout, CaseNodeKind, CaseOverrides, DeviceSyncMode,
    OrgbDeviceKind, RgbColor, SpatialDirection, UnifiedEffect,
};

fn pkt_from_hex(hex_str: &str) -> [u8; 65] {
    let mut out = [0u8; 65];
    for (i, tok) in hex_str.split_whitespace().enumerate() {
        if i < 65 {
            out[i] = u8::from_str_radix(tok, 16).unwrap();
        }
    }
    out
}

#[test]
fn decodes_live_b650e_motherboard_packets() {
    // Exact wire responses captured from ROG STRIX B650E-E GAMING WIFI (0B05:19AF)
    let fw = pkt_from_hex("EC 02 41 55 4C 41 33 2D 41 52 33 32 2D 30 33 30 34 00");
    let cfg = pkt_from_hex(
        "EC 30 00 00 1E 9F 03 01 00 00 78 3C 00 01 00 00 78 3C 00 01 00 00 78 3C 00 00 00 00 00 00 00 03 06 02 01 F4",
    );

    assert_eq!(decode_firmware(&fw).unwrap(), "AULA3-AR32-0304");

    let channels = decode_config_table_for_firmware(&cfg, "AULA3-AR32-0304").unwrap();
    assert_eq!(channels.len(), 4);
    assert_eq!(channels[0].channel_id, AURA_MAINBOARD_CHANNEL);
    assert_eq!(channels[0].effect_channel, 3);
    assert_eq!(channels[0].effect_start_led, 0);
    assert_eq!(channels[0].effect_led_count, 3);

    assert_eq!(channels[1].channel_id, 0);
    assert_eq!(channels[1].effect_channel, 0);
    assert_eq!(channels[1].effect_start_led, 3);
    assert_eq!(channels[1].led_count, 60);
    assert_eq!(channels[1].max_leds, 120);
}

#[test]
fn encodes_aura_commands_correctly() {
    assert_eq!(&encode_set_gen1()[..5], &[0xEC, 0x52, 0x53, 0x00, 0x01]);
    assert_eq!(&encode_commit()[..3], &[0xEC, 0x3F, 0x55]);

    let mode_pkt = encode_effect_mode(3, UnifiedEffect::Breathing);
    assert_eq!(&mode_pkt[..6], &[0xEC, 0x35, 3, 0x00, 0x00, 0x02]);

    // Mainboard 3 slots starting at 0 => mask = 0x0007 (big-endian: [0x00, 0x07]) + RGB at offset 5
    let mb_col = encode_effect_color(0, 3, RgbColor::new(0xE1, 0x1D, 0x48), false);
    assert_eq!(&mb_col[..8], &[0xEC, 0x36, 0x00, 0x07, 0x00, 0xE1, 0x1D, 0x48]);

    // ARGB #1 at start_led=3, 1 slot => mask = 0x0008 + RGB at offset 5 + 3*3 = 14
    let argb_col = encode_effect_color(3, 1, RgbColor::new(0xE1, 0x1D, 0x48), false);
    assert_eq!(&argb_col[..5], &[0xEC, 0x36, 0x00, 0x08, 0x00]);
    assert_eq!(&argb_col[14..17], &[0xE1, 0x1D, 0x48]);

    let dir_pkt = encode_direct_frame(0, 0, RgbColor::new(10, 20, 30), 4, true);
    assert_eq!(&dir_pkt[..8], &[0xEC, 0x40, 0x80, 0x00, 4, 10, 20, 30]);
}

#[test]
fn parses_valid_openrgb_controller_payload() {
    let mut payload = Vec::new();
    let push_str = |buf: &mut Vec<u8>, s: &str| {
        let len = (s.len() + 1) as u16;
        buf.extend_from_slice(&len.to_le_bytes());
        buf.extend_from_slice(s.as_bytes());
        buf.push(0);
    };

    payload.extend_from_slice(&0u32.to_le_bytes()); // data_size
    payload.extend_from_slice(&1i32.to_le_bytes()); // DRAM
    push_str(&mut payload, "Kingston FURY DDR5");
    push_str(&mut payload, "Kingston");
    push_str(&mut payload, "DRAM SMBus");
    push_str(&mut payload, "1.0");
    push_str(&mut payload, "SER0");
    push_str(&mut payload, "SMBus");

    payload.extend_from_slice(&1u16.to_le_bytes()); // num_modes
    payload.extend_from_slice(&0i32.to_le_bytes()); // active_mode
    push_str(&mut payload, "Direct");
    payload.extend_from_slice(&0i32.to_le_bytes()); // value
    payload.extend_from_slice(&1u32.to_le_bytes()); // flags
    payload.extend_from_slice(&0u32.to_le_bytes()); // speed_min
    payload.extend_from_slice(&10u32.to_le_bytes()); // speed_max
    payload.extend_from_slice(&0u32.to_le_bytes()); // br_min
    payload.extend_from_slice(&100u32.to_le_bytes()); // br_max
    payload.extend_from_slice(&1u32.to_le_bytes()); // col_min
    payload.extend_from_slice(&1u32.to_le_bytes()); // col_max
    payload.extend_from_slice(&5u32.to_le_bytes()); // speed
    payload.extend_from_slice(&100u32.to_le_bytes()); // br
    payload.extend_from_slice(&0u32.to_le_bytes()); // dir
    payload.extend_from_slice(&0u32.to_le_bytes()); // col_mode
    payload.extend_from_slice(&0u16.to_le_bytes()); // mode_colors

    payload.extend_from_slice(&1u16.to_le_bytes()); // num_zones
    push_str(&mut payload, "DIMM 1");
    payload.extend_from_slice(&1i32.to_le_bytes());
    payload.extend_from_slice(&12u32.to_le_bytes());
    payload.extend_from_slice(&12u32.to_le_bytes());
    payload.extend_from_slice(&12u32.to_le_bytes());
    payload.extend_from_slice(&0u16.to_le_bytes()); // matrix_len
    payload.extend_from_slice(&0u16.to_le_bytes()); // proto_ver 4 num_segments

    payload.extend_from_slice(&0u16.to_le_bytes()); // num_leds
    payload.extend_from_slice(&1u16.to_le_bytes()); // num_colors
    payload.extend_from_slice(&[0x3B, 0x82, 0xF6, 0]);

    let dev = parse_controller_data(0, &payload, 4).unwrap();
    assert_eq!(dev.kind, OrgbDeviceKind::Dram);
    assert_eq!(dev.name, "Kingston FURY DDR5");
    assert_eq!(dev.modes.len(), 1);
    assert_eq!(dev.zones.len(), 1);
    assert_eq!(dev.current_color, RgbColor::new(0x3B, 0x82, 0xF6));
}

#[test]
fn handles_invalid_inputs_without_panics() {
    assert_eq!(decode_firmware(&[]), Err(AuraCodecError::InvalidReply("0xEC 0x02")));
    assert_eq!(decode_config_table(&[0xEC, 0x30]), Err(AuraCodecError::InvalidReply("0xEC 0x30")));
    assert!(matches!(parse_controller_data(0, &[1, 2, 3], 4), Err(OrgbError::MalformedPacket(_))));
}

proptest! {
    #[test]
    fn prop_color_scaling_monotonic(r in any::<u8>(), g in any::<u8>(), b in any::<u8>(), pct in 0u8..=100u8) {
        let orig = RgbColor::new(r, g, b);
        let scaled = orig.scaled(pct);
        prop_assert!(scaled.r <= orig.r);
        prop_assert!(scaled.g <= orig.g);
        prop_assert!(scaled.b <= orig.b);
        if pct == 0 {
            prop_assert_eq!(scaled, RgbColor::new(0, 0, 0));
        } else if pct == 100 {
            prop_assert_eq!(scaled, orig);
        }
    }

    #[test]
    fn prop_arbitrary_hid_and_orgb_never_panic(raw in proptest::collection::vec(any::<u8>(), 0..=128)) {
        let _ = decode_firmware(&raw);
        let _ = decode_config_table(&raw);
        let _ = parse_controller_data(0, &raw, 4);
    }

    #[test]
    fn prop_hsv_conversion_bounds(h in 0u16..=720u16, s in 0u8..=100u8, v in 0u8..=100u8) {
        let rgb = RgbColor::from_hsv(h, s, v);
        let (rh, rs, rv) = rgb.to_hsv();
        prop_assert!(rh < 360);
        prop_assert!(rs <= 100);
        prop_assert!(rv <= 100);
        if s == 100 && v == 100 {
            let max_ch = rgb.r.max(rgb.g).max(rgb.b);
            prop_assert_eq!(max_ch, 255);
        }
    }
}

#[test]
fn converts_primary_hsv_colors_accurately() {
    assert_eq!(RgbColor::from_hsv(0, 100, 100), RgbColor::new(255, 0, 0));
    assert_eq!(RgbColor::from_hsv(120, 100, 100), RgbColor::new(0, 255, 0));
    assert_eq!(RgbColor::from_hsv(240, 100, 100), RgbColor::new(0, 0, 255));
    assert_eq!(RgbColor::from_hsv(0, 0, 100), RgbColor::new(255, 255, 255));
    assert_eq!(RgbColor::new(255, 0, 0).to_hex(), "#FF0000");
}

#[test]
fn evaluates_speed_and_smoothness_curves() {
    assert!(animation_cycle_secs(UnifiedEffect::Breathing, 100) < animation_cycle_secs(UnifiedEffect::Breathing, 10));
    assert!(animation_frame_ms(100) < animation_frame_ms(0));

    let (_, br_low, off_low, _) = eval_effect_wave(UnifiedEffect::Breathing, RgbColor::new(255, 0, 0), 100, 0.0, 90);
    let (_, br_peak, off_peak, _) = eval_effect_wave(UnifiedEffect::Breathing, RgbColor::new(255, 0, 0), 100, 0.5, 90);
    assert!(!off_low && !off_peak);
    assert!(br_peak > br_low);
    assert_eq!(br_peak, 100);
}

#[test]
fn evaluates_all_20_spatial_effects_across_case_layout() {
    let layout = CaseLayout::atx_preset();
    assert_eq!(UnifiedEffect::ALL.len(), 20);
    assert_eq!(layout.node_for_aura_channel(0).kind, CaseNodeKind::TopArgb);
    assert_eq!(layout.node_for_aura_channel(4).kind, CaseNodeKind::Motherboard);
    assert_eq!(translate_orgb_mode_name("Twilight"), "Сумерки");
    assert_eq!(translate_orgb_mode_name("Slither"), "Змейка");
    assert_eq!(translate_orgb_mode_name("Direct"), "Прямой");

    for (eff, _) in UnifiedEffect::ALL {
        let (c_top, b_top, off_top, _) = eval_spatial_color(
            eff,
            RgbColor::new(255, 0, 0),
            100,
            0.25,
            85,
            SpatialDirection::TopToBottom,
            0.5,
            0.15,
        );
        let (c_bot, b_bot, off_bot, _) = eval_spatial_color(
            eff,
            RgbColor::new(255, 0, 0),
            100,
            0.25,
            85,
            SpatialDirection::TopToBottom,
            0.5,
            0.85,
        );
        if eff == UnifiedEffect::Off {
            assert!(off_top && off_bot);
        } else {
            assert!(!off_top || !off_bot);
            let _ = (c_top, b_top, c_bot, b_bot);
        }
    }
}

#[test]
fn resolves_per_device_case_overrides() {
    let mut ovs = CaseOverrides::default();
    let global_col = RgbColor::new(255, 0, 0);

    // Default FollowSync inherits global params
    assert_eq!(
        ovs.resolve_params(CaseNodeKind::Gpu, UnifiedEffect::Static, global_col, 90),
        (UnifiedEffect::Static, global_col, 90)
    );
    assert!(!ovs.any_animated(UnifiedEffect::Static, 90));

    // Overriding one device to Custom Rainbow turns any_animated on even under global Static
    let gpu = ovs.get_mut(CaseNodeKind::Gpu);
    gpu.mode = DeviceSyncMode::Custom;
    gpu.effect = UnifiedEffect::Rainbow;
    gpu.set_from_hsv(240, 100, 75);
    assert!(ovs.any_animated(UnifiedEffect::Static, 90));
    assert_eq!(
        ovs.resolve_params(CaseNodeKind::Gpu, UnifiedEffect::Static, global_col, 90),
        (UnifiedEffect::Rainbow, RgbColor::new(0, 0, 255), 75)
    );

    // Overriding RAM to Off forces (Off, black, 0) regardless of global effect
    ovs.get_mut(CaseNodeKind::Ram).mode = DeviceSyncMode::Off;
    assert_eq!(
        ovs.resolve_params(CaseNodeKind::Ram, UnifiedEffect::Rainbow, global_col, 100),
        (UnifiedEffect::Off, RgbColor::new(0, 0, 0), 0)
    );
}

#[test]
fn low_brightness_and_nan_phase_never_panic_on_all_effects() {
    for (eff, _) in UnifiedEffect::ALL {
        for br in 0u8..=12u8 {
            let _ = eval_spatial_color(
                eff,
                RgbColor::new(255, 0, 0),
                br,
                0.33,
                85,
                SpatialDirection::TopToBottom,
                0.5,
                0.5,
            );
            let _ = eval_spatial_color(
                eff,
                RgbColor::new(0, 255, 128),
                br,
                f32::NAN,
                10,
                SpatialDirection::RadialOut,
                0.2,
                0.8,
            );
        }
    }
}
