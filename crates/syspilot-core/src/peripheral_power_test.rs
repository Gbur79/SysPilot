use super::*;
use std::collections::VecDeque;
use std::os::unix::fs::symlink;
use tempfile::TempDir;

fn make_razer_resp(
    status: u8,
    tx: u8,
    data_size: u8,
    cmd_class: u8,
    cmd_id: u8,
    args: &[u8],
) -> [u8; RAZER_REPORT_LEN] {
    let mut frame = [0u8; RAZER_REPORT_LEN];
    frame[0] = status;
    frame[1] = tx;
    frame[5] = data_size;
    frame[6] = cmd_class;
    frame[7] = cmd_id;
    let copy_len = args.len().min(80);
    frame[8..8 + copy_len].copy_from_slice(&args[..copy_len]);
    frame[88] = compute_razer_crc(&frame);
    frame
}

struct MockTransport {
    responses: VecDeque<std::io::Result<[u8; RAZER_REPORT_LEN]>>,
    requests: Vec<[u8; RAZER_REPORT_LEN]>,
}

impl MockTransport {
    fn new(responses: Vec<std::io::Result<[u8; RAZER_REPORT_LEN]>>) -> Self {
        Self {
            responses: responses.into(),
            requests: Vec::new(),
        }
    }
}

impl RazerTransport for MockTransport {
    fn send_and_recv(
        &mut self,
        req: &[u8; RAZER_REPORT_LEN],
    ) -> std::io::Result<[u8; RAZER_REPORT_LEN]> {
        self.requests.push(*req);
        self.responses
            .pop_front()
            .unwrap_or_else(|| Err(std::io::Error::other("unexpected mock call")))
    }
}

#[test]
fn test_alert_and_tight_polling_predicates_and_formatting() {
    let p_low = PeripheralBattery {
        name: "Razer Keyboard".into(),
        kind: PeripheralKind::Keyboard,
        percentage: Some(10),
        charging: Some(false),
        online: true,
        source: PeripheralSource::RazerHidraw,
        last_seen_epoch: Some(100),
        capacity_level: None,
        low_battery_threshold_pct: None,
        idle_timer_secs: None,
        polling_hz: None,
        dpi_xy: None,
        firmware_version: None,
        shared_dongle: false,
        dongle_pid: None,
    };
    assert!(is_peripheral_low_battery(&p_low));
    assert!(is_peripheral_tight_polling_needed(std::slice::from_ref(
        &p_low
    )));

    let p_11 = PeripheralBattery {
        percentage: Some(11),
        ..p_low.clone()
    };
    assert!(!is_peripheral_low_battery(&p_11));
    assert!(is_peripheral_tight_polling_needed(&[p_11]));

    let p_15 = PeripheralBattery {
        percentage: Some(15),
        ..p_low.clone()
    };
    assert!(is_peripheral_tight_polling_needed(&[p_15]));

    let p_16 = PeripheralBattery {
        percentage: Some(16),
        ..p_low.clone()
    };
    assert!(!is_peripheral_tight_polling_needed(&[p_16]));

    let p_charging_0 = PeripheralBattery {
        percentage: Some(0),
        charging: Some(true),
        ..p_low.clone()
    };
    assert!(!is_peripheral_low_battery(&p_charging_0));
    assert!(!is_peripheral_tight_polling_needed(std::slice::from_ref(
        &p_charging_0
    )));

    let p_offline_5 = PeripheralBattery {
        percentage: Some(5),
        online: false,
        ..p_low.clone()
    };
    assert!(!is_peripheral_low_battery(&p_offline_5));
    assert!(!is_peripheral_tight_polling_needed(std::slice::from_ref(
        &p_offline_5
    )));

    let p_none = PeripheralBattery {
        percentage: None,
        ..p_low.clone()
    };
    assert!(!is_peripheral_low_battery(&p_none));

    assert_eq!(format_peripheral_tooltip_line(&[]), None);
    let formatted = format_peripheral_tooltip_line(&[
        PeripheralBattery {
            name: "Keyboard".into(),
            kind: PeripheralKind::Keyboard,
            percentage: Some(61),
            charging: Some(false),
            online: true,
            source: PeripheralSource::RazerHidraw,
            last_seen_epoch: Some(100),
            capacity_level: None,
            low_battery_threshold_pct: None,
            idle_timer_secs: None,
            polling_hz: None,
            dpi_xy: None,
            firmware_version: None,
            shared_dongle: false,
            dongle_pid: None,
        },
        PeripheralBattery {
            name: "Mouse".into(),
            kind: PeripheralKind::Mouse,
            percentage: Some(100),
            charging: Some(false),
            online: false,
            source: PeripheralSource::RazerHidraw,
            last_seen_epoch: Some(90),
            capacity_level: None,
            low_battery_threshold_pct: None,
            idle_timer_secs: None,
            polling_hz: None,
            dpi_xy: None,
            firmware_version: None,
            shared_dongle: false,
            dongle_pid: None,
        },
        p_charging_0,
        PeripheralBattery {
            name: "Pad".into(),
            kind: PeripheralKind::Gamepad,
            percentage: None,
            charging: Some(false),
            online: true,
            source: PeripheralSource::SysfsPowerSupply,
            last_seen_epoch: Some(90),
            capacity_level: None,
            low_battery_threshold_pct: None,
            idle_timer_secs: None,
            polling_hz: None,
            dpi_xy: None,
            firmware_version: None,
            shared_dongle: false,
            dongle_pid: None,
        },
        PeripheralBattery {
            name: "OldMouse".into(),
            kind: PeripheralKind::Mouse,
            percentage: None,
            charging: None,
            online: false,
            source: PeripheralSource::RazerHidraw,
            last_seen_epoch: None,
            capacity_level: None,
            low_battery_threshold_pct: None,
            idle_timer_secs: None,
            polling_hz: None,
            dpi_xy: None,
            firmware_version: None,
            shared_dongle: false,
            dongle_pid: None,
        },
        PeripheralBattery {
            name: "Plugged".into(),
            kind: PeripheralKind::Keyboard,
            percentage: None,
            charging: Some(true),
            online: true,
            source: PeripheralSource::SysfsPowerSupply,
            last_seen_epoch: None,
            capacity_level: None,
            low_battery_threshold_pct: None,
            idle_timer_secs: None,
            polling_hz: None,
            dpi_xy: None,
            firmware_version: None,
            shared_dongle: false,
            dongle_pid: None,
        },
    ])
    .unwrap();
    assert_eq!(
        formatted,
        "Peripherals: Keyboard 61%, Mouse: offline (last 100%), Razer Keyboard 0% (charging), Pad online, OldMouse: offline, Plugged charging"
    );
}

#[test]
fn test_sysfs_peripherals_scope_bounds_and_symlinks() {
    let tmp = TempDir::new().unwrap();
    let ps = tmp.path().join("sys/class/power_supply");
    fs::create_dir_all(&ps).unwrap();

    // Excluded: System scope (laptop BAT0)
    let bat0 = ps.join("BAT0");
    fs::create_dir_all(&bat0).unwrap();
    fs::write(bat0.join("scope"), "System\n").unwrap();
    fs::write(bat0.join("capacity"), "5\n").unwrap();
    fs::write(bat0.join("status"), "Discharging\n").unwrap();

    // Excluded: missing scope (AC)
    let ac = ps.join("AC");
    fs::create_dir_all(&ac).unwrap();
    fs::write(ac.join("online"), "1\n").unwrap();

    // Included: real sysfs-style symlinked Device directory (Logitech Mouse)
    let backing_mouse = tmp
        .path()
        .join("sys/devices/hidpp/power_supply/hidpp_battery_0");
    fs::create_dir_all(&backing_mouse).unwrap();
    fs::write(backing_mouse.join("scope"), "Device\n").unwrap();
    fs::write(backing_mouse.join("capacity"), "0\n").unwrap();
    fs::write(backing_mouse.join("status"), "Discharging\n").unwrap();
    fs::write(backing_mouse.join("model_name"), "MX Master 3S\n").unwrap();
    fs::write(backing_mouse.join("type"), "Battery\n").unwrap();
    symlink(
        "../../devices/hidpp/power_supply/hidpp_battery_0",
        ps.join("hidpp_battery_0"),
    )
    .unwrap();

    // Included: Charging at 100% Keyboard
    let kbd = ps.join("hid-kbd");
    fs::create_dir_all(&kbd).unwrap();
    fs::write(kbd.join("scope"), "Device\n").unwrap();
    fs::write(kbd.join("capacity"), "100\n").unwrap();
    fs::write(kbd.join("status"), "Charging\n").unwrap();
    fs::write(kbd.join("type"), "Keyboard\n").unwrap();

    // Invalid capacity 101 -> percentage None, online false
    let bad_cap = ps.join("hid-pad");
    fs::create_dir_all(&bad_cap).unwrap();
    fs::write(bad_cap.join("scope"), "Device\n").unwrap();
    fs::write(bad_cap.join("capacity"), "101\n").unwrap();
    fs::write(bad_cap.join("model_name"), "Xbox Controller\n").unwrap();

    // Explicit offline via online=0
    let offline_online = ps.join("hid-off-online");
    fs::create_dir_all(&offline_online).unwrap();
    fs::write(offline_online.join("scope"), "Device\n").unwrap();
    fs::write(offline_online.join("capacity"), "55\n").unwrap();
    fs::write(offline_online.join("online"), "0\n").unwrap();
    fs::write(offline_online.join("present"), "1\n").unwrap();

    // Explicit offline via present=0
    let offline_present = ps.join("hid-off-present");
    fs::create_dir_all(&offline_present).unwrap();
    fs::write(offline_present.join("scope"), "Device\n").unwrap();
    fs::write(offline_present.join("capacity"), "65\n").unwrap();
    fs::write(offline_present.join("online"), "1\n").unwrap();
    fs::write(offline_present.join("present"), "0\n").unwrap();

    // Symlinked scope file must be rejected by read_bounded_regular_file
    let sym_dev = ps.join("sym-dev");
    fs::create_dir_all(&sym_dev).unwrap();
    fs::write(tmp.path().join("scope_target"), "Device\n").unwrap();
    symlink(tmp.path().join("scope_target"), sym_dev.join("scope")).unwrap();
    fs::write(sym_dev.join("capacity"), "50\n").unwrap();

    let devices = read_sysfs_peripherals_at_epoch(tmp.path(), 1_700_000_000);
    assert_eq!(devices.len(), 5);

    let off_online = devices.iter().find(|d| d.name == "hid-off-online").unwrap();
    assert!(!off_online.online);
    assert_eq!(off_online.percentage, Some(55));
    assert_eq!(off_online.last_seen_epoch, None);

    let off_present = devices
        .iter()
        .find(|d| d.name == "hid-off-present")
        .unwrap();
    assert!(!off_present.online);
    assert_eq!(off_present.percentage, Some(65));
    assert_eq!(off_present.last_seen_epoch, None);

    let pad = devices
        .iter()
        .find(|d| d.name == "Xbox Controller")
        .unwrap();
    assert_eq!(pad.kind, PeripheralKind::Gamepad);
    assert_eq!(pad.percentage, None);
    assert!(!pad.online);

    let kbd_dev = devices.iter().find(|d| d.name == "hid-kbd").unwrap();
    assert_eq!(kbd_dev.kind, PeripheralKind::Keyboard);
    assert_eq!(kbd_dev.percentage, Some(100));
    assert_eq!(kbd_dev.charging, Some(true));
    assert!(kbd_dev.online);

    let mouse = devices.iter().find(|d| d.name == "MX Master 3S").unwrap();
    assert_eq!(mouse.kind, PeripheralKind::Mouse);
    assert_eq!(mouse.percentage, Some(0));
    assert_eq!(mouse.charging, Some(false));
    assert!(mouse.online);
    assert!(is_peripheral_low_battery(mouse));
}

#[test]
fn test_razer_frame_crc_and_parsers() {
    assert_eq!(HIDIOCSFEATURE_91, 0xc05b_4806);
    assert_eq!(HIDIOCGFEATURE_91, 0xc05b_4807);

    let req = build_razer_report(0x9f, 0x16, 0x00, 0x82);
    assert_eq!(req[1], 0x9f);
    assert_eq!(req[5], 0x16);
    assert_eq!(req[6], 0x00);
    assert_eq!(req[7], 0x82);
    assert_eq!(req[88], 0x94);
    assert_eq!(compute_razer_crc(&req), 0x94);

    let mut boundary_frame = [0xffu8; RAZER_REPORT_LEN];
    boundary_frame[2..88].fill(0);
    boundary_frame[2] = 0x01;
    boundary_frame[87] = 0x02;
    assert_eq!(compute_razer_crc(&boundary_frame), 0x03);

    let serial_resp = make_razer_resp(0x02, 0x9f, 0x16, 0x00, 0x82, b"PM2505F65600067\0");
    assert_eq!(
        parse_razer_serial(&serial_resp, 0x9f).unwrap(),
        "PM2505F65600067"
    );

    let mut bad_crc = serial_resp;
    bad_crc[88] ^= 0xff;
    assert_eq!(
        parse_razer_serial(&bad_crc, 0x9f),
        Err(RazerResponseError::BadCrc)
    );

    let wrong_tx = make_razer_resp(0x02, 0x1f, 0x16, 0x00, 0x82, b"PM2505F65600067");
    assert_eq!(
        parse_razer_serial(&wrong_tx, 0x9f),
        Err(RazerResponseError::HeaderMismatch)
    );

    let wrong_class = make_razer_resp(0x02, 0x9f, 0x16, 0x07, 0x82, b"PM2505F65600067");
    assert_eq!(
        parse_razer_serial(&wrong_class, 0x9f),
        Err(RazerResponseError::HeaderMismatch)
    );

    let wrong_id = make_razer_resp(0x02, 0x9f, 0x16, 0x00, 0x80, b"PM2505F65600067");
    assert_eq!(
        parse_razer_serial(&wrong_id, 0x9f),
        Err(RazerResponseError::HeaderMismatch)
    );

    let busy = make_razer_resp(0x01, 0x9f, 0x16, 0x00, 0x82, b"");
    assert_eq!(
        parse_razer_serial(&busy, 0x9f),
        Err(RazerResponseError::Busy)
    );

    let timeout = make_razer_resp(0x04, 0x9f, 0x16, 0x00, 0x82, b"");
    assert_eq!(
        parse_razer_serial(&timeout, 0x9f),
        Err(RazerResponseError::Timeout)
    );

    let failed = make_razer_resp(0x03, 0x9f, 0x16, 0x00, 0x82, b"");
    assert_eq!(
        parse_razer_serial(&failed, 0x9f),
        Err(RazerResponseError::CommandFailed(0x03))
    );

    let empty_serial = make_razer_resp(0x02, 0x9f, 0x16, 0x00, 0x82, b"\0\0");
    assert_eq!(
        parse_razer_serial(&empty_serial, 0x9f),
        Err(RazerResponseError::EmptyOrInvalidSerial)
    );

    let batt_0 = make_razer_resp(0x02, 0x1f, 0x02, 0x07, 0x80, &[0x00, 0]);
    let batt_156 = make_razer_resp(0x02, 0x1f, 0x02, 0x07, 0x80, &[0x00, 156]);
    let batt_255 = make_razer_resp(0x02, 0x1f, 0x02, 0x07, 0x80, &[0x00, 255]);
    assert_eq!(parse_razer_battery(&batt_0, 0x1f).unwrap(), 0);
    assert_eq!(parse_razer_battery(&batt_156, 0x1f).unwrap(), 61);
    assert_eq!(parse_razer_battery(&batt_255, 0x1f).unwrap(), 100);

    let chg_false = make_razer_resp(0x02, 0x1f, 0x02, 0x07, 0x84, &[0x00, 0]);
    let chg_true = make_razer_resp(0x02, 0x1f, 0x02, 0x07, 0x84, &[0x00, 1]);
    assert!(!parse_razer_charging(&chg_false, 0x1f).unwrap());
    assert!(parse_razer_charging(&chg_true, 0x1f).unwrap());
}

#[test]
fn test_razer_probe_retry_dedup_and_lkg_offline() {
    let mut lkg = BTreeMap::new();
    // Poll 1: Keyboard busy once then succeeds (raw=0 && charging=false -> 0% alert!);
    // Mouse succeeds (raw=255 -> 100%), even though GET_CHARGING fails once then succeeds
    let mut transport1 = MockTransport::new(vec![
        Ok(make_razer_resp(0x01, 0x9f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(
            0x02,
            0x9f,
            0x16,
            0x00,
            0x82,
            b"PM2505F65600067",
        )),
        Ok(make_razer_resp(0x02, 0x9f, 0x02, 0x07, 0x80, &[0x00, 0])),
        Ok(make_razer_resp(0x02, 0x9f, 0x02, 0x07, 0x84, &[0x00, 0])),
        Ok(make_razer_resp(0x02, 0x9f, 0x01, 0x07, 0x82, &[0xff])),
        Ok(make_razer_resp(0x02, 0x9f, 0x02, 0x07, 0x83, &[0x03, 0x84])),
        Ok(make_razer_resp(0x02, 0x9f, 0x01, 0x00, 0x85, &[0x01])),
        Ok(make_razer_resp(0x02, 0x9f, 0x02, 0x00, 0x81, &[0x01, 0x05])),
        Ok(make_razer_resp(
            0x02,
            0x1f,
            0x16,
            0x00,
            0x82,
            b"TESTMOUSE000001",
        )),
        Ok(make_razer_resp(0x02, 0x1f, 0x02, 0x07, 0x80, &[0x00, 255])),
        Ok(make_razer_resp(0x02, 0x1f, 0x02, 0x07, 0x84, &[0x00, 1])),
        Ok(make_razer_resp(0x02, 0x1f, 0x01, 0x07, 0x82, &[0x55])),
        Ok(make_razer_resp(0x02, 0x1f, 0x02, 0x07, 0x83, &[0x01, 0x2c])),
        Ok(make_razer_resp(0x02, 0x1f, 0x01, 0x00, 0x85, &[0x02])),
        Ok(make_razer_resp(
            0x02,
            0x1f,
            0x07,
            0x04,
            0x85,
            &[0x00, 0x03, 0x20, 0x03, 0x20, 0x00, 0x00],
        )),
        Ok(make_razer_resp(0x02, 0x1f, 0x02, 0x00, 0x81, &[0x02, 0x01])),
    ]);
    let res1 = probe_razer_slots_with_transport(
        &mut transport1,
        0x1532,
        0x0290,
        1000,
        Duration::ZERO,
        &mut lkg,
    );
    assert_eq!(res1.len(), 2);
    assert!(res1[0].online);
    assert_eq!(res1[0].percentage, Some(0));
    assert_eq!(res1[0].charging, Some(false));
    assert_eq!(res1[0].low_battery_threshold_pct, None);
    assert_eq!(res1[0].idle_timer_secs, Some(900));
    assert!(is_peripheral_low_battery(&res1[0]));
    assert!(res1[1].online);
    assert_eq!(res1[1].percentage, Some(100));
    assert_eq!(res1[1].capacity_level, Some(PeripheralCapacityLevel::Full));
    assert_eq!(res1[1].charging, Some(true));
    assert_eq!(res1[1].low_battery_threshold_pct, Some(33));
    assert_eq!(res1[1].idle_timer_secs, Some(300));
    assert!(!is_peripheral_low_battery(&res1[1]));

    // Poll 2: Mouse is switched off (status=0x01 for all 3 attempts) -> LKG offline (last 100%),
    // Keyboard serial responds with duplicate serial on mouse? No, keyboard stays online (raw=0, charging=true)
    let mut transport2 = MockTransport::new(vec![
        Ok(make_razer_resp(
            0x02,
            0x9f,
            0x16,
            0x00,
            0x82,
            b"PM2505F65600067",
        )),
        Ok(make_razer_resp(0x02, 0x9f, 0x02, 0x07, 0x80, &[0x00, 0])),
        Ok(make_razer_resp(0x02, 0x9f, 0x02, 0x07, 0x84, &[0x00, 1])),
        Ok(make_razer_resp(0x02, 0x9f, 0x01, 0x07, 0x82, &[0xff])),
        Ok(make_razer_resp(0x02, 0x9f, 0x02, 0x07, 0x83, &[0x03, 0x84])),
        Ok(make_razer_resp(0x02, 0x9f, 0x01, 0x00, 0x85, &[0x01])),
        Ok(make_razer_resp(0x02, 0x9f, 0x02, 0x00, 0x81, &[0x01, 0x05])),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
    ]);
    let res2 = probe_razer_slots_with_transport(
        &mut transport2,
        0x1532,
        0x0290,
        2000,
        Duration::ZERO,
        &mut lkg,
    );
    assert_eq!(res2.len(), 2);
    assert!(res2[0].online);
    assert_eq!(res2[0].charging, Some(true));
    assert!(!is_peripheral_low_battery(&res2[0]));
    assert!(!res2[1].online);
    assert_eq!(res2[1].percentage, Some(100));
    assert_eq!(res2[1].last_seen_epoch, Some(1000));
    assert!(!is_peripheral_low_battery(&res2[1]));

    // Poll 3: Duplicate serial across slots is deduplicated; empty serial with raw=255 stays offline
    let mut lkg_empty = BTreeMap::new();
    let mut transport3 = MockTransport::new(vec![
        Ok(make_razer_resp(0x02, 0x9f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x02, 0x1f, 0x16, 0x00, 0x82, b"SAME_SER")),
        Ok(make_razer_resp(0x02, 0x1f, 0x02, 0x07, 0x80, &[0x00, 255])),
        Ok(make_razer_resp(0x02, 0x1f, 0x02, 0x07, 0x84, &[0x00, 0])),
    ]);
    let res3 = probe_razer_slots_with_transport(
        &mut transport3,
        0x1532,
        0x0290,
        3000,
        Duration::ZERO,
        &mut lkg_empty,
    );
    assert_eq!(res3.len(), 1);
    assert_eq!(res3[0].kind, PeripheralKind::Mouse);
    assert_eq!(res3[0].percentage, Some(100));
}

#[test]
fn test_hidraw_discovery_filters_keyboard_interfaces_and_non_char_dev() {
    let tmp = TempDir::new().unwrap();
    let hidraw_cls = tmp.path().join("sys/class/hidraw");
    let dev_dir = tmp.path().join("dev");
    fs::create_dir_all(&hidraw_cls).unwrap();
    fs::create_dir_all(&dev_dir).unwrap();

    // Interface 00 (keyboard input) MUST be excluded
    let usb_if0 = tmp.path().join("sys/devices/usb/2-6:1.0");
    let hid_if0 = usb_if0.join("0003:1532:0290.0001");
    fs::create_dir_all(&hid_if0).unwrap();
    fs::write(usb_if0.join("bInterfaceNumber"), "00\n").unwrap();
    fs::write(usb_if0.join("bInterfaceProtocol"), "01\n").unwrap();
    fs::write(hid_if0.join("uevent"), "HID_ID=0003:00001532:00000290\n").unwrap();
    fs::create_dir_all(hidraw_cls.join("hidraw0")).unwrap();
    symlink(&hid_if0, hidraw_cls.join("hidraw0/device")).unwrap();

    // Interface 02 with protocol 01 MUST be excluded
    let usb_if2_bad = tmp.path().join("sys/devices/usb/2-6:1.9");
    let hid_if2_bad = usb_if2_bad.join("0003:1532:0290.0009");
    fs::create_dir_all(&hid_if2_bad).unwrap();
    fs::write(usb_if2_bad.join("bInterfaceNumber"), "02\n").unwrap();
    fs::write(usb_if2_bad.join("bInterfaceProtocol"), "01\n").unwrap();
    fs::write(
        hid_if2_bad.join("uevent"),
        "HID_ID=0003:00001532:00000290\n",
    )
    .unwrap();
    fs::create_dir_all(hidraw_cls.join("hidraw1")).unwrap();
    symlink(&hid_if2_bad, hidraw_cls.join("hidraw1/device")).unwrap();

    // Valid control interface 02 / protocol 02 (1532:0290)
    let usb_if2 = tmp.path().join("sys/devices/usb/2-6:1.2");
    let hid_if2 = usb_if2.join("0003:1532:0290.0003");
    fs::create_dir_all(&hid_if2).unwrap();
    fs::write(usb_if2.join("bInterfaceNumber"), "02\n").unwrap();
    fs::write(usb_if2.join("bInterfaceProtocol"), "02\n").unwrap();
    fs::write(hid_if2.join("uevent"), "HID_ID=0003:00001532:00000290\n").unwrap();
    fs::create_dir_all(hidraw_cls.join("hidraw2")).unwrap();
    symlink(&hid_if2, hidraw_cls.join("hidraw2/device")).unwrap();

    // Unsupported PID on Razer VID (1532:9999) MUST be excluded
    let usb_bad_pid = tmp.path().join("sys/devices/usb/2-6:1.3");
    let hid_bad_pid = usb_bad_pid.join("0003:1532:9999.0004");
    fs::create_dir_all(&hid_bad_pid).unwrap();
    fs::write(usb_bad_pid.join("bInterfaceNumber"), "02\n").unwrap();
    fs::write(usb_bad_pid.join("bInterfaceProtocol"), "02\n").unwrap();
    fs::write(
        hid_bad_pid.join("uevent"),
        "HID_ID=0003:00001532:00009999\n",
    )
    .unwrap();
    fs::create_dir_all(hidraw_cls.join("hidraw3")).unwrap();
    symlink(&hid_bad_pid, hidraw_cls.join("hidraw3/device")).unwrap();

    // Non-Razer VID with matching PID (046d:0290) MUST be excluded
    let usb_bad_vid = tmp.path().join("sys/devices/usb/2-6:1.4");
    let hid_bad_vid = usb_bad_vid.join("0003:046D:0290.0005");
    fs::create_dir_all(&hid_bad_vid).unwrap();
    fs::write(usb_bad_vid.join("bInterfaceNumber"), "02\n").unwrap();
    fs::write(usb_bad_vid.join("bInterfaceProtocol"), "02\n").unwrap();
    fs::write(
        hid_bad_vid.join("uevent"),
        "HID_ID=0003:0000046D:00000290\n",
    )
    .unwrap();
    fs::create_dir_all(hidraw_cls.join("hidraw4")).unwrap();
    symlink(&hid_bad_vid, hidraw_cls.join("hidraw4/device")).unwrap();

    let nodes = discover_razer_control_hidraw_nodes(tmp.path(), tmp.path());
    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[0].0, 0x1532);
    assert_eq!(nodes[0].1, 0x0290);
    assert_eq!(nodes[0].2, dev_dir.join("hidraw2"));

    // Regular file at /dev/hidraw2 must be rejected as non-char device (fail-soft)
    fs::write(dev_dir.join("hidraw2"), b"not-char").unwrap();
    assert!(open_hidraw_char_device(&dev_dir.join("hidraw2")).is_err());
    assert!(open_hidraw_char_device(Path::new("/dev/null")).is_ok());

    let mut lkg = BTreeMap::new();
    let lock_path = tmp.path().join("run/razer.lock");
    let probed = probe_razer_hyperspeed_at(tmp.path(), tmp.path(), &lock_path, &mut lkg);
    assert_eq!(probed, Some(Vec::new()));

    // Contended flock must return None and preserve cached tier2_devices in refresh_peripherals_state_at
    assert_eq!(
        super::active_razer_flock_retry_delay(),
        Duration::from_millis(25)
    );
    struct FlockDelayResetGuard;
    impl Drop for FlockDelayResetGuard {
        fn drop(&mut self) {
            super::set_test_razer_flock_retry_delay(None);
        }
    }
    let _flock_delay_guard = FlockDelayResetGuard;
    super::set_test_razer_flock_retry_delay(Some(Duration::ZERO));
    let cache_path = tmp.path().join("run/peripheral-battery.json");
    let seed = PeripheralBatteryCache {
        schema_version: 1,
        updated_epoch: 100,
        devices: vec![],
        tier1_devices: vec![],
        tier2_devices: vec![PeripheralBattery {
            name: "Razer Mouse".into(),
            kind: PeripheralKind::Mouse,
            percentage: Some(88),
            charging: Some(true),
            online: true,
            source: PeripheralSource::RazerHidraw,
            last_seen_epoch: Some(100),
            capacity_level: None,
            low_battery_threshold_pct: None,
            idle_timer_secs: None,
            polling_hz: None,
            dpi_xy: None,
            firmware_version: None,
            shared_dongle: false,
            dongle_pid: None,
        }],
        razer_lkg: BTreeMap::new(),
    };
    write_peripheral_cache_atomic(&cache_path, &seed).unwrap();
    let _held = acquire_razer_flock_with(&lock_path, 0, Duration::ZERO).unwrap();
    assert_eq!(
        probe_razer_hyperspeed_at(tmp.path(), tmp.path(), &lock_path, &mut lkg),
        None
    );
    let mut tracker = PeripheralLinkTracker::default();
    let kept = refresh_peripherals_state_at(
        tmp.path(),
        tmp.path(),
        &cache_path,
        &lock_path,
        PeripheralRefreshMode::Full,
        &mut tracker,
    );
    assert!(!kept.escalated_full);
    assert_eq!(kept.devices.len(), 1);
    assert_eq!(kept.devices[0].percentage, Some(88));
    assert!(kept.devices[0].online);
    assert_eq!(kept.devices[0].charging, Some(true));
}

#[test]
fn test_hidraw_ioctl_exchange_and_flock_and_cache_bounds() {
    let tmp = TempDir::new().unwrap();
    let reg = tmp.path().join("reg");
    fs::write(&reg, b"x").unwrap();
    let file = fs::File::open(&reg).unwrap();
    let req = build_razer_report(0x9f, 0x16, 0x00, 0x82);

    // Real ioctl on regular file returns < 0 (ENOTTY)
    assert!(raw_hidraw_ioctl(file.as_raw_fd(), HIDIOCSFEATURE_91, std::ptr::null_mut()) < 0);
    // Real FIONREAD on pipe returns 0
    let mut fds = [0i32; 2];
    assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
    let mut avail: i32 = -1;
    let rc = raw_hidraw_ioctl(
        fds[0],
        libc::FIONREAD as libc::Ioctl,
        (&mut avail as *mut i32).cast::<u8>(),
    );
    unsafe {
        libc::close(fds[0]);
        libc::close(fds[1]);
    }
    assert_eq!(rc, 0);
    assert_eq!(avail, 0);

    // Mock ioctl exchange tests (kills < vs <= and offset mutations)
    let mut seen_ioctls = Vec::new();
    let ok_res = hidraw_feature_exchange_with(0, &req, Duration::ZERO, |_fd, ioctl_req, buf| {
        seen_ioctls.push(ioctl_req);
        if ioctl_req == HIDIOCGFEATURE_91 {
            unsafe {
                *buf.add(1) = 0x02;
                *buf.add(2) = 0x9f;
            }
        }
        0
    })
    .unwrap();
    assert_eq!(seen_ioctls, vec![HIDIOCSFEATURE_91, HIDIOCGFEATURE_91]);
    assert_eq!(ok_res[0], 0x02);
    assert_eq!(ok_res[1], 0x9f);

    // s_rc == -1 && g_rc == 0 must still fail immediately on HIDIOCSFEATURE_91
    assert!(
        hidraw_feature_exchange_with(0, &req, Duration::ZERO, |_, r, _| {
            if r == HIDIOCSFEATURE_91 { -1 } else { 0 }
        })
        .is_err()
    );
    assert!(
        hidraw_feature_exchange_with(0, &req, Duration::ZERO, |_, r, _| {
            if r == HIDIOCGFEATURE_91 { -1 } else { 0 }
        })
        .is_err()
    );

    // Flock test: second non-blocking acquire blocks/fails while first holds lock
    let lock_path = tmp.path().join("razer-hidraw.lock");
    let lock1 = acquire_razer_flock_with(&lock_path, 1, Duration::ZERO).unwrap();
    let err = acquire_razer_flock_with(&lock_path, 1, Duration::ZERO).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::WouldBlock);
    drop(lock1);
    let _lock2 = acquire_razer_flock_with(&lock_path, 1, Duration::ZERO).unwrap();

    // Symlink lock target must fail
    let sym_lock = tmp.path().join("sym.lock");
    symlink(&lock_path, &sym_lock).unwrap();
    assert!(acquire_razer_flock_with(&sym_lock, 1, Duration::ZERO).is_err());

    // Atomic cache write + bounded read (MAX vs MAX + 1 with trailing whitespace)
    let cache_dir = tmp.path().join("run/syspilot");
    let cache_path = cache_dir.join("peripheral-battery.json");
    let cache = PeripheralBatteryCache {
        schema_version: 1,
        updated_epoch: 123,
        devices: vec![PeripheralBattery {
            name: "Kbd".into(),
            kind: PeripheralKind::Keyboard,
            percentage: Some(50),
            charging: Some(false),
            online: true,
            source: PeripheralSource::SysfsPowerSupply,
            last_seen_epoch: Some(123),
            capacity_level: None,
            low_battery_threshold_pct: None,
            idle_timer_secs: None,
            polling_hz: None,
            dpi_xy: None,
            firmware_version: None,
            shared_dongle: false,
            dongle_pid: None,
        }],
        tier1_devices: vec![],
        tier2_devices: vec![],
        razer_lkg: BTreeMap::new(),
    };
    write_peripheral_cache_atomic(&cache_path, &cache).unwrap();
    let loaded = read_peripheral_cache(&cache_path).unwrap();
    assert_eq!(loaded, cache);
    assert_eq!(
        read_cached_or_sysfs_peripherals_at(tmp.path(), &cache_path),
        cache.devices
    );

    let exact_max_path = tmp.path().join("run/syspilot/exact-max.json");
    let base_json = serde_json::to_vec(&cache).unwrap();
    let mut at_max = base_json.clone();
    at_max.resize(MAX_PERIPHERAL_CACHE_BYTES, b' ');
    fs::write(&exact_max_path, &at_max).unwrap();
    assert!(read_peripheral_cache(&exact_max_path).is_some());

    let mut over_max = base_json;
    over_max.resize(MAX_PERIPHERAL_CACHE_BYTES + 1, b' ');
    fs::write(&exact_max_path, &over_max).unwrap();
    assert!(read_peripheral_cache(&exact_max_path).is_none());
}

#[test]
fn test_refresh_peripherals_state_merges_tiers_and_preserves_on_partial() {
    let tmp = TempDir::new().unwrap();
    let ps = tmp.path().join("sys/class/power_supply/hid-kbd");
    fs::create_dir_all(&ps).unwrap();
    fs::write(ps.join("scope"), "Device\n").unwrap();
    fs::write(ps.join("capacity"), "77\n").unwrap();
    fs::write(ps.join("status"), "Discharging\n").unwrap();
    fs::write(ps.join("type"), "Keyboard\n").unwrap();

    let cache_path = tmp.path().join("run/syspilot/peripheral-battery.json");
    let lock_path = tmp.path().join("run/syspilot/razer-hidraw.lock");

    let mut tracker = PeripheralLinkTracker::default();
    let d1 = refresh_peripherals_state_at(
        tmp.path(),
        tmp.path(),
        &cache_path,
        &lock_path,
        PeripheralRefreshMode::Full,
        &mut tracker,
    );
    assert!(d1.escalated_full);
    assert_eq!(d1.devices.len(), 1);
    assert_eq!(d1.devices[0].percentage, Some(77));

    // Update capacity and refresh only tier1 (PeripheralRefreshMode::Tier1)
    fs::write(ps.join("capacity"), "72\n").unwrap();
    let d2 = refresh_peripherals_state_at(
        tmp.path(),
        tmp.path(),
        &cache_path,
        &lock_path,
        PeripheralRefreshMode::Tier1,
        &mut tracker,
    );
    assert!(!d2.escalated_full);
    assert_eq!(d2.devices.len(), 1);
    assert_eq!(d2.devices[0].percentage, Some(72));

    // Runtime dir, epoch & thread-local override checks
    assert!(current_epoch_secs() > 1_700_000_000);
    assert!(default_runtime_dir().is_absolute());
    let uid = unsafe { libc::getuid() };
    assert_eq!(
        peripheral_runtime_dir_from(Some(Path::new("/run/user/1000")), uid),
        PathBuf::from("/run/user/1000/syspilot")
    );
    assert_eq!(
        peripheral_runtime_dir_from(Some(Path::new("")), 1000),
        std::env::temp_dir().join("syspilot-1000")
    );
    assert_eq!(
        peripheral_runtime_dir_from(None, 1000),
        std::env::temp_dir().join("syspilot-1000")
    );
    assert!(peripheral_battery_cache_path().ends_with("peripheral-battery.json"));
    assert!(peripheral_lock_path().ends_with("razer-hidraw.lock"));

    struct OverrideReset;
    impl Drop for OverrideReset {
        fn drop(&mut self) {
            set_test_peripheral_overrides(None, None);
        }
    }
    let _reset = OverrideReset;
    set_test_peripheral_overrides(
        Some(tmp.path().to_path_buf()),
        Some(tmp.path().join("run/syspilot")),
    );
    let refreshed = refresh_peripherals_cache(PeripheralRefreshMode::Tier1, &mut tracker);
    assert!(!refreshed.escalated_full);
    assert_eq!(refreshed.devices.len(), 1);
    assert_eq!(refreshed.devices[0].percentage, Some(72));
    let cached = read_cached_or_sysfs_peripherals();
    assert_eq!(cached, refreshed.devices);
}

#[test]
fn test_peripheral_kind_edge_paths_and_error_guards() {
    assert_eq!(
        infer_peripheral_kind(Some("Mouse"), "Generic"),
        PeripheralKind::Mouse
    );
    assert_eq!(
        infer_peripheral_kind(Some("Gamepad"), "Generic"),
        PeripheralKind::Gamepad
    );
    assert_eq!(
        infer_peripheral_kind(None, "Keychron K8"),
        PeripheralKind::Keyboard
    );
    assert_eq!(
        infer_peripheral_kind(None, "Mystery Dongle"),
        PeripheralKind::Device
    );

    let tmp = TempDir::new().unwrap();
    let missing_cache = tmp.path().join("missing/cache.json");
    let ps = tmp.path().join("sys/class/power_supply/hid-mouse");
    fs::create_dir_all(&ps).unwrap();
    fs::write(ps.join("scope"), "Device\n").unwrap();
    fs::write(ps.join("capacity"), "42\n").unwrap();
    fs::write(ps.join("type"), "Mouse\n").unwrap();
    let fallback = read_cached_or_sysfs_peripherals_at(tmp.path(), &missing_cache);
    assert_eq!(fallback.len(), 1);
    assert_eq!(fallback[0].kind, PeripheralKind::Mouse);

    // Symlink cache parent and symlink cache target must fail atomic write
    let real_dir = tmp.path().join("real_dir");
    fs::create_dir_all(&real_dir).unwrap();
    let sym_dir = tmp.path().join("sym_dir");
    symlink(&real_dir, &sym_dir).unwrap();
    let cache = PeripheralBatteryCache::default();
    assert!(write_peripheral_cache_atomic(&sym_dir.join("c.json"), &cache).is_err());

    let sym_file = real_dir.join("sym.json");
    fs::write(real_dir.join("target.json"), b"{}").unwrap();
    symlink(real_dir.join("target.json"), &sym_file).unwrap();
    assert!(write_peripheral_cache_atomic(&sym_file, &cache).is_err());

    // HidrawTransport::send_and_recv on regular file returns Err, non-zero settle works
    let reg_path = tmp.path().join("reg_dev");
    fs::write(&reg_path, b"x").unwrap();
    let reg_file = fs::File::open(&reg_path).unwrap();
    let mut ht = HidrawTransport { file: reg_file };
    let req = build_razer_report(0x9f, 0x16, 0x00, 0x82);
    assert!(ht.send_and_recv(&req).is_err());
    assert!(hidraw_feature_exchange_with(0, &req, Duration::from_millis(1), |_, _, _| 0).is_ok());

    // Flock retry delay path when held
    let lock_path = tmp.path().join("retry.lock");
    let l1 = acquire_razer_flock_with(&lock_path, 1, Duration::from_millis(1)).unwrap();
    assert!(acquire_razer_flock_with(&lock_path, 1, Duration::from_millis(1)).is_err());
    drop(l1);

    // GET_BATTERY failure falls back to LKG offline entry
    let mut lkg = BTreeMap::new();
    lkg.insert(
        "1532:0290:tx9f".into(),
        RazerLkgEntry {
            serial: "SER1".into(),
            name: "Razer Keyboard".into(),
            kind: PeripheralKind::Keyboard,
            percentage: 44,
            last_seen_epoch: 500,
        },
    );
    let mut tr = MockTransport::new(vec![
        Ok(make_razer_resp(0x02, 0x9f, 0x16, 0x00, 0x82, b"SER1")),
        Ok(make_razer_resp(0x04, 0x9f, 0x02, 0x07, 0x80, &[])),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
    ]);
    let devs =
        probe_razer_slots_with_transport(&mut tr, 0x1532, 0x0290, 600, Duration::ZERO, &mut lkg);
    assert_eq!(devs.len(), 1);
    assert!(!devs[0].online);
    assert_eq!(devs[0].percentage, Some(44));
}

#[test]
fn test_retry_boundaries_and_non_wouldblock_flock_error() {
    let req = build_razer_report(0x9f, 0x16, 0x00, 0x82);

    // RAZER_MAX_RETRIES == 2: 2 Busy responses -> 3rd attempt succeeds
    let mut tr_ok_3rd = MockTransport::new(vec![
        Ok(make_razer_resp(0x01, 0x9f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x9f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x02, 0x9f, 0x16, 0x00, 0x82, b"OK3RD")),
    ]);
    let res_ok = query_razer_with_retries(&mut tr_ok_3rd, &req, Duration::ZERO, |r| {
        parse_razer_serial(r, 0x9f)
    });
    assert_eq!(res_ok.as_deref(), Ok("OK3RD"));
    assert_eq!(tr_ok_3rd.requests.len(), 3);

    // RAZER_MAX_RETRIES == 2: 3 HeaderMismatch responses -> 3rd attempt fails with HeaderMismatch
    let mut tr_fail_3rd = MockTransport::new(vec![
        Ok(make_razer_resp(0x02, 0x1f, 0x16, 0x00, 0x82, b"BAD")),
        Ok(make_razer_resp(0x02, 0x1f, 0x16, 0x00, 0x82, b"BAD")),
        Ok(make_razer_resp(0x02, 0x1f, 0x16, 0x00, 0x82, b"BAD")),
    ]);
    let res_fail = query_razer_with_retries(&mut tr_fail_3rd, &req, Duration::ZERO, |r| {
        parse_razer_serial(r, 0x9f)
    });
    assert_eq!(res_fail, Err(RazerResponseError::HeaderMismatch));
    assert_eq!(tr_fail_3rd.requests.len(), 3);

    // Non-retryable error (Timeout) does not retry
    let mut tr_no_retry =
        MockTransport::new(vec![Ok(make_razer_resp(0x04, 0x9f, 0x16, 0x00, 0x82, b""))]);
    let res_no_retry = query_razer_with_retries(&mut tr_no_retry, &req, Duration::ZERO, |r| {
        parse_razer_serial(r, 0x9f)
    });
    assert_eq!(res_no_retry, Err(RazerResponseError::Timeout));
    assert_eq!(tr_no_retry.requests.len(), 1);

    // Flock retry helper: 2 WouldBlock -> 3rd succeeds
    let mut calls_ok = 0usize;
    let flock_ok = acquire_razer_flock_retry_with(2, Duration::ZERO, || {
        calls_ok += 1;
        if calls_ok < 3 {
            Err(std::io::Error::from(std::io::ErrorKind::WouldBlock))
        } else {
            Ok(())
        }
    });
    assert!(flock_ok.is_ok());
    assert_eq!(calls_ok, 3);

    // Flock retry helper: 3 WouldBlock -> fails after 3 attempts
    let mut calls_wb = 0usize;
    let flock_wb = acquire_razer_flock_retry_with(2, Duration::ZERO, || {
        calls_wb += 1;
        Err(std::io::Error::from(std::io::ErrorKind::WouldBlock))
    });
    assert_eq!(flock_wb.unwrap_err().kind(), std::io::ErrorKind::WouldBlock);
    assert_eq!(calls_wb, 3);

    // Flock retry helper: non-WouldBlock error fails immediately without retry
    let mut calls_perm = 0usize;
    let flock_perm = acquire_razer_flock_retry_with(2, Duration::ZERO, || {
        calls_perm += 1;
        Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
    });
    assert_eq!(
        flock_perm.unwrap_err().kind(),
        std::io::ErrorKind::PermissionDenied
    );
    assert_eq!(calls_perm, 1);
}

#[test]
fn test_f1_refresh_skips_write_when_unchanged_and_detects_state_deltas() {
    use std::os::unix::fs::MetadataExt;

    let tmp = TempDir::new().unwrap();
    let ps = tmp.path().join("sys/class/power_supply/hid-kbd");
    fs::create_dir_all(&ps).unwrap();
    fs::write(ps.join("scope"), "Device\n").unwrap();
    fs::write(ps.join("capacity"), "77\n").unwrap();
    fs::write(ps.join("status"), "Discharging\n").unwrap();
    fs::write(ps.join("type"), "Keyboard\n").unwrap();

    let cache_path = tmp.path().join("run/syspilot/peripheral-battery.json");
    let lock_path = tmp.path().join("run/syspilot/razer-hidraw.lock");

    let mut tracker = PeripheralLinkTracker::default();
    let d1 = refresh_peripherals_state_at(
        tmp.path(),
        tmp.path(),
        &cache_path,
        &lock_path,
        PeripheralRefreshMode::Full,
        &mut tracker,
    );
    assert_eq!(d1.devices.len(), 1);
    let ino1 = fs::metadata(&cache_path).unwrap().ino();

    // Second refresh with identical state must NOT rewrite cache file (inode unchanged)
    let d2 = refresh_peripherals_state_at(
        tmp.path(),
        tmp.path(),
        &cache_path,
        &lock_path,
        PeripheralRefreshMode::Full,
        &mut tracker,
    );
    assert_eq!(d2.devices, d1.devices);
    let ino2 = fs::metadata(&cache_path).unwrap().ino();
    assert_eq!(ino1, ino2);

    // Changing capacity triggers atomic rewrite (new inode)
    fs::write(ps.join("capacity"), "76\n").unwrap();
    let d3 = refresh_peripherals_state_at(
        tmp.path(),
        tmp.path(),
        &cache_path,
        &lock_path,
        PeripheralRefreshMode::Full,
        &mut tracker,
    );
    assert_eq!(d3.devices[0].percentage, Some(76));
    let ino3 = fs::metadata(&cache_path).unwrap().ino();
    assert_ne!(ino2, ino3);

    // Direct unit checks on peripheral_cache_state_changed (mutation-tight)
    let base_dev = PeripheralBattery {
        name: "Kbd".into(),
        kind: PeripheralKind::Keyboard,
        percentage: Some(76),
        charging: Some(false),
        online: true,
        source: PeripheralSource::SysfsPowerSupply,
        last_seen_epoch: Some(100),
        capacity_level: None,
        low_battery_threshold_pct: None,
        idle_timer_secs: None,
        polling_hz: None,
        dpi_xy: None,
        firmware_version: None,
        shared_dongle: false,
        dongle_pid: None,
    };
    let mut base_lkg = BTreeMap::new();
    base_lkg.insert(
        "1532:0290:tx9f".to_string(),
        RazerLkgEntry {
            serial: "SER1".into(),
            name: "Kbd".into(),
            kind: PeripheralKind::Keyboard,
            percentage: 76,
            last_seen_epoch: 100,
        },
    );
    let prev = PeripheralBatteryCache {
        schema_version: 1,
        updated_epoch: 100,
        devices: vec![base_dev.clone()],
        tier1_devices: vec![],
        tier2_devices: vec![],
        razer_lkg: base_lkg.clone(),
    };
    assert!(peripheral_cache_state_changed(None, &prev));

    let mut same_diff_epoch = prev.clone();
    same_diff_epoch.updated_epoch = 999;
    same_diff_epoch.devices[0].last_seen_epoch = Some(999);
    same_diff_epoch
        .razer_lkg
        .get_mut("1532:0290:tx9f")
        .unwrap()
        .last_seen_epoch = 999;
    assert!(!peripheral_cache_state_changed(
        Some(&prev),
        &same_diff_epoch
    ));

    let mut diff_schema = prev.clone();
    diff_schema.schema_version = 2;
    assert!(peripheral_cache_state_changed(Some(&prev), &diff_schema));

    let mut diff_dev_len = prev.clone();
    diff_dev_len.devices.push(base_dev);
    assert!(peripheral_cache_state_changed(Some(&prev), &diff_dev_len));

    let mut diff_dev_pct = prev.clone();
    diff_dev_pct.devices[0].percentage = Some(75);
    assert!(peripheral_cache_state_changed(Some(&prev), &diff_dev_pct));

    let mut diff_lkg_len = prev.clone();
    diff_lkg_len.razer_lkg.clear();
    assert!(peripheral_cache_state_changed(Some(&prev), &diff_lkg_len));

    let mut diff_lkg_pct = prev.clone();
    diff_lkg_pct
        .razer_lkg
        .get_mut("1532:0290:tx9f")
        .unwrap()
        .percentage = 75;
    assert!(peripheral_cache_state_changed(Some(&prev), &diff_lkg_pct));

    let mut diff_lkg_key = prev.clone();
    let lkg_val = diff_lkg_key.razer_lkg.remove("1532:0290:tx9f").unwrap();
    diff_lkg_key
        .razer_lkg
        .insert("1532:0290:tx1f".to_string(), lkg_val);
    assert!(peripheral_cache_state_changed(Some(&prev), &diff_lkg_key));
}

#[test]
fn test_f3_openrazer_sysfs_keyboard_and_slot_filtering() {
    let tmp = TempDir::new().unwrap();
    let mut lkg = BTreeMap::new();

    // Absent driver dir -> None
    assert!(read_openrazer_keyboard_at(tmp.path(), 0x1532, 0x0290, 500, &mut lkg).is_none());

    let drv = tmp.path().join("sys/bus/hid/drivers/razerkbd");
    let iface1 = drv.join("0003:1532:0290.0001");
    let iface3 = drv.join("0003:1532:0290.0003");
    let decoy_exact = drv.join("0003:1532:0290.");
    let decoy_pid = drv.join("0003:1532:0001.0000");
    let decoy_utf8 = drv.join("0003:1532:0290é");
    fs::create_dir_all(&iface1).unwrap();
    fs::create_dir_all(&iface3).unwrap();
    fs::create_dir_all(&decoy_exact).unwrap();
    fs::create_dir_all(&decoy_pid).unwrap();
    fs::create_dir_all(&decoy_utf8).unwrap();
    fs::write(drv.join("bind"), "0\n").unwrap();
    fs::write(decoy_exact.join("charge_level"), "10\n").unwrap();
    fs::write(decoy_pid.join("charge_level"), "10\n").unwrap();
    fs::write(decoy_utf8.join("charge_level"), "10\n").unwrap();

    // Boundary 0 -> None (sleeping keyboard cannot be trusted as 0% online without 0x9f cross-check)
    fs::write(iface3.join("charge_level"), "0\n").unwrap();
    fs::write(iface3.join("charge_status"), "1\n").unwrap();
    fs::write(
        iface3.join("device_type"),
        "Razer DeathStalker V2 Pro (Wireless)\n",
    )
    .unwrap();
    fs::write(iface3.join("device_serial"), "PM2505F65600067\n").unwrap();
    assert!(read_openrazer_keyboard_at(tmp.path(), 0x1532, 0x0290, 500, &mut lkg).is_none());
    assert!(!lkg.contains_key("1532:0290:pid0290"));

    // Boundary 254 and 255 -> 100%, charging=false, fallback name when device_type empty;
    // D3: always updates pid0290 LKG even without reading device_serial (empty serial on fresh map)
    fs::write(iface3.join("charge_level"), "254\n").unwrap();
    fs::write(iface3.join("charge_status"), "0\n").unwrap();
    fs::write(iface3.join("device_type"), "\n").unwrap();
    let kbd254 = read_openrazer_keyboard_at(tmp.path(), 0x1532, 0x0290, 501, &mut lkg).unwrap();
    assert_eq!(kbd254.percentage, Some(100));
    assert_eq!(kbd254.capacity_level, None);
    assert_eq!(kbd254.charging, Some(false));
    assert_eq!(kbd254.name, "Razer Keyboard");
    assert_eq!(lkg.get("1532:0290:pid0290").unwrap().serial, "");

    // Legacy tx9f serial is preserved across pid0290 LKG updates without polling device_serial
    lkg.clear();
    lkg.insert(
        "1532:0290:tx9f".to_string(),
        RazerLkgEntry {
            serial: "PM2505F65600067".to_string(),
            name: "Old".to_string(),
            kind: PeripheralKind::Keyboard,
            percentage: 50,
            last_seen_epoch: 400,
        },
    );
    fs::write(iface3.join("charge_level"), "255\n").unwrap();
    fs::write(iface3.join("device_serial"), "BAD SERIAL\n").unwrap();
    let kbd255 = read_openrazer_keyboard_at(tmp.path(), 0x1532, 0x0290, 502, &mut lkg).unwrap();
    assert_eq!(kbd255.percentage, Some(100));
    assert_eq!(kbd255.capacity_level, Some(PeripheralCapacityLevel::Full));
    assert_eq!(
        lkg.get("1532:0290:pid0290").unwrap().serial,
        "PM2505F65600067"
    );
    assert_eq!(lkg.get("1532:0290:pid0290").unwrap().percentage, 100);

    // Garbage charge_level (>255 or non-numeric) -> None
    fs::write(iface3.join("charge_level"), "256\n").unwrap();
    assert!(read_openrazer_keyboard_at(tmp.path(), 0x1532, 0x0290, 503, &mut lkg).is_none());
    fs::write(iface3.join("charge_level"), "abc\n").unwrap();
    assert!(read_openrazer_keyboard_at(tmp.path(), 0x1532, 0x0290, 504, &mut lkg).is_none());

    // Selected transport probe with CoveredByOpenRazer skips tx 0x9f and only queries 0x1f
    let mut tr = MockTransport::new(vec![
        Ok(make_razer_resp(0x02, 0x1f, 0x16, 0x00, 0x82, b"MOUSE1")),
        Ok(make_razer_resp(0x02, 0x1f, 0x02, 0x07, 0x80, &[0x00, 0xff])),
        Ok(make_razer_resp(0x02, 0x1f, 0x02, 0x07, 0x84, &[0x00, 0x00])),
    ]);
    let devs = probe_razer_slots_with_transport_selected(
        &mut tr,
        0x1532,
        0x0290,
        600,
        Duration::ZERO,
        &mut lkg,
        KeyboardSlotMode::CoveredByOpenRazer(Some("PM2505F65600067")),
    );
    assert_eq!(devs.len(), 1);
    assert_eq!(devs[0].kind, PeripheralKind::Mouse);
    assert_eq!(devs[0].percentage, Some(100));
    assert!(tr.requests.iter().all(|r| r[1] == 0x1f));

    // Cross-slot duplicate serial from 0x1f matching OpenRazer keyboard serial is deduplicated
    let mut tr_dup = MockTransport::new(vec![Ok(make_razer_resp(
        0x02,
        0x1f,
        0x16,
        0x00,
        0x82,
        b"PM2505F65600067",
    ))]);
    let devs_dup = probe_razer_slots_with_transport_selected(
        &mut tr_dup,
        0x1532,
        0x0290,
        601,
        Duration::ZERO,
        &mut lkg,
        KeyboardSlotMode::CoveredByOpenRazer(Some("PM2505F65600067")),
    );
    assert!(devs_dup.is_empty());
}

#[test]
fn test_f4_hidraw_open_error_emits_lkg_offline_with_and_without_openrazer() {
    let tmp = TempDir::new().unwrap();
    let usb_iface = tmp.path().join("sys/devices/pci0/usb2/2-6/2-6:1.2");
    let hid_dev = usb_iface.join("0003:1532:0290.0003");
    let hidraw_cls = tmp.path().join("sys/class/hidraw/hidraw2");
    let dev_dir = tmp.path().join("dev");
    fs::create_dir_all(&hid_dev).unwrap();
    fs::create_dir_all(&hidraw_cls).unwrap();
    fs::create_dir_all(&dev_dir).unwrap();
    fs::write(usb_iface.join("bInterfaceNumber"), "02\n").unwrap();
    fs::write(usb_iface.join("bInterfaceProtocol"), "02\n").unwrap();
    fs::write(hid_dev.join("uevent"), "HID_ID=0003:00001532:00000290\n").unwrap();
    symlink(&hid_dev, hidraw_cls.join("device")).unwrap();
    // Non-char regular file at /dev/hidraw2 triggers open_hidraw_char_device error
    fs::write(dev_dir.join("hidraw2"), b"not-char").unwrap();

    let lock_path = tmp.path().join("run/razer.lock");
    let mut lkg = BTreeMap::new();
    lkg.insert(
        "1532:0290:tx9f".to_string(),
        RazerLkgEntry {
            serial: "KBD1".into(),
            name: "Razer Keyboard".into(),
            kind: PeripheralKind::Keyboard,
            percentage: 55,
            last_seen_epoch: 100,
        },
    );
    lkg.insert(
        "1532:0290:tx1f".to_string(),
        RazerLkgEntry {
            serial: "MSE1".into(),
            name: "Razer Mouse".into(),
            kind: PeripheralKind::Mouse,
            percentage: 80,
            last_seen_epoch: 100,
        },
    );

    // Without OpenRazer sysfs: both LKG entries emitted offline
    let res_no_or =
        probe_razer_hyperspeed_at(tmp.path(), tmp.path(), &lock_path, &mut lkg).unwrap();
    assert_eq!(res_no_or.len(), 2);
    assert!(res_no_or.iter().all(|d| !d.online));
    assert_eq!(res_no_or[0].percentage, Some(55));
    assert_eq!(res_no_or[1].percentage, Some(80));

    // With OpenRazer sysfs for keyboard: keyboard is online from sysfs, mouse is offline from LKG
    let or_iface = tmp
        .path()
        .join("sys/bus/hid/drivers/razerkbd/0003:1532:0290.0003");
    fs::create_dir_all(&or_iface).unwrap();
    fs::write(or_iface.join("charge_level"), "153\n").unwrap();
    fs::write(or_iface.join("charge_status"), "0\n").unwrap();
    let res_with_or =
        probe_razer_hyperspeed_at(tmp.path(), tmp.path(), &lock_path, &mut lkg).unwrap();
    assert_eq!(res_with_or.len(), 2);
    assert!(res_with_or[0].online);
    assert_eq!(res_with_or[0].kind, PeripheralKind::Keyboard);
    assert_eq!(res_with_or[0].percentage, Some(60));
    assert!(!res_with_or[1].online);
    assert_eq!(res_with_or[1].kind, PeripheralKind::Mouse);
    assert_eq!(res_with_or[1].percentage, Some(80));
}

#[test]
fn test_f5_f6_f8_capacity_level_threshold_full_and_serde_compat() {
    let tmp = TempDir::new().unwrap();
    let ps = tmp.path().join("sys/class/power_supply");
    fs::create_dir_all(&ps).unwrap();

    // F5 + F8: sysfs device exposing only capacity_level=Low and unknown status -> online, low-batt, charging=None
    let bt_low = ps.join("hid_bt_low");
    fs::create_dir_all(&bt_low).unwrap();
    fs::write(bt_low.join("scope"), "Device\n").unwrap();
    fs::write(bt_low.join("capacity_level"), "Low\n").unwrap();
    fs::write(bt_low.join("status"), "Unknown\n").unwrap();
    fs::write(bt_low.join("model_name"), "Logitech MX Keys\n").unwrap();

    // F5: capacity_level=Normal -> online, NOT low-batt
    let bt_norm = ps.join("hid_bt_norm");
    fs::create_dir_all(&bt_norm).unwrap();
    fs::write(bt_norm.join("scope"), "Device\n").unwrap();
    fs::write(bt_norm.join("capacity_level"), "Normal\n").unwrap();
    fs::write(bt_norm.join("status"), "Not charging\n").unwrap();
    fs::write(bt_norm.join("model_name"), "BT Mouse\n").unwrap();

    // F5: capacity_level=Unknown without capacity -> offline
    let bt_unk = ps.join("hid_bt_unk");
    fs::create_dir_all(&bt_unk).unwrap();
    fs::write(bt_unk.join("scope"), "Device\n").unwrap();
    fs::write(bt_unk.join("capacity_level"), "Unknown\n").unwrap();
    fs::write(bt_unk.join("model_name"), "Unknown Dev\n").unwrap();

    let sysfs_devs = read_sysfs_peripherals_at_epoch(tmp.path(), 500);
    let low_dev = sysfs_devs
        .iter()
        .find(|d| d.name == "Logitech MX Keys")
        .unwrap();
    assert!(low_dev.online);
    assert_eq!(low_dev.percentage, None);
    assert_eq!(low_dev.charging, None);
    assert_eq!(low_dev.capacity_level, Some(PeripheralCapacityLevel::Low));
    assert!(is_peripheral_low_battery(low_dev));
    assert!(is_peripheral_tight_polling_needed(std::slice::from_ref(
        low_dev
    )));
    assert_eq!(format_peripheral_entry(low_dev), "Logitech MX Keys Low");

    let norm_dev = sysfs_devs.iter().find(|d| d.name == "BT Mouse").unwrap();
    assert!(norm_dev.online);
    assert_eq!(norm_dev.charging, Some(false));
    assert_eq!(
        norm_dev.capacity_level,
        Some(PeripheralCapacityLevel::Normal)
    );
    assert!(!is_peripheral_low_battery(norm_dev));
    assert_eq!(format_peripheral_entry(norm_dev), "BT Mouse Normal");

    let unk_dev = sysfs_devs.iter().find(|d| d.name == "Unknown Dev").unwrap();
    assert!(!unk_dev.online);
    assert_eq!(unk_dev.capacity_level, None);

    // F6: device-reported low-battery threshold (0x55 ~33% triggers, 0xff ignored, raw 255 -> "Full")
    let mouse_33 = PeripheralBattery {
        name: "Razer Mouse".into(),
        kind: PeripheralKind::Mouse,
        percentage: Some(33),
        charging: None,
        online: true,
        source: PeripheralSource::RazerHidraw,
        last_seen_epoch: Some(100),
        capacity_level: None,
        low_battery_threshold_pct: Some(33),
        idle_timer_secs: Some(300),
        polling_hz: None,
        dpi_xy: None,
        firmware_version: None,
        shared_dongle: false,
        dongle_pid: None,
    };
    assert_eq!(effective_low_battery_threshold_pct(&mouse_33), 33);
    assert!(is_peripheral_low_battery(&mouse_33));
    assert!(is_peripheral_tight_polling_needed(std::slice::from_ref(
        &mouse_33
    )));

    let mouse_34 = PeripheralBattery {
        percentage: Some(34),
        ..mouse_33.clone()
    };
    assert!(!is_peripheral_low_battery(&mouse_34));
    assert!(!is_peripheral_tight_polling_needed(std::slice::from_ref(
        &mouse_34
    )));

    let mouse_full = PeripheralBattery {
        percentage: Some(100),
        capacity_level: Some(PeripheralCapacityLevel::Full),
        ..mouse_33.clone()
    };
    assert_eq!(format_peripheral_entry(&mouse_full), "Razer Mouse Full");

    // F6 parsers: 07/82 and 07/83
    let thr_33 = make_razer_resp(0x02, 0x1f, 0x01, 0x07, 0x82, &[0x55]);
    assert_eq!(
        parse_razer_low_battery_threshold(&thr_33, 0x1f).unwrap(),
        Some(33)
    );
    let thr_ff = make_razer_resp(0x02, 0x9f, 0x01, 0x07, 0x82, &[0xff]);
    assert_eq!(
        parse_razer_low_battery_threshold(&thr_ff, 0x9f).unwrap(),
        None
    );
    let thr_0 = make_razer_resp(0x02, 0x1f, 0x01, 0x07, 0x82, &[0x00]);
    assert_eq!(
        parse_razer_low_battery_threshold(&thr_0, 0x1f).unwrap(),
        None
    );
    let idle_300 = make_razer_resp(0x02, 0x1f, 0x02, 0x07, 0x83, &[0x01, 0x2c]);
    assert_eq!(parse_razer_idle_timer(&idle_300, 0x1f).unwrap(), 300);

    // F8: backward-compatible JSON deserialization (legacy bool charging + missing new fields)
    let legacy_json = r#"{
        "name": "Legacy Mouse",
        "kind": "mouse",
        "percentage": 50,
        "charging": false,
        "online": true,
        "source": "razer_hidraw"
    }"#;
    let legacy: PeripheralBattery = serde_json::from_str(legacy_json).unwrap();
    assert_eq!(legacy.charging, Some(false));
    assert_eq!(legacy.capacity_level, None);
    assert_eq!(legacy.low_battery_threshold_pct, None);
    assert_eq!(legacy.idle_timer_secs, None);

    let missing_chg_json = r#"{
        "name": "Unknown Charging",
        "kind": "keyboard",
        "percentage": 40,
        "online": true,
        "source": "sysfs_power_supply"
    }"#;
    let unknown_chg: PeripheralBattery = serde_json::from_str(missing_chg_json).unwrap();
    assert_eq!(unknown_chg.charging, None);

    // Cover remaining capacity_level arms (Critical/High/Full) + tight-polling None/None guard
    assert_eq!(
        parse_capacity_level("Critical"),
        Some(PeripheralCapacityLevel::Critical)
    );
    assert_eq!(
        parse_capacity_level("High"),
        Some(PeripheralCapacityLevel::High)
    );
    assert_eq!(
        parse_capacity_level("Full"),
        Some(PeripheralCapacityLevel::Full)
    );
    let crit_dev = PeripheralBattery {
        name: "Crit".into(),
        kind: PeripheralKind::Mouse,
        percentage: None,
        charging: None,
        online: true,
        source: PeripheralSource::SysfsPowerSupply,
        last_seen_epoch: Some(100),
        capacity_level: Some(PeripheralCapacityLevel::Critical),
        low_battery_threshold_pct: None,
        idle_timer_secs: None,
        polling_hz: None,
        dpi_xy: None,
        firmware_version: None,
        shared_dongle: false,
        dongle_pid: None,
    };
    assert!(is_peripheral_low_battery(&crit_dev));
    assert!(is_peripheral_tight_polling_needed(std::slice::from_ref(
        &crit_dev
    )));
    let none_none_dev = PeripheralBattery {
        capacity_level: None,
        ..crit_dev
    };
    assert!(!is_peripheral_tight_polling_needed(std::slice::from_ref(
        &none_none_dev
    )));
}

#[test]
fn test_openrazer_charge_level_zero_cross_checks_tx9f_sleeping_vs_awake_and_nonzero() {
    let tmp = TempDir::new().unwrap();
    let iface3 = tmp
        .path()
        .join("sys/bus/hid/drivers/razerkbd/0003:1532:0290.0003");
    fs::create_dir_all(&iface3).unwrap();
    fs::write(iface3.join("charge_status"), "0\n").unwrap();
    fs::write(
        iface3.join("device_type"),
        "Razer DeathStalker V2 Pro (Wireless)\n",
    )
    .unwrap();
    fs::write(iface3.join("device_serial"), "KBD123\n").unwrap();

    // 1. OpenRazer charge_level == 0 + 0x9f sleeping (status=0x01) -> LKG offline, charging=None
    fs::write(iface3.join("charge_level"), "0\n").unwrap();
    let mut lkg = BTreeMap::new();
    lkg.insert(
        "1532:0290:tx9f".to_string(),
        RazerLkgEntry {
            serial: "KBD123".to_string(),
            name: "Razer DeathStalker V2 Pro (Wireless)".to_string(),
            kind: PeripheralKind::Keyboard,
            percentage: 74,
            last_seen_epoch: 100,
        },
    );
    let mut tr_sleep = MockTransport::new(vec![
        Ok(make_razer_resp(0x05, 0x80, 0x50, 0x00, 0xBF, b"")),
        Ok(make_razer_resp(0x01, 0x9f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x9f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x9f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
    ]);
    let out_sleep = probe_razer_dongle_with_transport_at(
        tmp.path(),
        &mut tr_sleep,
        0x1532,
        0x0290,
        200,
        Duration::ZERO,
        &mut lkg,
    );
    assert_eq!(out_sleep.len(), 1);
    assert!(!out_sleep[0].online);
    assert_eq!(out_sleep[0].percentage, Some(74));
    assert_eq!(out_sleep[0].charging, None);
    assert_eq!(lkg.get("1532:0290:tx9f").unwrap().percentage, 74);
    assert!(tr_sleep.requests.iter().any(|r| r[1] == 0x9f));

    // 2. OpenRazer charge_level == 0 + 0x9f awake (status=0x02, batt=0x00) -> 0% online
    let mut tr_awake = MockTransport::new(vec![
        Ok(make_razer_resp(0x05, 0x80, 0x50, 0x00, 0xBF, b"")),
        Ok(make_razer_resp(0x02, 0x9f, 0x16, 0x00, 0x82, b"KBD123")),
        Ok(make_razer_resp(0x02, 0x9f, 0x02, 0x07, 0x80, &[0x00, 0x00])),
        Ok(make_razer_resp(0x02, 0x9f, 0x02, 0x07, 0x84, &[0x00, 0x00])),
        Ok(make_razer_resp(0x02, 0x9f, 0x01, 0x07, 0x82, &[0xff])),
        Ok(make_razer_resp(0x02, 0x9f, 0x02, 0x07, 0x83, &[0x03, 0x84])),
        Ok(make_razer_resp(0x02, 0x9f, 0x01, 0x00, 0x85, &[0x01])),
        Ok(make_razer_resp(0x02, 0x9f, 0x02, 0x00, 0x81, &[0x01, 0x05])),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
    ]);
    let out_awake = probe_razer_dongle_with_transport_at(
        tmp.path(),
        &mut tr_awake,
        0x1532,
        0x0290,
        201,
        Duration::ZERO,
        &mut lkg,
    );
    assert_eq!(out_awake.len(), 1);
    assert!(out_awake[0].online);
    assert_eq!(out_awake[0].percentage, Some(0));
    assert_eq!(out_awake[0].charging, Some(false));
    assert_eq!(lkg.get("1532:0290:tx9f").unwrap().percentage, 0);

    // 3. OpenRazer charge_level == 125 -> 49% online without extra 0x9f hidraw traffic
    fs::write(iface3.join("charge_level"), "125\n").unwrap();
    let mut tr_nonzero = MockTransport::new(vec![
        Ok(make_razer_resp(0x05, 0x80, 0x50, 0x00, 0xBF, b"")),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
    ]);
    let out_nonzero = probe_razer_dongle_with_transport_at(
        tmp.path(),
        &mut tr_nonzero,
        0x1532,
        0x0290,
        202,
        Duration::ZERO,
        &mut lkg,
    );
    assert_eq!(out_nonzero.len(), 1);
    assert!(out_nonzero[0].online);
    assert_eq!(out_nonzero[0].percentage, Some(49));
    assert!(tr_nonzero.requests.iter().all(|r| r[1] != 0x9f));
}

#[test]
fn test_duallink_ground_truth_vectors_and_tx_routing() {
    // Ground-truth Test Vector A: 0x00/0xBF
    let tx_bf = build_razer_report(
        0x92,
        CMD_SIZE_DUALLINK_STATUS,
        CMD_CLASS_INFO,
        CMD_ID_DUALLINK_STATUS,
    );
    assert_eq!(tx_bf[88], 0xEF);
    let rx_bf = make_razer_resp(
        0x02,
        0x92,
        0x50,
        0x00,
        0xBF,
        &[0x02, 0x00, 0x00, 0xB7, 0x01, 0x02, 0x90],
    );
    assert_eq!(rx_bf[88], 0xC9);
    let entries = parse_razer_duallink_status(&rx_bf, 0x92).unwrap();
    assert_eq!(
        entries,
        vec![
            DualLinkEntry {
                pid: 0x00B7,
                connected: false
            },
            DualLinkEntry {
                pid: 0x0290,
                connected: true
            },
        ]
    );

    // Ground-truth Test Vector B: 0x00/0xC5
    let tx_c5 = build_razer_report(
        0x93,
        CMD_SIZE_DUALLINK_PRIMARY,
        CMD_CLASS_INFO,
        CMD_ID_DUALLINK_PRIMARY,
    );
    assert_eq!(tx_c5[88], 0xC6);
    let rx_c5 = make_razer_resp(0x02, 0x93, 0x03, 0x00, 0xC5, &[0x02, 0x02, 0x90]);
    assert_eq!(rx_c5[88], 0x56);
    let primary = parse_razer_duallink_primary(&rx_c5, 0x93).unwrap();
    assert_eq!(
        primary,
        DualLinkPrimary {
            device_type: 2,
            pid: 0x0290
        }
    );

    // TX sequence wrapping 0..30 across master (bit 7 set) and slave (bit 7 clear)
    let mut seq = 0u8;
    assert_eq!(next_duallink_tx(&mut seq, true), 0x80);
    assert_eq!(next_duallink_tx(&mut seq, false), 0x01);
    seq = 30;
    assert_eq!(next_duallink_tx(&mut seq, true), 0x9E);
    assert_eq!(next_duallink_tx(&mut seq, false), 0x00);

    // Device type enum mapping
    assert_eq!(device_type_to_peripheral_kind(1), PeripheralKind::Mouse);
    assert_eq!(device_type_to_peripheral_kind(2), PeripheralKind::Keyboard);
    assert_eq!(device_type_to_peripheral_kind(4), PeripheralKind::Gamepad);
    assert_eq!(device_type_to_peripheral_kind(7), PeripheralKind::Gamepad);
    assert_eq!(device_type_to_peripheral_kind(3), PeripheralKind::Device);

    // Error / edge cases for DualLink parsers
    let empty_bf = make_razer_resp(0x02, 0x80, 0x00, 0x00, 0xBF, &[]);
    assert_eq!(
        parse_razer_duallink_status(&empty_bf, 0x80).unwrap(),
        vec![]
    );
    let short_c5 = make_razer_resp(0x02, 0x81, 0x02, 0x00, 0xC5, &[0x02, 0x02]);
    assert_eq!(
        parse_razer_duallink_primary(&short_c5, 0x81),
        Err(RazerResponseError::HeaderMismatch)
    );
    let busy_bf = make_razer_resp(0x01, 0x80, 0x50, 0x00, 0xBF, &[]);
    assert_eq!(
        parse_razer_duallink_status(&busy_bf, 0x80),
        Err(RazerResponseError::Busy)
    );
}

#[test]
fn test_resolve_razer_pid_name_builtin_usb_ids_and_fallback() {
    let tmp = TempDir::new().unwrap();
    let usb_ids = tmp.path().join("usr/share/hwdata/usb.ids");
    fs::create_dir_all(usb_ids.parent().unwrap()).unwrap();
    fs::write(
        &usb_ids,
        "# comment\n046d  Logitech\n046e  T\u{00e9}st Vendor\n\t0099  Wrong Vendor Mouse\n1532  Razer USA, Ltd\n# razer comment\n\t\t0099  Ignored Subclass\n\t0099  Viper V2 Pro\n\t009a  Razer Basilisk V3 Pro\n\t009b  \u{00e9}Mouse\n",
    )
    .unwrap();

    assert_eq!(
        resolve_razer_pid_name_at(tmp.path(), 0x00B7),
        "Razer DeathAdder V3 Pro"
    );
    assert_eq!(
        resolve_razer_pid_name_at(tmp.path(), 0x0290),
        "Razer DeathStalker V2 Pro"
    );
    assert_eq!(
        resolve_razer_pid_name_at(tmp.path(), 0x0099),
        "Razer Viper V2 Pro"
    );
    assert_eq!(
        resolve_razer_pid_name_at(tmp.path(), 0x009A),
        "Razer Basilisk V3 Pro"
    );
    assert_eq!(
        resolve_razer_pid_name_at(tmp.path(), 0x009B),
        "Razer \u{00e9}Mouse"
    );
    assert_eq!(
        resolve_razer_pid_name_at(tmp.path(), 0x1234),
        "Razer Device (0x1234)"
    );
    assert_eq!(
        super::infer_razer_pid_kind(0x0290, "Custom"),
        PeripheralKind::Keyboard
    );
    assert_eq!(
        super::infer_razer_pid_kind(0x9999, "Custom"),
        PeripheralKind::Device
    );
}

#[test]
fn test_duallink_sleeping_mouse_skips_rf_poll_and_awake_mouse_queries_slave_tx() {
    let tmp = TempDir::new().unwrap();
    let iface3 = tmp
        .path()
        .join("sys/bus/hid/drivers/razerkbd/0003:1532:0290.0003");
    fs::create_dir_all(&iface3).unwrap();
    fs::write(iface3.join("charge_level"), "156\n").unwrap();
    fs::write(iface3.join("charge_status"), "0\n").unwrap();
    fs::write(
        iface3.join("device_type"),
        "Razer DeathStalker V2 Pro (Wireless)\n",
    )
    .unwrap();
    fs::write(iface3.join("device_serial"), "KBD123\n").unwrap();

    // 1. Mouse sleeping (status=0 in 0x00/0xBF) with LKG -> zero slave RF queries
    let mut lkg = BTreeMap::new();
    lkg.insert(
        "1532:0290:pid00b7".to_string(),
        RazerLkgEntry {
            serial: "TESTMOUSE000001".to_string(),
            name: "Razer DeathAdder V3 Pro".to_string(),
            kind: PeripheralKind::Mouse,
            percentage: 88,
            last_seen_epoch: 500,
        },
    );
    let mut tr_sleep = MockTransport::new(vec![
        Ok(make_razer_resp(
            0x02,
            0x80,
            0x50,
            0x00,
            0xBF,
            &[0x02, 0x00, 0x00, 0xB7, 0x01, 0x02, 0x90],
        )),
        Ok(make_razer_resp(
            0x02,
            0x81,
            0x03,
            0x00,
            0xC5,
            &[0x02, 0x02, 0x90],
        )),
    ]);
    let out_sleep = probe_razer_dongle_with_transport_at(
        tmp.path(),
        &mut tr_sleep,
        0x1532,
        0x0290,
        600,
        Duration::ZERO,
        &mut lkg,
    );
    assert_eq!(out_sleep.len(), 2);
    assert!(out_sleep[0].online);
    assert_eq!(out_sleep[1].name, "Razer DeathAdder V3 Pro");
    assert!(!out_sleep[1].online);
    assert_eq!(out_sleep[1].percentage, Some(88));
    assert_eq!(out_sleep[1].kind, PeripheralKind::Mouse);
    assert!(tr_sleep.requests.iter().all(|r| (r[1] & 0x80) != 0));

    // 2. Mouse awake (status=1 in 0x00/0xBF) -> queried on slave tx (0x04..0x0B)
    let mut tr_awake = MockTransport::new(vec![
        Ok(make_razer_resp(
            0x02,
            0x80,
            0x50,
            0x00,
            0xBF,
            &[0x02, 0x01, 0x00, 0xB7, 0x01, 0x02, 0x90],
        )),
        Ok(make_razer_resp(
            0x02,
            0x81,
            0x03,
            0x00,
            0xC5,
            &[0x02, 0x02, 0x90],
        )),
        Ok(make_razer_resp(0x02, 0x82, 0x01, 0x00, 0x85, &[0x01])),
        Ok(make_razer_resp(0x02, 0x83, 0x02, 0x00, 0x81, &[0x01, 0x05])),
        Ok(make_razer_resp(
            0x02,
            0x04,
            0x16,
            0x00,
            0x82,
            b"TESTMOUSE000001",
        )),
        Ok(make_razer_resp(0x02, 0x05, 0x02, 0x07, 0x80, &[0x00, 0xCC])),
        Ok(make_razer_resp(0x02, 0x06, 0x02, 0x07, 0x84, &[0x00, 0x00])),
        Ok(make_razer_resp(0x02, 0x07, 0x01, 0x07, 0x82, &[0x26])),
        Ok(make_razer_resp(0x02, 0x08, 0x02, 0x07, 0x83, &[0x01, 0x2C])),
        Ok(make_razer_resp(0x02, 0x09, 0x01, 0x00, 0x85, &[0x02])),
        Ok(make_razer_resp(
            0x02,
            0x0A,
            0x07,
            0x04,
            0x85,
            &[0x00, 0x03, 0x20, 0x03, 0x20, 0x00, 0x00],
        )),
        Ok(make_razer_resp(0x02, 0x0B, 0x02, 0x00, 0x81, &[0x02, 0x01])),
    ]);
    let out_awake = probe_razer_dongle_with_transport_at(
        tmp.path(),
        &mut tr_awake,
        0x1532,
        0x0290,
        610,
        Duration::ZERO,
        &mut lkg,
    );
    assert_eq!(out_awake.len(), 2);
    assert_eq!(out_awake[0].polling_hz, Some(1000));
    assert_eq!(out_awake[0].firmware_version.as_deref(), Some("v1.05"));
    assert!(out_awake[0].shared_dongle);
    assert_eq!(out_awake[0].dongle_pid, Some(0x0290));
    assert_eq!(out_awake[1].name, "Razer DeathAdder V3 Pro");
    assert!(out_awake[1].online);
    assert_eq!(out_awake[1].percentage, Some(80));
    assert_eq!(out_awake[1].charging, Some(false));
    assert_eq!(out_awake[1].low_battery_threshold_pct, Some(15));
    assert_eq!(out_awake[1].idle_timer_secs, Some(300));
    assert_eq!(out_awake[1].polling_hz, Some(500));
    assert_eq!(out_awake[1].dpi_xy, Some((800, 800)));
    let dpi_req = tr_awake
        .requests
        .iter()
        .find(|r| r[6] == 0x04 && r[7] == 0x85)
        .unwrap();
    assert_eq!(dpi_req[8], 0x01);
    assert_eq!(dpi_req[88], compute_razer_crc(dpi_req));
    assert_eq!(out_awake[1].firmware_version.as_deref(), Some("v2.01"));
    assert!(out_awake[1].shared_dongle);
    assert_eq!(out_awake[1].dongle_pid, Some(0x0290));
    assert_eq!(lkg.get("1532:0290:pid00b7").unwrap().percentage, 80);
}

#[test]
fn test_duallink_cold_sleep_legacy_lkg_and_zero_unplugged_guard() {
    let tmp = TempDir::new().unwrap();
    let iface3 = tmp
        .path()
        .join("sys/bus/hid/drivers/razerkbd/0003:1532:0290.0003");
    fs::create_dir_all(&iface3).unwrap();
    fs::write(iface3.join("charge_level"), "156\n").unwrap();
    fs::write(iface3.join("charge_status"), "0\n").unwrap();
    fs::write(
        iface3.join("device_type"),
        "Razer DeathStalker V2 Pro (Wireless)\n",
    )
    .unwrap();
    fs::write(iface3.join("device_serial"), "KBD123\n").unwrap();

    // 1. Cold sleep (empty LKG, status=0) -> online=false, percentage=None, zero slave RF requests
    let mut empty_lkg = BTreeMap::new();
    let mut tr_cold = MockTransport::new(vec![
        Ok(make_razer_resp(
            0x02,
            0x80,
            0x50,
            0x00,
            0xBF,
            &[0x02, 0x00, 0x00, 0xB7, 0x01, 0x02, 0x90],
        )),
        Ok(make_razer_resp(
            0x02,
            0x81,
            0x03,
            0x00,
            0xC5,
            &[0x02, 0x02, 0x90],
        )),
    ]);
    let out_cold = probe_razer_dongle_with_transport_at(
        tmp.path(),
        &mut tr_cold,
        0x1532,
        0x0290,
        700,
        Duration::ZERO,
        &mut empty_lkg,
    );
    assert_eq!(out_cold.len(), 2);
    assert!(!out_cold[1].online);
    assert_eq!(out_cold[1].percentage, None);
    assert_eq!(out_cold[1].name, "Razer DeathAdder V3 Pro");
    assert!(tr_cold.requests.iter().all(|r| (r[1] & 0x80) != 0));

    // 2. Legacy 1532:0290:tx1f LKG migration when sleeping -> preserves 72%, upgrades name
    let mut legacy_lkg = BTreeMap::new();
    legacy_lkg.insert(
        "1532:0290:tx1f".to_string(),
        RazerLkgEntry {
            serial: "TESTMOUSE000001".to_string(),
            name: "Razer Wireless Mouse".to_string(),
            kind: PeripheralKind::Mouse,
            percentage: 72,
            last_seen_epoch: 500,
        },
    );
    let mut tr_legacy = MockTransport::new(vec![
        Ok(make_razer_resp(
            0x02,
            0x80,
            0x50,
            0x00,
            0xBF,
            &[0x02, 0x00, 0x00, 0xB7, 0x01, 0x02, 0x90],
        )),
        Ok(make_razer_resp(
            0x02,
            0x81,
            0x03,
            0x00,
            0xC5,
            &[0x02, 0x02, 0x90],
        )),
    ]);
    let out_legacy = probe_razer_dongle_with_transport_at(
        tmp.path(),
        &mut tr_legacy,
        0x1532,
        0x0290,
        705,
        Duration::ZERO,
        &mut legacy_lkg,
    );
    assert_eq!(out_legacy.len(), 2);
    assert!(!out_legacy[1].online);
    assert_eq!(out_legacy[1].percentage, Some(72));
    assert_eq!(out_legacy[1].name, "Razer DeathAdder V3 Pro");

    // 3. Connected secondary returning pct==0 && charging==Some(false) -> offline/asleep guard
    let mut tr_zero = MockTransport::new(vec![
        Ok(make_razer_resp(
            0x02,
            0x80,
            0x50,
            0x00,
            0xBF,
            &[0x02, 0x01, 0x00, 0xB7, 0x01, 0x02, 0x90],
        )),
        Ok(make_razer_resp(
            0x02,
            0x81,
            0x03,
            0x00,
            0xC5,
            &[0x02, 0x02, 0x90],
        )),
        Ok(make_razer_resp(
            0x02,
            0x02,
            0x16,
            0x00,
            0x82,
            b"TESTMOUSE000001",
        )),
        Ok(make_razer_resp(0x02, 0x03, 0x02, 0x07, 0x80, &[0x00, 0x00])),
        Ok(make_razer_resp(0x02, 0x04, 0x02, 0x07, 0x84, &[0x00, 0x00])),
    ]);
    let out_zero = probe_razer_dongle_with_transport_at(
        tmp.path(),
        &mut tr_zero,
        0x1532,
        0x0290,
        710,
        Duration::ZERO,
        &mut legacy_lkg,
    );
    assert_eq!(out_zero.len(), 2);
    assert!(!out_zero[1].online);
    assert_eq!(out_zero[1].percentage, Some(72));
    assert_eq!(out_zero[1].name, "Razer DeathAdder V3 Pro");

    // 4. No OpenRazer sysfs -> DualLink probes primary 0x0290 on master tx (0x82..0x86)
    let tmp_no_or = TempDir::new().unwrap();
    let mut tr_primary = MockTransport::new(vec![
        Ok(make_razer_resp(
            0x02,
            0x80,
            0x50,
            0x00,
            0xBF,
            &[0x02, 0x00, 0x00, 0xB7, 0x01, 0x02, 0x90],
        )),
        Ok(make_razer_resp(
            0x02,
            0x81,
            0x03,
            0x00,
            0xC5,
            &[0x02, 0x02, 0x90],
        )),
        Ok(make_razer_resp(0x02, 0x82, 0x16, 0x00, 0x82, b"KBD999")),
        Ok(make_razer_resp(0x02, 0x83, 0x02, 0x07, 0x80, &[0x00, 0x99])),
        Ok(make_razer_resp(0x02, 0x84, 0x02, 0x07, 0x84, &[0x00, 0x00])),
        Ok(make_razer_resp(0x02, 0x85, 0x01, 0x07, 0x82, &[0x19])),
        Ok(make_razer_resp(0x02, 0x86, 0x02, 0x07, 0x83, &[0x01, 0x2C])),
    ]);
    let mut lkg_no_or = BTreeMap::new();
    let out_primary = probe_razer_dongle_with_transport_at(
        tmp_no_or.path(),
        &mut tr_primary,
        0x1532,
        0x0290,
        720,
        Duration::ZERO,
        &mut lkg_no_or,
    );
    assert_eq!(out_primary.len(), 2);
    assert!(!out_primary[0].online);
    assert_eq!(out_primary[0].name, "Razer DeathAdder V3 Pro");
    assert!(out_primary[1].online);
    assert_eq!(out_primary[1].name, "Razer DeathStalker V2 Pro");
    assert_eq!(out_primary[1].percentage, Some(60));
}

#[test]
fn test_peripheral_mode_and_topology_telemetry() {
    // 1. parse_razer_polling_rate: all valid divisors + unsupported + error
    for (divisor, expected_hz) in [
        (1u8, 1000u16),
        (2, 500),
        (3, 333),
        (4, 250),
        (5, 200),
        (8, 125),
        (10, 100),
    ] {
        let resp = make_razer_resp(0x02, 0x1f, 0x01, 0x00, 0x85, &[divisor]);
        assert_eq!(
            parse_razer_polling_rate(&resp, 0x1f).unwrap(),
            Some(expected_hz)
        );
    }
    for bad_div in [0u8, 6, 255] {
        let resp = make_razer_resp(0x02, 0x1f, 0x01, 0x00, 0x85, &[bad_div]);
        assert_eq!(parse_razer_polling_rate(&resp, 0x1f).unwrap(), None);
    }
    let bad_tx = make_razer_resp(0x02, 0x9f, 0x01, 0x00, 0x85, &[1]);
    assert_eq!(
        parse_razer_polling_rate(&bad_tx, 0x1f),
        Err(RazerResponseError::HeaderMismatch)
    );

    // 2. parse_razer_dpi_xy: symmetric, asymmetric, zero-X, zero-Y, error
    let dpi_800 = make_razer_resp(
        0x02,
        0x1f,
        0x07,
        0x04,
        0x85,
        &[0x00, 0x03, 0x20, 0x03, 0x20, 0x00, 0x00],
    );
    assert_eq!(
        parse_razer_dpi_xy(&dpi_800, 0x1f).unwrap(),
        Some((800, 800))
    );
    let dpi_asym = make_razer_resp(
        0x02,
        0x1f,
        0x07,
        0x04,
        0x85,
        &[0x00, 0x03, 0x20, 0x04, 0xB0, 0x00, 0x00],
    );
    assert_eq!(
        parse_razer_dpi_xy(&dpi_asym, 0x1f).unwrap(),
        Some((800, 1200))
    );
    let dpi_zero_x = make_razer_resp(
        0x02,
        0x1f,
        0x07,
        0x04,
        0x85,
        &[0x00, 0x00, 0x00, 0x03, 0x20, 0x00, 0x00],
    );
    assert_eq!(parse_razer_dpi_xy(&dpi_zero_x, 0x1f).unwrap(), None);
    let dpi_zero_y = make_razer_resp(
        0x02,
        0x1f,
        0x07,
        0x04,
        0x85,
        &[0x00, 0x03, 0x20, 0x00, 0x00, 0x00, 0x00],
    );
    assert_eq!(parse_razer_dpi_xy(&dpi_zero_y, 0x1f).unwrap(), None);
    assert_eq!(
        parse_razer_dpi_xy(&dpi_800, 0x9f),
        Err(RazerResponseError::HeaderMismatch)
    );

    // 3. parse_razer_firmware
    let fw_kbd = make_razer_resp(0x02, 0x9f, 0x02, 0x00, 0x81, &[0x01, 0x05]);
    assert_eq!(
        parse_razer_firmware(&fw_kbd, 0x9f).unwrap().as_deref(),
        Some("v1.05")
    );
    let fw_mouse = make_razer_resp(0x02, 0x1f, 0x02, 0x00, 0x81, &[0x02, 0x01]);
    assert_eq!(
        parse_razer_firmware(&fw_mouse, 0x1f).unwrap().as_deref(),
        Some("v2.01")
    );
    let fw_zero = make_razer_resp(0x02, 0x9f, 0x02, 0x00, 0x81, &[0x00, 0x00]);
    assert_eq!(parse_razer_firmware(&fw_zero, 0x9f).unwrap(), None);
    let fw_zero_major = make_razer_resp(0x02, 0x9f, 0x02, 0x00, 0x81, &[0x00, 0x05]);
    assert_eq!(
        parse_razer_firmware(&fw_zero_major, 0x9f)
            .unwrap()
            .as_deref(),
        Some("v0.05")
    );
    let fw_zero_minor = make_razer_resp(0x02, 0x9f, 0x02, 0x00, 0x81, &[0x01, 0x00]);
    assert_eq!(
        parse_razer_firmware(&fw_zero_minor, 0x9f)
            .unwrap()
            .as_deref(),
        Some("v1.00")
    );
    assert_eq!(
        parse_razer_firmware(&fw_mouse, 0x9f),
        Err(RazerResponseError::HeaderMismatch)
    );

    // 4. format_peripheral_entry with telemetry
    let mut mouse = PeripheralBattery {
        name: "Razer DeathAdder V3 Pro".into(),
        kind: PeripheralKind::Mouse,
        percentage: Some(98),
        charging: Some(false),
        online: true,
        source: PeripheralSource::RazerHidraw,
        last_seen_epoch: Some(100),
        capacity_level: None,
        low_battery_threshold_pct: None,
        idle_timer_secs: Some(300),
        polling_hz: Some(500),
        dpi_xy: Some((800, 800)),
        firmware_version: Some("v2.01".into()),
        shared_dongle: true,
        dongle_pid: Some(0x0290),
    };
    assert_eq!(
        format_peripheral_entry(&mouse),
        "Razer DeathAdder V3 Pro 98% (500Hz · 800 DPI)"
    );
    mouse.dpi_xy = Some((800, 1200));
    assert_eq!(
        format_peripheral_entry(&mouse),
        "Razer DeathAdder V3 Pro 98% (500Hz · 800x1200 DPI)"
    );
    mouse.charging = Some(true);
    mouse.dpi_xy = Some((800, 800));
    assert_eq!(
        format_peripheral_entry(&mouse),
        "Razer DeathAdder V3 Pro 98% (charging · 500Hz · 800 DPI)"
    );
    mouse.online = false;
    assert_eq!(
        format_peripheral_entry(&mouse),
        "Razer DeathAdder V3 Pro: offline (last 98%)"
    );

    let kbd = PeripheralBattery {
        name: "Razer DeathStalker V2 Pro".into(),
        kind: PeripheralKind::Keyboard,
        percentage: Some(61),
        charging: Some(false),
        online: true,
        source: PeripheralSource::RazerHidraw,
        last_seen_epoch: Some(100),
        capacity_level: None,
        low_battery_threshold_pct: None,
        idle_timer_secs: None,
        polling_hz: Some(1000),
        dpi_xy: None,
        firmware_version: Some("v1.05".into()),
        shared_dongle: true,
        dongle_pid: Some(0x0290),
    };
    assert_eq!(
        format_peripheral_entry(&kbd),
        "Razer DeathStalker V2 Pro 61% (1000Hz)"
    );

    // 5. OpenRazer sysfs poll_rate & firmware_version (v0.0 ignored, valid accepted)
    let tmp = TempDir::new().unwrap();
    let iface = tmp
        .path()
        .join("sys/bus/hid/drivers/razerkbd/0003:1532:0290.0004");
    fs::create_dir_all(&iface).unwrap();
    fs::write(iface.join("charge_level"), "156\n").unwrap();
    fs::write(iface.join("charge_status"), "0\n").unwrap();
    fs::write(iface.join("device_type"), "Razer DeathStalker V2 Pro\n").unwrap();
    fs::write(iface.join("device_serial"), "KBD123\n").unwrap();
    fs::write(iface.join("poll_rate"), "500\n").unwrap();
    fs::write(iface.join("firmware_version"), "v0.0\n").unwrap();
    let mut lkg = BTreeMap::new();
    let or_kbd = read_openrazer_keyboard_at(tmp.path(), 0x1532, 0x0290, 800, &mut lkg).unwrap();
    assert_eq!(or_kbd.polling_hz, Some(500));
    assert_eq!(or_kbd.firmware_version, None);
    assert_eq!(or_kbd.dongle_pid, Some(0x0290));

    fs::write(iface.join("poll_rate"), "8001\n").unwrap();
    fs::write(iface.join("firmware_version"), "v1.05\n").unwrap();
    let or_kbd2 = read_openrazer_keyboard_at(tmp.path(), 0x1532, 0x0290, 801, &mut lkg).unwrap();
    assert_eq!(or_kbd2.polling_hz, None);
    assert_eq!(or_kbd2.firmware_version.as_deref(), Some("v1.05"));

    fs::write(iface.join("poll_rate"), "8000\n").unwrap();
    fs::write(iface.join("firmware_version"), "v0.00\n").unwrap();
    let or_kbd3 = read_openrazer_keyboard_at(tmp.path(), 0x1532, 0x0290, 802, &mut lkg).unwrap();
    assert_eq!(or_kbd3.polling_hz, Some(8000));
    assert_eq!(or_kbd3.firmware_version, None);

    // 6. Serde backward compatibility without new fields
    let legacy_json = r#"{
        "name": "Legacy",
        "kind": "mouse",
        "percentage": 75,
        "online": true,
        "source": "razer_hidraw"
    }"#;
    let parsed: PeripheralBattery = serde_json::from_str(legacy_json).unwrap();
    assert_eq!(parsed.polling_hz, None);
    assert_eq!(parsed.dpi_xy, None);
    assert_eq!(parsed.firmware_version, None);
    assert!(!parsed.shared_dongle);
    assert_eq!(parsed.dongle_pid, None);

    // 7. Cache state delta detection on new telemetry fields
    let base_cache = PeripheralBatteryCache {
        schema_version: 1,
        updated_epoch: 100,
        devices: vec![kbd.clone()],
        ..Default::default()
    };
    let mut changed_kbd = kbd;
    changed_kbd.polling_hz = Some(500);
    let next_cache = PeripheralBatteryCache {
        schema_version: 1,
        updated_epoch: 101,
        devices: vec![changed_kbd],
        ..Default::default()
    };
    assert!(peripheral_cache_state_changed(
        Some(&base_cache),
        &next_cache
    ));

    // 8. Single-device DualLink dongle reports shared_dongle = false
    let tmp_single = TempDir::new().unwrap();
    let mut tr_single = MockTransport::new(vec![
        Ok(make_razer_resp(
            0x02,
            0x80,
            0x50,
            0x00,
            0xBF,
            &[0x01, 0x01, 0x02, 0x90],
        )),
        Ok(make_razer_resp(
            0x02,
            0x81,
            0x03,
            0x00,
            0xC5,
            &[0x02, 0x02, 0x90],
        )),
        Ok(make_razer_resp(0x02, 0x82, 0x16, 0x00, 0x82, b"KBD111")),
        Ok(make_razer_resp(0x02, 0x83, 0x02, 0x07, 0x80, &[0x00, 0x99])),
        Ok(make_razer_resp(0x02, 0x84, 0x02, 0x07, 0x84, &[0x00, 0x00])),
        Ok(make_razer_resp(0x02, 0x85, 0x01, 0x07, 0x82, &[0xff])),
        Ok(make_razer_resp(0x02, 0x86, 0x02, 0x07, 0x83, &[0x03, 0x84])),
        Ok(make_razer_resp(0x02, 0x87, 0x01, 0x00, 0x85, &[0x01])),
        Ok(make_razer_resp(0x02, 0x88, 0x02, 0x00, 0x81, &[0x01, 0x05])),
    ]);
    let mut lkg_single = BTreeMap::new();
    let out_single = probe_razer_dongle_with_transport_at(
        tmp_single.path(),
        &mut tr_single,
        0x1532,
        0x0290,
        900,
        Duration::ZERO,
        &mut lkg_single,
    );
    assert_eq!(out_single.len(), 1);
    assert!(!out_single[0].shared_dongle);
    assert_eq!(out_single[0].dongle_pid, Some(0x0290));
}

#[test]
fn test_option_a_prime_tier1link_escalation_backoff_and_deltas_n1_to_n4() {
    let tmp = TempDir::new().unwrap();
    let iface3 = tmp
        .path()
        .join("sys/bus/hid/drivers/razerkbd/0003:1532:0290.0003");
    fs::create_dir_all(&iface3).unwrap();
    fs::write(iface3.join("charge_level"), "150\n").unwrap();
    fs::write(iface3.join("charge_status"), "0\n").unwrap();
    fs::write(
        iface3.join("device_type"),
        "Razer DeathStalker V2 Pro (Wireless)\n",
    )
    .unwrap();
    fs::write(iface3.join("poll_rate"), "1000\n").unwrap();
    fs::write(iface3.join("firmware_version"), "v1.05\n").unwrap();

    // 1. D2: When 0x00/0xBF reports primary 0x0290 connected=false, razerkbd is NOT read even if charge_level>0
    let mut lkg = BTreeMap::new();
    lkg.insert(
        "1532:0290:pid0290".to_string(),
        RazerLkgEntry {
            serial: String::new(),
            name: "Razer DeathStalker V2 Pro (Wireless)".into(),
            kind: PeripheralKind::Keyboard,
            percentage: 59,
            last_seen_epoch: 100,
        },
    );
    let mut tracker = PeripheralLinkTracker::default();
    let mut dctx_asleep = RazerDongleProbeCtx {
        sys_root: tmp.path(),
        vid: 0x1532,
        pid: 0x0290,
        now_epoch: 200,
        retry_backoff: Duration::ZERO,
        lkg_map: &mut lkg,
        prev_tier2: &[],
        tracker: &mut tracker,
    };
    let mut tr_asleep = MockTransport::new(vec![
        Ok(make_razer_resp(
            0x02,
            0x80,
            0x50,
            0x00,
            0xBF,
            &[0x02, 0x00, 0x00, 0xB7, 0x00, 0x02, 0x90],
        )),
        Ok(make_razer_resp(
            0x02,
            0x81,
            0x03,
            0x00,
            0xC5,
            &[0x02, 0x02, 0x90],
        )),
    ]);
    let out_asleep = probe_razer_dongle_with_tracker_at(&mut dctx_asleep, &mut tr_asleep).unwrap();
    assert_eq!(out_asleep.len(), 2);
    assert!(!out_asleep[0].online);
    assert!(!out_asleep[1].online);
    assert_eq!(out_asleep[1].percentage, Some(59));

    // Steady Tier1Link when both remain disconnected -> does not escalate
    let both_off = vec![
        DualLinkEntry {
            pid: 0x00B7,
            connected: false,
        },
        DualLinkEntry {
            pid: 0x0290,
            connected: false,
        },
    ];
    assert!(!evaluate_duallink_escalation(
        0x0290,
        &both_off,
        &mut tracker
    ));

    // Unexpected discrepancy (!connected while last_emitted_online == Some(true)) -> escalates
    tracker
        .slots
        .get_mut(&(0x0290, 0x0290))
        .unwrap()
        .last_emitted_online = Some(true);
    assert!(evaluate_duallink_escalation(
        0x0290,
        &both_off,
        &mut tracker
    ));
    tracker
        .slots
        .get_mut(&(0x0290, 0x0290))
        .unwrap()
        .last_emitted_online = Some(false);

    // 2. N4 DualLink: empty existing.serial does NOT suppress offline 0x00B7 with empty serial;
    //    non-empty existing.serial DOES deduplicate matching 0x00B7 serial.
    lkg.insert(
        "1532:0290:pid00b7".to_string(),
        RazerLkgEntry {
            serial: String::new(),
            name: "Razer DeathAdder V3 Pro".into(),
            kind: PeripheralKind::Mouse,
            percentage: 42,
            last_seen_epoch: 150,
        },
    );
    let mut seq = 0u8;
    let mut tr_n4_empty = MockTransport::new(vec![Ok(make_razer_resp(
        0x02,
        0x80,
        0x03,
        0x00,
        0xC5,
        &[0x02, 0x02, 0x90],
    ))]);
    let mut dctx_n4_empty = RazerDongleProbeCtx {
        sys_root: tmp.path(),
        vid: 0x1532,
        pid: 0x0290,
        now_epoch: 210,
        retry_backoff: Duration::ZERO,
        lkg_map: &mut lkg,
        prev_tier2: &[],
        tracker: &mut tracker,
    };
    let out_n4_empty = probe_razer_duallink_entries_at(
        &mut dctx_n4_empty,
        &mut tr_n4_empty,
        &mut seq,
        vec![
            DualLinkEntry {
                pid: 0x00B7,
                connected: false,
            },
            DualLinkEntry {
                pid: 0x0290,
                connected: true,
            },
        ],
    );
    assert_eq!(out_n4_empty.len(), 2);
    assert!(out_n4_empty[0].online);
    assert!(!out_n4_empty[1].online);
    assert_eq!(out_n4_empty[1].percentage, Some(42));

    // Now set non-empty serial on pid0290; secondary reporting the same serial must be deduplicated
    lkg.get_mut("1532:0290:pid0290").unwrap().serial = "KBD_SHARED_SER".into();
    let mut seq2 = 0u8;
    let mut tr_n4_nonempty = MockTransport::new(vec![
        Ok(make_razer_resp(
            0x02,
            0x80,
            0x03,
            0x00,
            0xC5,
            &[0x02, 0x02, 0x90],
        )),
        Ok(make_razer_resp(
            0x02,
            0x01,
            0x16,
            0x00,
            0x82,
            b"KBD_SHARED_SER",
        )),
    ]);
    let mut dctx_n4_nonempty = RazerDongleProbeCtx {
        sys_root: tmp.path(),
        vid: 0x1532,
        pid: 0x0290,
        now_epoch: 215,
        retry_backoff: Duration::ZERO,
        lkg_map: &mut lkg,
        prev_tier2: &[],
        tracker: &mut tracker,
    };
    let out_n4_nonempty = probe_razer_duallink_entries_at(
        &mut dctx_n4_nonempty,
        &mut tr_n4_nonempty,
        &mut seq2,
        vec![
            DualLinkEntry {
                pid: 0x00B7,
                connected: true,
            },
            DualLinkEntry {
                pid: 0x0290,
                connected: true,
            },
        ],
    );
    assert_eq!(out_n4_nonempty.len(), 1);
    assert_eq!(out_n4_nonempty[0].kind, PeripheralKind::Keyboard);

    // 3. N4 Legacy 0x05 fallback: empty vs non-empty existing.serial
    let mut lkg_leg_empty = BTreeMap::new();
    lkg_leg_empty.insert(
        "1532:0290:tx1f".to_string(),
        RazerLkgEntry {
            serial: String::new(),
            name: "Razer Mouse".into(),
            kind: PeripheralKind::Mouse,
            percentage: 66,
            last_seen_epoch: 180,
        },
    );
    let mut tr_leg_empty = MockTransport::new(vec![
        Ok(make_razer_resp(0x05, 0x80, 0x50, 0x00, 0xBF, b"")),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
    ]);
    let mut dctx_leg_empty = RazerDongleProbeCtx {
        sys_root: tmp.path(),
        vid: 0x1532,
        pid: 0x0290,
        now_epoch: 220,
        retry_backoff: Duration::ZERO,
        lkg_map: &mut lkg_leg_empty,
        prev_tier2: &[],
        tracker: &mut tracker,
    };
    let out_leg_empty =
        probe_razer_dongle_with_tracker_at(&mut dctx_leg_empty, &mut tr_leg_empty).unwrap();
    assert_eq!(out_leg_empty.len(), 2);
    assert_eq!(out_leg_empty[1].percentage, Some(66));

    lkg_leg_empty.get_mut("1532:0290:pid0290").unwrap().serial = "KBD_LEG_DUP".into();
    let mut tr_leg_nonempty = MockTransport::new(vec![
        Ok(make_razer_resp(0x05, 0x80, 0x50, 0x00, 0xBF, b"")),
        Ok(make_razer_resp(
            0x02,
            0x1f,
            0x16,
            0x00,
            0x82,
            b"KBD_LEG_DUP",
        )),
    ]);
    let mut dctx_leg_nonempty = RazerDongleProbeCtx {
        sys_root: tmp.path(),
        vid: 0x1532,
        pid: 0x0290,
        now_epoch: 225,
        retry_backoff: Duration::ZERO,
        lkg_map: &mut lkg_leg_empty,
        prev_tier2: &[],
        tracker: &mut tracker,
    };
    let out_leg_nonempty =
        probe_razer_dongle_with_tracker_at(&mut dctx_leg_nonempty, &mut tr_leg_nonempty).unwrap();
    assert_eq!(out_leg_nonempty.len(), 1);

    // 4. D4: Non-0x05 0xBF failure returns None (retain state); empty 0xBF (count=0) falls back to legacy slots
    let mut tr_bf_empty = MockTransport::new(vec![
        Ok(make_razer_resp(0x02, 0x80, 0x50, 0x00, 0xBF, &[0x00])),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
    ]);
    let mut dctx_bf_empty = RazerDongleProbeCtx {
        sys_root: tmp.path(),
        vid: 0x1532,
        pid: 0x0290,
        now_epoch: 228,
        retry_backoff: Duration::ZERO,
        lkg_map: &mut lkg,
        prev_tier2: &[],
        tracker: &mut tracker,
    };
    let out_bf_empty =
        probe_razer_dongle_with_tracker_at(&mut dctx_bf_empty, &mut tr_bf_empty).unwrap();
    assert_eq!(out_bf_empty.len(), 1);
    assert_eq!(out_bf_empty[0].kind, PeripheralKind::Keyboard);

    let mut tr_bf_err = MockTransport::new(vec![
        Ok(make_razer_resp(0x01, 0x80, 0x50, 0x00, 0xBF, b"")),
        Ok(make_razer_resp(0x01, 0x80, 0x50, 0x00, 0xBF, b"")),
        Ok(make_razer_resp(0x01, 0x80, 0x50, 0x00, 0xBF, b"")),
    ]);
    let mut dctx_bf_err = RazerDongleProbeCtx {
        sys_root: tmp.path(),
        vid: 0x1532,
        pid: 0x0290,
        now_epoch: 230,
        retry_backoff: Duration::ZERO,
        lkg_map: &mut lkg,
        prev_tier2: &[],
        tracker: &mut tracker,
    };
    assert!(probe_razer_dongle_with_tracker_at(&mut dctx_bf_err, &mut tr_bf_err).is_none());

    // 5. N3 + D1 backoff: 1-miss retention on transient slave error, immediate offline on reject_zero_unplugged,
    //    and exponential backoff (60s -> 120s -> 240s -> 600s)
    let online_mouse = PeripheralBattery {
        name: "Razer DeathAdder V3 Pro".into(),
        kind: PeripheralKind::Mouse,
        percentage: Some(80),
        charging: Some(false),
        online: true,
        source: PeripheralSource::RazerHidraw,
        last_seen_epoch: Some(200),
        capacity_level: None,
        low_battery_threshold_pct: Some(15),
        idle_timer_secs: Some(300),
        polling_hz: Some(500),
        dpi_xy: Some((800, 800)),
        firmware_version: Some("v2.01".into()),
        shared_dongle: true,
        dongle_pid: Some(0x0290),
    };
    let mut trk_n3 = PeripheralLinkTracker::default();
    trk_n3.slots.insert(
        (0x0290, 0x00B7),
        SlotLinkState {
            last_connected: Some(true),
            last_emitted_online: Some(true),
            consecutive_misses: 0,
            mismatch_streak: 0,
            skips_remaining: 0,
        },
    );
    let mut lkg_n3 = BTreeMap::new();
    lkg_n3.insert(
        "1532:0290:pid00b7".to_string(),
        RazerLkgEntry {
            serial: "MSE1".into(),
            name: "Razer DeathAdder V3 Pro".into(),
            kind: PeripheralKind::Mouse,
            percentage: 80,
            last_seen_epoch: 200,
        },
    );
    // Near-miss decoys in prev_n3 for find_retained_online_device (kills && -> || mutants)
    let prev_n3 = vec![
        PeripheralBattery {
            online: false,
            ..online_mouse.clone()
        },
        PeripheralBattery {
            dongle_pid: Some(0x9999),
            ..online_mouse.clone()
        },
        PeripheralBattery {
            kind: PeripheralKind::Keyboard,
            ..online_mouse.clone()
        },
        PeripheralBattery {
            name: "Other Mouse".into(),
            ..online_mouse.clone()
        },
    ];
    assert!(
        find_retained_online_device(
            &prev_n3,
            "Razer DeathAdder V3 Pro",
            PeripheralKind::Mouse,
            Some(0x0290),
        )
        .is_none()
    );
    let mut prev_n3_with_match = prev_n3;
    prev_n3_with_match.push(online_mouse.clone());
    let prev_n3 = prev_n3_with_match;
    // Miss #1 (transient 0x82 busy/timeout) -> retained online, consecutive_misses = 1
    let mut seq_n3 = 0u8;
    let mut tr_miss1 = MockTransport::new(vec![
        Ok(make_razer_resp(
            0x02,
            0x80,
            0x03,
            0x00,
            0xC5,
            &[0x02, 0x02, 0x90],
        )),
        Ok(make_razer_resp(0x01, 0x01, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x01, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x01, 0x16, 0x00, 0x82, b"")),
    ]);
    let mut dctx_m1 = RazerDongleProbeCtx {
        sys_root: tmp.path(),
        vid: 0x1532,
        pid: 0x0290,
        now_epoch: 240,
        retry_backoff: Duration::ZERO,
        lkg_map: &mut lkg_n3,
        prev_tier2: &prev_n3,
        tracker: &mut trk_n3,
    };
    let out_m1 = probe_razer_duallink_entries_at(
        &mut dctx_m1,
        &mut tr_miss1,
        &mut seq_n3,
        vec![
            DualLinkEntry {
                pid: 0x00B7,
                connected: true,
            },
            DualLinkEntry {
                pid: 0x0290,
                connected: true,
            },
        ],
    );
    assert!(out_m1[1].online);
    assert_eq!(trk_n3.slots[&(0x0290, 0x00B7)].consecutive_misses, 1);

    // Miss #2 (transient 0x80 battery fail) -> now emits offline (LKG 80%) and starts backoff (streak=1, skips=0)
    let mut seq_n3_2 = 0u8;
    let mut tr_miss2 = MockTransport::new(vec![
        Ok(make_razer_resp(
            0x02,
            0x80,
            0x03,
            0x00,
            0xC5,
            &[0x02, 0x02, 0x90],
        )),
        Ok(make_razer_resp(0x02, 0x01, 0x16, 0x00, 0x82, b"MSE1")),
        Ok(make_razer_resp(0x04, 0x02, 0x02, 0x07, 0x80, b"")),
    ]);
    let mut dctx_m2 = RazerDongleProbeCtx {
        sys_root: tmp.path(),
        vid: 0x1532,
        pid: 0x0290,
        now_epoch: 245,
        retry_backoff: Duration::ZERO,
        lkg_map: &mut lkg_n3,
        prev_tier2: &prev_n3,
        tracker: &mut trk_n3,
    };
    let out_m2 = probe_razer_duallink_entries_at(
        &mut dctx_m2,
        &mut tr_miss2,
        &mut seq_n3_2,
        vec![
            DualLinkEntry {
                pid: 0x00B7,
                connected: true,
            },
            DualLinkEntry {
                pid: 0x0290,
                connected: true,
            },
        ],
    );
    assert!(!out_m2[1].online);
    assert_eq!(out_m2[1].percentage, Some(80));
    assert_eq!(trk_n3.slots[&(0x0290, 0x00B7)].mismatch_streak, 1);
    assert_eq!(trk_n3.slots[&(0x0290, 0x00B7)].skips_remaining, 0);

    // Backoff progression check: 0->0, 1->0, 2->1 (120s), 3->3 (240s), 4->9 (600s)
    assert_eq!(mismatch_skip_count(0), 0);
    assert_eq!(mismatch_skip_count(1), 0);
    assert_eq!(mismatch_skip_count(2), 1);
    assert_eq!(mismatch_skip_count(3), 3);
    assert_eq!(mismatch_skip_count(4), 9);

    let both_on = vec![
        DualLinkEntry {
            pid: 0x00B7,
            connected: true,
        },
        DualLinkEntry {
            pid: 0x0290,
            connected: true,
        },
    ];
    // streak=1 (skips=0) -> escalates immediately at 60s
    assert!(evaluate_duallink_escalation(0x0290, &both_on, &mut trk_n3));
    // Simulate another failure -> streak=2, skips=1 (120s)
    trk_n3
        .slots
        .get_mut(&(0x0290, 0x00B7))
        .unwrap()
        .mismatch_streak = 2;
    trk_n3
        .slots
        .get_mut(&(0x0290, 0x00B7))
        .unwrap()
        .skips_remaining = 1;
    assert!(!evaluate_duallink_escalation(0x0290, &both_on, &mut trk_n3));
    assert_eq!(trk_n3.slots[&(0x0290, 0x00B7)].skips_remaining, 0);
    assert!(evaluate_duallink_escalation(0x0290, &both_on, &mut trk_n3));

    // Link edge (connected false -> true) resets backoff immediately even if skips_remaining > 0
    trk_n3
        .slots
        .get_mut(&(0x0290, 0x00B7))
        .unwrap()
        .mismatch_streak = 3;
    trk_n3
        .slots
        .get_mut(&(0x0290, 0x00B7))
        .unwrap()
        .skips_remaining = 3;
    let mouse_off_kbd_on = vec![
        DualLinkEntry {
            pid: 0x00B7,
            connected: false,
        },
        DualLinkEntry {
            pid: 0x0290,
            connected: true,
        },
    ];
    assert!(evaluate_duallink_escalation(
        0x0290,
        &mouse_off_kbd_on,
        &mut trk_n3
    ));
    assert_eq!(trk_n3.slots[&(0x0290, 0x00B7)].mismatch_streak, 0);
    assert_eq!(trk_n3.slots[&(0x0290, 0x00B7)].skips_remaining, 0);

    // N3 non-transient reject_zero_unplugged: even with consecutive_misses=0 & online prev_tier2, emits offline immediately
    trk_n3.slots.insert(
        (0x0290, 0x00B7),
        SlotLinkState {
            last_connected: Some(true),
            last_emitted_online: Some(true),
            consecutive_misses: 0,
            mismatch_streak: 0,
            skips_remaining: 0,
        },
    );
    let mut seq_n3_zero = 0u8;
    let mut tr_zero_unplug = MockTransport::new(vec![
        Ok(make_razer_resp(
            0x02,
            0x80,
            0x03,
            0x00,
            0xC5,
            &[0x02, 0x02, 0x90],
        )),
        Ok(make_razer_resp(0x02, 0x01, 0x16, 0x00, 0x82, b"MSE1")),
        Ok(make_razer_resp(0x02, 0x02, 0x02, 0x07, 0x80, &[0x00, 0x00])),
        Ok(make_razer_resp(0x02, 0x03, 0x02, 0x07, 0x84, &[0x00, 0x00])),
    ]);
    let mut dctx_zu = RazerDongleProbeCtx {
        sys_root: tmp.path(),
        vid: 0x1532,
        pid: 0x0290,
        now_epoch: 250,
        retry_backoff: Duration::ZERO,
        lkg_map: &mut lkg_n3,
        prev_tier2: &prev_n3,
        tracker: &mut trk_n3,
    };
    let out_zu = probe_razer_duallink_entries_at(
        &mut dctx_zu,
        &mut tr_zero_unplug,
        &mut seq_n3_zero,
        both_on,
    );
    assert!(!out_zu[1].online);
    assert_eq!(out_zu[1].percentage, Some(80));
}

#[test]
fn test_n1_hotplug_prune_and_n2_multidongle_tier1link_shared_dongle_and_order() {
    let tmp = TempDir::new().unwrap();
    let lock_path = tmp.path().join("run/razer.lock");
    let mut lkg = BTreeMap::new();
    let mut tracker = PeripheralLinkTracker::default();

    // Seed tracker for dongle 0x0290; N1: unplugged (nodes empty) prunes tracker.slots
    tracker.slots.insert(
        (0x0290, 0x0290),
        SlotLinkState {
            last_connected: Some(true),
            last_emitted_online: Some(true),
            ..Default::default()
        },
    );
    let mut hctx_empty = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Tier1Link,
        now_epoch: 300,
        lkg_map: &mut lkg,
        prev_tier2: &[],
        tracker: &mut tracker,
    };
    let res_empty =
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_empty, &[], |_| unreachable!()).unwrap();
    assert_eq!(res_empty, (Vec::new(), false));
    assert!(tracker.slots.is_empty());
    let mut hctx_empty_full = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Full,
        now_epoch: 301,
        lkg_map: &mut lkg,
        prev_tier2: &[],
        tracker: &mut tracker,
    };
    let res_empty_full =
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_empty_full, &[], |_| unreachable!())
            .unwrap();
    assert_eq!(res_empty_full, (Vec::new(), true));

    // Full mode with working transport vs 0xBF error (retains state on None)
    let single_node = vec![(0x1532, 0x0290, PathBuf::from("/dev/hidraw_full"))];
    let mut hctx_full_ok = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Full,
        now_epoch: 302,
        lkg_map: &mut lkg,
        prev_tier2: &[],
        tracker: &mut tracker,
    };
    let (out_full_ok, esc_full_ok) =
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_full_ok, &single_node, |_| {
            Ok(Box::new(MockTransport::new(vec![
                Ok(make_razer_resp(
                    0x02,
                    0x80,
                    0x50,
                    0x00,
                    0xBF,
                    &[0x01, 0x00, 0x02, 0x90],
                )),
                Ok(make_razer_resp(
                    0x02,
                    0x81,
                    0x03,
                    0x00,
                    0xC5,
                    &[0x02, 0x02, 0x90],
                )),
            ])))
        })
        .unwrap();
    assert!(esc_full_ok);
    assert_eq!(out_full_ok.len(), 1);
    assert!(!out_full_ok[0].online);

    assert!(
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_full_ok, &single_node, |_| {
            Ok(Box::new(MockTransport::new(vec![Err(
                std::io::Error::other("bf io err"),
            )])))
        })
        .is_none()
    );

    // N1 selective prune: when only 0x0290 is in nodes, 0x0290 is retained and stale 0x0291 is pruned
    tracker.slots.insert(
        (0x0290, 0x0290),
        SlotLinkState {
            last_connected: Some(false),
            last_emitted_online: Some(false),
            ..Default::default()
        },
    );
    tracker.slots.insert(
        (0x0291, 0x0291),
        SlotLinkState {
            last_connected: Some(true),
            last_emitted_online: Some(true),
            ..Default::default()
        },
    );
    let mut hctx_prune_one = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Tier1Link,
        now_epoch: 305,
        lkg_map: &mut lkg,
        prev_tier2: &[],
        tracker: &mut tracker,
    };
    assert!(
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_prune_one, &single_node, |_| {
            Ok(Box::new(MockTransport::new(vec![Ok(make_razer_resp(
                0x02,
                0x80,
                0x50,
                0x00,
                0xBF,
                &[0x01, 0x00, 0x02, 0x90],
            ))])))
        })
        .is_none()
    );
    assert!(tracker.slots.contains_key(&(0x0290, 0x0290)));
    assert!(!tracker.slots.contains_key(&(0x0291, 0x0291)));
    tracker.slots.clear();

    // N2: Multi-dongle Tier1Link with Unchanged dongle0 (entries.len() == 1 vs 2) and Escalating dongle1
    let nodes = vec![
        (0x1532, 0x0291, PathBuf::from("/dev/hidraw_a")),
        (0x1532, 0x0290, PathBuf::from("/dev/hidraw_b")),
    ];

    // Subcase A: Unchanged dongle0 has entries.len() == 1 and prev_for_pid is EMPTY -> shared_dongle MUST be false (kills > -> >= and > -> ==)
    tracker.slots.insert(
        (0x0291, 0x0291),
        SlotLinkState {
            last_connected: Some(false),
            last_emitted_online: Some(false),
            ..Default::default()
        },
    );
    let mut hctx_len1 = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Tier1Link,
        now_epoch: 310,
        lkg_map: &mut lkg,
        prev_tier2: &[],
        tracker: &mut tracker,
    };
    let (out_len1, esc1) = probe_razer_hyperspeed_with_nodes_at(&mut hctx_len1, &nodes, |p| {
        if p.ends_with("hidraw_a") {
            Ok(Box::new(MockTransport::new(vec![Ok(make_razer_resp(
                0x02,
                0x80,
                0x50,
                0x00,
                0xBF,
                &[0x01, 0x00, 0x02, 0x91],
            ))])))
        } else {
            Ok(Box::new(MockTransport::new(vec![
                Ok(make_razer_resp(
                    0x02,
                    0x80,
                    0x50,
                    0x00,
                    0xBF,
                    &[0x01, 0x00, 0x02, 0x90],
                )),
                Ok(make_razer_resp(
                    0x02,
                    0x81,
                    0x03,
                    0x00,
                    0xC5,
                    &[0x02, 0x02, 0x90],
                )),
            ])))
        }
    })
    .unwrap();
    assert!(esc1);
    assert_eq!(out_len1.len(), 2);
    assert_eq!(out_len1[0].dongle_pid, Some(0x0291));
    assert!(!out_len1[0].shared_dongle);
    assert_eq!(out_len1[1].dongle_pid, Some(0x0290));

    // Subcase B: Unchanged dongle0 has entries.len() == 2 and prev_for_pid is EMPTY -> shared_dongle MUST be true (kills > -> == and > -> <)
    tracker.slots.insert(
        (0x0291, 0x00B6),
        SlotLinkState {
            last_connected: Some(false),
            last_emitted_online: Some(false),
            ..Default::default()
        },
    );
    tracker.slots.remove(&(0x0290, 0x0290));
    let mut hctx_len2 = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Tier1Link,
        now_epoch: 320,
        lkg_map: &mut lkg,
        prev_tier2: &[],
        tracker: &mut tracker,
    };
    let (out_len2, esc2) = probe_razer_hyperspeed_with_nodes_at(&mut hctx_len2, &nodes, |p| {
        if p.ends_with("hidraw_a") {
            Ok(Box::new(MockTransport::new(vec![Ok(make_razer_resp(
                0x02,
                0x80,
                0x50,
                0x00,
                0xBF,
                &[0x02, 0x00, 0x00, 0xB6, 0x00, 0x02, 0x91],
            ))])))
        } else {
            Ok(Box::new(MockTransport::new(vec![
                Ok(make_razer_resp(
                    0x02,
                    0x80,
                    0x50,
                    0x00,
                    0xBF,
                    &[0x01, 0x00, 0x02, 0x90],
                )),
                Ok(make_razer_resp(
                    0x02,
                    0x81,
                    0x03,
                    0x00,
                    0xC5,
                    &[0x02, 0x02, 0x90],
                )),
            ])))
        }
    })
    .unwrap();
    assert!(esc2);
    assert_eq!(out_len2.len(), 3);
    assert_eq!(out_len2[0].dongle_pid, Some(0x0291));
    assert!(out_len2[0].shared_dongle);
    assert_eq!(out_len2[1].dongle_pid, Some(0x0291));
    assert!(out_len2[1].shared_dongle);
    assert_eq!(out_len2[2].dongle_pid, Some(0x0290));

    // Subcase C: Legacy 0x05 unchanged sibling preserves order & prev_for_pid; steady Tier1Link returns None
    let prev_legacy_sibling = vec![PeripheralBattery {
        name: "Legacy Dongle A".into(),
        kind: PeripheralKind::Keyboard,
        percentage: Some(77),
        charging: Some(false),
        online: true,
        source: PeripheralSource::RazerHidraw,
        last_seen_epoch: Some(300),
        capacity_level: None,
        low_battery_threshold_pct: None,
        idle_timer_secs: None,
        polling_hz: None,
        dpi_xy: None,
        firmware_version: None,
        shared_dongle: false,
        dongle_pid: Some(0x0291),
    }];
    tracker.slots.remove(&(0x0290, 0x0290));
    let mut hctx_leg = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Tier1Link,
        now_epoch: 330,
        lkg_map: &mut lkg,
        prev_tier2: &prev_legacy_sibling,
        tracker: &mut tracker,
    };
    let (out_leg, esc_leg) = probe_razer_hyperspeed_with_nodes_at(&mut hctx_leg, &nodes, |p| {
        if p.ends_with("hidraw_a") {
            Ok(Box::new(MockTransport::new(vec![Ok(make_razer_resp(
                0x05, 0x80, 0x50, 0x00, 0xBF, b"",
            ))])))
        } else {
            Ok(Box::new(MockTransport::new(vec![
                Ok(make_razer_resp(
                    0x02,
                    0x80,
                    0x50,
                    0x00,
                    0xBF,
                    &[0x01, 0x00, 0x02, 0x90],
                )),
                Ok(make_razer_resp(
                    0x02,
                    0x81,
                    0x03,
                    0x00,
                    0xC5,
                    &[0x02, 0x02, 0x90],
                )),
            ])))
        }
    })
    .unwrap();
    assert!(esc_leg);
    assert_eq!(out_leg.len(), 2);
    assert_eq!(out_leg[0].name, "Legacy Dongle A");
    assert_eq!(out_leg[0].dongle_pid, Some(0x0291));
    assert_eq!(out_leg[1].dongle_pid, Some(0x0290));

    // Steady Tier1Link on dongle0 (0x05) + dongle1 (unchanged) -> None
    let mut hctx_steady = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Tier1Link,
        now_epoch: 340,
        lkg_map: &mut lkg,
        prev_tier2: &out_leg,
        tracker: &mut tracker,
    };
    assert!(
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_steady, &nodes, |p| {
            if p.ends_with("hidraw_a") {
                Ok(Box::new(MockTransport::new(vec![Ok(make_razer_resp(
                    0x05, 0x80, 0x50, 0x00, 0xBF, b"",
                ))])))
            } else {
                Ok(Box::new(MockTransport::new(vec![Ok(make_razer_resp(
                    0x02,
                    0x80,
                    0x50,
                    0x00,
                    0xBF,
                    &[0x01, 0x00, 0x02, 0x90],
                ))])))
            }
        })
        .is_none()
    );

    // Tier1Link transport open error or 0xBF non-0x05 error -> None (retains state)
    assert!(
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_steady, &nodes[..1], |_| {
            Err(std::io::Error::other("open err"))
        })
        .is_none()
    );
    assert!(
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_steady, &nodes[..1], |_| {
            Ok(Box::new(MockTransport::new(vec![Err(
                std::io::Error::other("io err"),
            )])))
        })
        .is_none()
    );

    // N5: Multi-dongle Tier1Link partial failure (dongle0 escalates, dongle1 errors -> None)
    // must NOT commit dongle0's tracker mutation while cache retains previous state
    tracker.slots.insert(
        (0x0291, 0x0291),
        SlotLinkState {
            last_connected: Some(true),
            last_emitted_online: Some(true),
            ..Default::default()
        },
    );
    let mut hctx_partial_err = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Tier1Link,
        now_epoch: 345,
        lkg_map: &mut lkg,
        prev_tier2: &out_leg,
        tracker: &mut tracker,
    };
    assert!(
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_partial_err, &nodes, |p| {
            if p.ends_with("hidraw_a") {
                Ok(Box::new(MockTransport::new(vec![
                    Ok(make_razer_resp(
                        0x02,
                        0x80,
                        0x50,
                        0x00,
                        0xBF,
                        &[0x01, 0x00, 0x02, 0x91],
                    )),
                    Ok(make_razer_resp(
                        0x02,
                        0x81,
                        0x03,
                        0x00,
                        0xC5,
                        &[0x02, 0x02, 0x91],
                    )),
                ])))
            } else {
                Ok(Box::new(MockTransport::new(vec![Err(
                    std::io::Error::other("dongle1 bf err"),
                )])))
            }
        })
        .is_none()
    );
    assert_eq!(tracker.slots[&(0x0291, 0x0291)].last_connected, Some(true));

    // N5 Full mode: open_transport error clears stale tracker slots for failed dongle pid only
    tracker.slots.insert(
        (0x0290, 0x0290),
        SlotLinkState {
            last_connected: Some(true),
            last_emitted_online: Some(true),
            ..Default::default()
        },
    );
    let mut hctx_full_open_err = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Full,
        now_epoch: 346,
        lkg_map: &mut lkg,
        prev_tier2: &[],
        tracker: &mut tracker,
    };
    let (out_open_err, esc_open_err) =
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_full_open_err, &nodes, |p| {
            if p.ends_with("hidraw_a") {
                Ok(Box::new(MockTransport::new(vec![
                    Ok(make_razer_resp(
                        0x02,
                        0x80,
                        0x50,
                        0x00,
                        0xBF,
                        &[0x01, 0x00, 0x02, 0x91],
                    )),
                    Ok(make_razer_resp(
                        0x02,
                        0x81,
                        0x03,
                        0x00,
                        0xC5,
                        &[0x02, 0x02, 0x91],
                    )),
                ])))
            } else {
                Err(std::io::Error::other("open hidraw_b err"))
            }
        })
        .unwrap();
    assert!(esc_open_err);
    assert!(!out_open_err.is_empty());
    assert!(!tracker.slots.contains_key(&(0x0290, 0x0290)));
    assert!(tracker.slots.contains_key(&(0x0291, 0x0291)));

    // Hygiene check: emit_lkg_offline_for_slots resolves pid0290 when hidraw fails to open
    let mut lkg_pid = BTreeMap::new();
    lkg_pid.insert(
        "1532:0290:pid0290".to_string(),
        RazerLkgEntry {
            serial: String::new(),
            name: "Razer DeathStalker V2 Pro".into(),
            kind: PeripheralKind::Keyboard,
            percentage: 55,
            last_seen_epoch: 100,
        },
    );
    let mut off_slots = Vec::new();
    emit_lkg_offline_for_slots(0x1532, 0x0290, true, &lkg_pid, &mut off_slots);
    assert_eq!(off_slots.len(), 1);
    assert_eq!(off_slots[0].percentage, Some(55));

    // Legacy slot fallback: tx 0x9f falls back to pid0290, while tx 0x1f does NOT
    let mut tr_slots_kbd_covered = MockTransport::new(vec![
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
    ]);
    assert!(
        probe_razer_slots_with_transport_selected(
            &mut tr_slots_kbd_covered,
            0x1532,
            0x0290,
            350,
            Duration::ZERO,
            &mut lkg_pid,
            KeyboardSlotMode::CoveredByOpenRazer(None),
        )
        .is_empty()
    );
    let mut tr_slots_probe = MockTransport::new(vec![
        Ok(make_razer_resp(0x01, 0x9f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x9f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x9f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
        Ok(make_razer_resp(0x01, 0x1f, 0x16, 0x00, 0x82, b"")),
    ]);
    let slots_probe_out = probe_razer_slots_with_transport_selected(
        &mut tr_slots_probe,
        0x1532,
        0x0290,
        351,
        Duration::ZERO,
        &mut lkg_pid,
        KeyboardSlotMode::Probe,
    );
    assert_eq!(slots_probe_out.len(), 1);
    assert_eq!(slots_probe_out[0].percentage, Some(55));
}

#[test]
fn test_wired_razer_discovery_openrazer_fallback_and_tx1f_kind() {
    let tmp = TempDir::new().unwrap();
    let hidraw_cls = tmp.path().join("sys/class/hidraw");
    let dev_dir = tmp.path().join("dev");
    fs::create_dir_all(&hidraw_cls).unwrap();
    fs::create_dir_all(&dev_dir).unwrap();

    for (idx, pid, proto) in [
        (0, 0x0290u16, "02"),
        (1, 0x0292u16, "02"),
        (2, 0x00B6u16, "02"),
        (3, 0x00B7u16, "02"),
        (4, 0x0292u16, "01"),
    ] {
        let usb_if = tmp
            .path()
            .join(format!("sys/devices/pci0/usb2/2-{idx}/2-{idx}:1.2"));
        let hid_dev = usb_if.join(format!("0003:1532:{pid:04X}.000{idx}"));
        fs::create_dir_all(&hid_dev).unwrap();
        fs::write(usb_if.join("bInterfaceNumber"), "02\n").unwrap();
        fs::write(usb_if.join("bInterfaceProtocol"), format!("{proto}\n")).unwrap();
        fs::write(
            hid_dev.join("uevent"),
            format!("HID_ID=0003:00001532:0000{pid:04X}\n"),
        )
        .unwrap();
        let hr = hidraw_cls.join(format!("hidraw{idx}"));
        fs::create_dir_all(&hr).unwrap();
        symlink(&hid_dev, hr.join("device")).unwrap();
    }

    let nodes = discover_razer_control_hidraw_nodes(tmp.path(), tmp.path());
    let pids: Vec<u16> = nodes.iter().map(|n| n.1).collect();
    assert_eq!(pids, vec![0x0290, 0x0292, 0x00B6, 0x00B7]);
    assert!(!super::is_wired_razer_pid(0x0290));
    assert!(super::is_wired_razer_pid(0x0292));
    assert!(super::discover_openrazer_wired_pids_at(tmp.path()).is_empty());

    // Cable-only 0x0292 with OpenRazer sysfs (even with nodes=[] or EACCES on hidraw)
    let lock_path = tmp.path().join("run/razer.lock");
    let or_kbd = tmp
        .path()
        .join("sys/bus/hid/drivers/razerkbd/0003:1532:0292.0012");
    fs::create_dir_all(&or_kbd).unwrap();
    fs::write(or_kbd.join("charge_level"), "182\n").unwrap();
    fs::write(or_kbd.join("charge_status"), "1\n").unwrap();
    fs::write(
        or_kbd.join("device_type"),
        "Razer DeathStalker V2 Pro (Wired)\n",
    )
    .unwrap();
    fs::write(or_kbd.join("poll_rate"), "1000\n").unwrap();
    fs::write(or_kbd.join("firmware_version"), "v1.5\n").unwrap();

    let mut lkg = BTreeMap::new();
    let mut tracker = PeripheralLinkTracker::default();
    let mut hctx_empty_full = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Full,
        now_epoch: 400,
        lkg_map: &mut lkg,
        prev_tier2: &[],
        tracker: &mut tracker,
    };
    let (empty_full_out, empty_full_esc) =
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_empty_full, &[], |_| unreachable!())
            .unwrap();
    assert!(empty_full_esc);
    assert_eq!(empty_full_out.len(), 1);
    assert_eq!(empty_full_out[0].kind, PeripheralKind::Keyboard);
    assert_eq!(empty_full_out[0].percentage, Some(71));
    assert_eq!(empty_full_out[0].charging, Some(true));
    assert_eq!(empty_full_out[0].polling_hz, Some(1000));
    assert_eq!(empty_full_out[0].firmware_version.as_deref(), Some("v1.5"));
    assert_eq!(lkg.get("1532:0292:pid0292").unwrap().percentage, 71);
    assert_eq!(lkg.get("1532:0290:pid0290").unwrap().percentage, 71);

    // Steady Tier1Link with nodes=[] and OpenRazer present returns None without polling charge_level
    fs::write(or_kbd.join("charge_level"), "255\n").unwrap();
    let mut hctx_empty_steady = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Tier1Link,
        now_epoch: 401,
        lkg_map: &mut lkg,
        prev_tier2: &empty_full_out,
        tracker: &mut tracker,
    };
    assert!(
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_empty_steady, &[], |_| unreachable!())
            .is_none()
    );
    assert_eq!(lkg.get("1532:0292:pid0292").unwrap().percentage, 71);

    // Tier1Link with nodes=[] when OpenRazer wired sysfs first appears escalates
    let mut hctx_empty_appear = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Tier1Link,
        now_epoch: 402,
        lkg_map: &mut lkg,
        prev_tier2: &[],
        tracker: &mut tracker,
    };
    let (appear_out, appear_esc) =
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_empty_appear, &[], |_| unreachable!())
            .unwrap();
    assert!(appear_esc);
    assert_eq!(appear_out[0].percentage, Some(100));

    // EACCES on hidraw 0x0292 node still succeeds via OpenRazer sysfs
    let wired_kbd_node = vec![(0x1532, 0x0292, PathBuf::from("/dev/hidraw_kbd"))];
    let mut hctx_eacces = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Full,
        now_epoch: 403,
        lkg_map: &mut lkg,
        prev_tier2: &[],
        tracker: &mut tracker,
    };
    let (eacces_out, eacces_esc) =
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_eacces, &wired_kbd_node, |_| {
            Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
        })
        .unwrap();
    assert!(eacces_esc);
    assert_eq!(eacces_out.len(), 1);
    assert!(eacces_out[0].online);
    assert_eq!(eacces_out[0].kind, PeripheralKind::Keyboard);

    // OpenRazer enrichment over tx 0x1f when only poll_rate is absent (firmware_version present)
    fs::remove_file(or_kbd.join("poll_rate")).unwrap();
    let mut hctx_enrich = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Full,
        now_epoch: 404,
        lkg_map: &mut lkg,
        prev_tier2: &[],
        tracker: &mut tracker,
    };
    let (enrich_out, _) =
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_enrich, &wired_kbd_node, |_| {
            Ok(Box::new(MockTransport::new(vec![
                Ok(make_razer_resp(0x02, 0x1f, 0x01, 0x00, 0x85, &[0x01])),
                Ok(make_razer_resp(
                    0x02,
                    0x1f,
                    0x07,
                    0x04,
                    0x85,
                    &[0x00, 0x03, 0x20, 0x03, 0x20, 0x00, 0x00],
                )),
            ])))
        })
        .unwrap();
    assert_eq!(enrich_out[0].polling_hz, Some(1000));
    assert_eq!(enrich_out[0].dpi_xy, None);
    assert_eq!(enrich_out[0].firmware_version.as_deref(), Some("v1.5"));

    // Tier1Link with nodes=[] when OpenRazer wired sysfs disappears must clear instead of returning None
    fs::remove_dir_all(&or_kbd).unwrap();
    let mut hctx_empty_unplug = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Tier1Link,
        now_epoch: 404,
        lkg_map: &mut lkg,
        prev_tier2: &empty_full_out,
        tracker: &mut tracker,
    };
    assert_eq!(
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_empty_unplug, &[], |_| unreachable!())
            .unwrap(),
        (Vec::new(), false)
    );

    // Without OpenRazer sysfs: wired 0x0292 falls back to tx 0x1f with kind == Keyboard (spec.kind)
    let mut hctx_no_or = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Full,
        now_epoch: 405,
        lkg_map: &mut lkg,
        prev_tier2: &[],
        tracker: &mut tracker,
    };
    let (tx1f_out, _) =
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_no_or, &wired_kbd_node, |_| {
            Ok(Box::new(MockTransport::new(vec![
                Ok(make_razer_resp(0x02, 0x1f, 0x16, 0x00, 0x82, b"WIREDKBD1")),
                Ok(make_razer_resp(0x02, 0x1f, 0x02, 0x07, 0x80, &[0x00, 128])),
                Ok(make_razer_resp(0x02, 0x1f, 0x02, 0x07, 0x84, &[0x00, 1])),
                Ok(make_razer_resp(0x02, 0x1f, 0x01, 0x07, 0x82, &[0xff])),
                Ok(make_razer_resp(0x02, 0x1f, 0x02, 0x07, 0x83, &[0x03, 0x84])),
                Ok(make_razer_resp(0x02, 0x1f, 0x01, 0x00, 0x85, &[0x01])),
                Ok(make_razer_resp(0x02, 0x1f, 0x02, 0x00, 0x81, &[0x01, 0x05])),
            ])))
        })
        .unwrap();
    assert_eq!(tx1f_out.len(), 1);
    assert!(tx1f_out[0].online);
    assert_eq!(tx1f_out[0].kind, PeripheralKind::Keyboard);
    assert_eq!(tx1f_out[0].name, "Razer DeathStalker V2 Pro");
    assert_eq!(tx1f_out[0].percentage, Some(50));
    assert_eq!(tx1f_out[0].charging, Some(true));
    assert_eq!(tx1f_out[0].dpi_xy, None);
    assert!(!tx1f_out[0].shared_dongle);
    assert_eq!(tx1f_out[0].dongle_pid, Some(0x0292));
    assert_eq!(lkg.get("1532:0290:pid0290").unwrap().percentage, 50);

    // EACCES without OpenRazer emits offline LKG for 0x0292
    let mut hctx_eacces_lkg = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Full,
        now_epoch: 406,
        lkg_map: &mut lkg,
        prev_tier2: &[],
        tracker: &mut tracker,
    };
    let (eacces_lkg_out, _) =
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_eacces_lkg, &wired_kbd_node, |_| {
            Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
        })
        .unwrap();
    assert_eq!(eacces_lkg_out.len(), 1);
    assert!(!eacces_lkg_out[0].online);
    assert_eq!(eacces_lkg_out[0].percentage, Some(50));
}

#[test]
fn test_mixed_mode_dedup_wired_mouse_and_tier1link_unplug_edges() {
    let tmp = TempDir::new().unwrap();
    let lock_path = tmp.path().join("run/razer.lock");

    // 1. Mixed mode: 0x0292 wired keyboard (OpenRazer "(Wired)" suffix) + 0x0290 dongle (mouse online, 0x0290 asleep)
    let or_kbd = tmp
        .path()
        .join("sys/bus/hid/drivers/razerkbd/0003:1532:0292.0012");
    fs::create_dir_all(&or_kbd).unwrap();
    fs::write(or_kbd.join("charge_level"), "182\n").unwrap();
    fs::write(or_kbd.join("charge_status"), "1\n").unwrap();
    fs::write(
        or_kbd.join("device_type"),
        "Razer DeathStalker V2 Pro (Wired)\n",
    )
    .unwrap();
    fs::write(or_kbd.join("poll_rate"), "1000\n").unwrap();
    fs::write(or_kbd.join("firmware_version"), "v1.5\n").unwrap();

    let mut lkg = BTreeMap::new();
    lkg.insert(
        "1532:0290:pid0290".into(),
        RazerLkgEntry {
            serial: "KBD_SER".into(),
            name: "Razer DeathStalker V2 Pro".into(),
            kind: PeripheralKind::Keyboard,
            percentage: 59,
            last_seen_epoch: 100,
        },
    );
    let mut tracker = PeripheralLinkTracker::default();
    let mixed_nodes = vec![
        (0x1532, 0x0290, PathBuf::from("/dev/hidraw_dongle")),
        (0x1532, 0x0292, PathBuf::from("/dev/hidraw_kbd")),
    ];

    let mut hctx_mixed = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Full,
        now_epoch: 500,
        lkg_map: &mut lkg,
        prev_tier2: &[],
        tracker: &mut tracker,
    };
    let (mixed_out, mixed_esc) =
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_mixed, &mixed_nodes, |p| {
            assert!(p.ends_with("hidraw_dongle"));
            Ok(Box::new(MockTransport::new(vec![
                Ok(make_razer_resp(
                    0x02,
                    0x80,
                    0x50,
                    0x00,
                    0xBF,
                    &[0x02, 0x00, 0x02, 0x90, 0x01, 0x00, 0xB7],
                )),
                Ok(make_razer_resp(
                    0x02,
                    0x81,
                    0x03,
                    0x00,
                    0xC5,
                    &[0x02, 0x02, 0x90],
                )),
                Ok(make_razer_resp(
                    0x02,
                    0x02,
                    0x16,
                    0x00,
                    0x82,
                    b"DAV3PRO_SER",
                )),
                Ok(make_razer_resp(0x02, 0x03, 0x02, 0x07, 0x80, &[0x00, 110])),
                Ok(make_razer_resp(0x02, 0x04, 0x02, 0x07, 0x84, &[0x00, 0])),
                Ok(make_razer_resp(0x02, 0x05, 0x01, 0x07, 0x82, &[0x55])),
                Ok(make_razer_resp(0x02, 0x06, 0x02, 0x07, 0x83, &[0x01, 0x2c])),
                Ok(make_razer_resp(0x02, 0x07, 0x01, 0x00, 0x85, &[0x02])),
                Ok(make_razer_resp(
                    0x02,
                    0x08,
                    0x07,
                    0x04,
                    0x85,
                    &[0x00, 0x03, 0x20, 0x03, 0x20, 0x00, 0x00],
                )),
                Ok(make_razer_resp(0x02, 0x09, 0x02, 0x00, 0x81, &[0x02, 0x01])),
            ])))
        })
        .unwrap();
    assert!(mixed_esc);
    assert_eq!(mixed_out.len(), 2);
    assert!(mixed_out.iter().all(|d| d.online));
    assert!(
        mixed_out
            .iter()
            .any(|d| d.kind == PeripheralKind::Mouse && d.percentage == Some(43))
    );
    assert!(
        mixed_out
            .iter()
            .any(|d| d.kind == PeripheralKind::Keyboard && d.percentage == Some(71))
    );
    assert_eq!(lkg.get("1532:0290:pid0290").unwrap().percentage, 71);
    assert_eq!(lkg.get("1532:0290:pid0290").unwrap().serial, "KBD_SER");

    // 2. Steady Tier1Link on mixed mode must NOT open hidraw_kbd or poll OpenRazer charge_level
    fs::write(or_kbd.join("charge_level"), "250\n").unwrap();
    let mut hctx_steady = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Tier1Link,
        now_epoch: 510,
        lkg_map: &mut lkg,
        prev_tier2: &mixed_out,
        tracker: &mut tracker,
    };
    assert!(
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_steady, &mixed_nodes, |p| {
            assert!(p.ends_with("hidraw_dongle"));
            Ok(Box::new(MockTransport::new(vec![Ok(make_razer_resp(
                0x02,
                0x80,
                0x50,
                0x00,
                0xBF,
                &[0x02, 0x00, 0x02, 0x90, 0x01, 0x00, 0xB7],
            ))])))
        })
        .is_none()
    );
    assert_eq!(lkg.get("1532:0290:pid0290").unwrap().percentage, 71);

    // 3. Unrelated dongle edge (mouse goes offline on 0x0290) keeps steady wired keyboard via prev_for_pid without polling OpenRazer
    let mut hctx_mouse_sleep = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Tier1Link,
        now_epoch: 515,
        lkg_map: &mut lkg,
        prev_tier2: &mixed_out,
        tracker: &mut tracker,
    };
    let (sleep_out, sleep_esc) =
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_mouse_sleep, &mixed_nodes, |p| {
            assert!(p.ends_with("hidraw_dongle"));
            Ok(Box::new(MockTransport::new(vec![
                Ok(make_razer_resp(
                    0x02,
                    0x80,
                    0x50,
                    0x00,
                    0xBF,
                    &[0x02, 0x00, 0x02, 0x90, 0x00, 0x00, 0xB7],
                )),
                Ok(make_razer_resp(
                    0x02,
                    0x81,
                    0x03,
                    0x00,
                    0xC5,
                    &[0x02, 0x02, 0x90],
                )),
            ])))
        })
        .unwrap();
    assert!(sleep_esc);
    assert_eq!(sleep_out.len(), 2);
    let offline_mouse = sleep_out
        .iter()
        .find(|d| d.kind == PeripheralKind::Mouse)
        .unwrap();
    assert!(!offline_mouse.online);
    let kept_kbd = sleep_out
        .iter()
        .find(|d| d.kind == PeripheralKind::Keyboard)
        .unwrap();
    assert!(kept_kbd.online);
    assert_eq!(kept_kbd.percentage, Some(71));

    // 4. Unplug transition (mixed -> dongle-only with keyboard asleep): remove or_kbd (matching HID unbind),
    //    Tier1Link detects 0x0292 removal and emits 0x0290 offline LKG at 71%
    fs::remove_dir_all(&or_kbd).unwrap();
    let dongle_only = vec![(0x1532, 0x0290, PathBuf::from("/dev/hidraw_dongle"))];
    let mut hctx_unplug_kbd = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Tier1Link,
        now_epoch: 520,
        lkg_map: &mut lkg,
        prev_tier2: &mixed_out,
        tracker: &mut tracker,
    };
    let (unplug_out, unplug_esc) =
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_unplug_kbd, &dongle_only, |_| {
            Ok(Box::new(MockTransport::new(vec![
                Ok(make_razer_resp(
                    0x02,
                    0x80,
                    0x50,
                    0x00,
                    0xBF,
                    &[0x02, 0x00, 0x02, 0x90, 0x01, 0x00, 0xB7],
                )),
                Ok(make_razer_resp(
                    0x02,
                    0x81,
                    0x03,
                    0x00,
                    0xC5,
                    &[0x02, 0x02, 0x90],
                )),
                Ok(make_razer_resp(
                    0x02,
                    0x02,
                    0x16,
                    0x00,
                    0x82,
                    b"DAV3PRO_SER",
                )),
                Ok(make_razer_resp(0x02, 0x03, 0x02, 0x07, 0x80, &[0x00, 110])),
                Ok(make_razer_resp(0x02, 0x04, 0x02, 0x07, 0x84, &[0x00, 0])),
                Ok(make_razer_resp(0x02, 0x05, 0x01, 0x07, 0x82, &[0x55])),
                Ok(make_razer_resp(0x02, 0x06, 0x02, 0x07, 0x83, &[0x01, 0x2c])),
                Ok(make_razer_resp(0x02, 0x07, 0x01, 0x00, 0x85, &[0x02])),
                Ok(make_razer_resp(
                    0x02,
                    0x08,
                    0x07,
                    0x04,
                    0x85,
                    &[0x00, 0x03, 0x20, 0x03, 0x20, 0x00, 0x00],
                )),
                Ok(make_razer_resp(0x02, 0x09, 0x02, 0x00, 0x81, &[0x02, 0x01])),
            ])))
        })
        .unwrap();
    assert!(unplug_esc);
    assert_eq!(unplug_out.len(), 2);
    let off_kbd = unplug_out
        .iter()
        .find(|d| d.kind == PeripheralKind::Keyboard)
        .unwrap();
    assert!(!off_kbd.online);
    assert_eq!(off_kbd.percentage, Some(71));

    // 5. Dongle removal while wired node stays connected (mixed -> wired-only) escalates Tier1Link
    fs::create_dir_all(&or_kbd).unwrap();
    fs::write(or_kbd.join("charge_level"), "182\n").unwrap();
    fs::write(or_kbd.join("charge_status"), "1\n").unwrap();
    fs::write(
        or_kbd.join("device_type"),
        "Razer DeathStalker V2 Pro (Wired)\n",
    )
    .unwrap();
    fs::write(or_kbd.join("poll_rate"), "1000\n").unwrap();
    fs::write(or_kbd.join("firmware_version"), "v1.5\n").unwrap();
    let mut tracker_dongle_rm = PeripheralLinkTracker::default();
    tracker_dongle_rm.wired_pids.insert(0x0292);
    tracker_dongle_rm.slots.insert(
        (0x0290, 0x00B7),
        SlotLinkState {
            last_connected: Some(true),
            last_emitted_online: Some(true),
            ..Default::default()
        },
    );
    let wired_only = vec![(0x1532, 0x0292, PathBuf::from("/dev/hidraw_kbd"))];
    let mut hctx_dongle_rm = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Tier1Link,
        now_epoch: 525,
        lkg_map: &mut lkg,
        prev_tier2: &mixed_out,
        tracker: &mut tracker_dongle_rm,
    };
    let (dongle_rm_out, dongle_rm_esc) =
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_dongle_rm, &wired_only, |_| {
            unreachable!("OpenRazer has all attributes")
        })
        .unwrap();
    assert!(dongle_rm_esc);
    assert_eq!(dongle_rm_out.len(), 1);
    assert_eq!(dongle_rm_out[0].kind, PeripheralKind::Keyboard);
    assert_eq!(dongle_rm_out[0].dongle_pid, Some(0x0292));

    // Steady wired-only Tier1Link (1 node) returns None without re-polling (kills pid == dpid -> !=)
    let mut hctx_wired_steady = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Tier1Link,
        now_epoch: 526,
        lkg_map: &mut lkg,
        prev_tier2: &dongle_rm_out,
        tracker: &mut tracker_dongle_rm,
    };
    assert!(
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_wired_steady, &wired_only, |_| {
            unreachable!("steady wired-only Tier1Link must not open hidraw")
        })
        .is_none()
    );

    // 5b. OpenRazer-only wired device (0x0292 absent from hidraw nodes) + 0x0290 dongle:
    //     Full emits both; steady Tier1Link returns None (no 60s drop/flap);
    //     unrelated dongle edge preserves 0x0292; dongle unplug (nodes=[]) escalates leaving [0x0292]
    let mut lkg_or_only = BTreeMap::new();
    let mut trk_or_only = PeripheralLinkTracker::default();
    let mut hctx_or_full = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Full,
        now_epoch: 527,
        lkg_map: &mut lkg_or_only,
        prev_tier2: &[],
        tracker: &mut trk_or_only,
    };
    let (or_only_full_out, _) =
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_or_full, &dongle_only, |_| {
            Ok(Box::new(MockTransport::new(vec![
                Ok(make_razer_resp(
                    0x02,
                    0x80,
                    0x50,
                    0x00,
                    0xBF,
                    &[0x02, 0x00, 0x02, 0x90, 0x01, 0x00, 0xB7],
                )),
                Ok(make_razer_resp(
                    0x02,
                    0x81,
                    0x03,
                    0x00,
                    0xC5,
                    &[0x02, 0x02, 0x90],
                )),
                Ok(make_razer_resp(
                    0x02,
                    0x02,
                    0x16,
                    0x00,
                    0x82,
                    b"DAV3_OR_ONLY",
                )),
                Ok(make_razer_resp(0x02, 0x03, 0x02, 0x07, 0x80, &[0x00, 110])),
                Ok(make_razer_resp(0x02, 0x04, 0x02, 0x07, 0x84, &[0x00, 0])),
                Ok(make_razer_resp(0x02, 0x05, 0x01, 0x07, 0x82, &[0x55])),
                Ok(make_razer_resp(0x02, 0x06, 0x02, 0x07, 0x83, &[0x01, 0x2c])),
                Ok(make_razer_resp(0x02, 0x07, 0x01, 0x00, 0x85, &[0x02])),
                Ok(make_razer_resp(
                    0x02,
                    0x08,
                    0x07,
                    0x04,
                    0x85,
                    &[0x00, 0x03, 0x20, 0x03, 0x20, 0x00, 0x00],
                )),
                Ok(make_razer_resp(0x02, 0x09, 0x02, 0x00, 0x81, &[0x02, 0x01])),
            ])))
        })
        .unwrap();
    assert_eq!(or_only_full_out.len(), 2);

    let mut hctx_or_steady = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Tier1Link,
        now_epoch: 528,
        lkg_map: &mut lkg_or_only,
        prev_tier2: &or_only_full_out,
        tracker: &mut trk_or_only,
    };
    assert!(
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_or_steady, &dongle_only, |_| {
            Ok(Box::new(MockTransport::new(vec![Ok(make_razer_resp(
                0x02,
                0x80,
                0x50,
                0x00,
                0xBF,
                &[0x02, 0x00, 0x02, 0x90, 0x01, 0x00, 0xB7],
            ))])))
        })
        .is_none()
    );

    let mut hctx_or_mse_sleep = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Tier1Link,
        now_epoch: 529,
        lkg_map: &mut lkg_or_only,
        prev_tier2: &or_only_full_out,
        tracker: &mut trk_or_only,
    };
    let (or_mse_sleep_out, _) =
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_or_mse_sleep, &dongle_only, |_| {
            Ok(Box::new(MockTransport::new(vec![
                Ok(make_razer_resp(
                    0x02,
                    0x80,
                    0x50,
                    0x00,
                    0xBF,
                    &[0x02, 0x00, 0x02, 0x90, 0x00, 0x00, 0xB7],
                )),
                Ok(make_razer_resp(
                    0x02,
                    0x81,
                    0x03,
                    0x00,
                    0xC5,
                    &[0x02, 0x02, 0x90],
                )),
            ])))
        })
        .unwrap();
    assert_eq!(or_mse_sleep_out.len(), 2);
    assert!(
        or_mse_sleep_out
            .iter()
            .any(|d| d.online && d.dongle_pid == Some(0x0292))
    );

    let mut hctx_or_dongle_unplug = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Tier1Link,
        now_epoch: 530,
        lkg_map: &mut lkg_or_only,
        prev_tier2: &or_only_full_out,
        tracker: &mut trk_or_only,
    };
    let (or_dongle_unplug_out, or_dongle_unplug_esc) =
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_or_dongle_unplug, &[], |_| unreachable!())
            .unwrap();
    assert!(or_dongle_unplug_esc);
    assert_eq!(or_dongle_unplug_out.len(), 1);
    assert_eq!(or_dongle_unplug_out[0].dongle_pid, Some(0x0292));

    // 6. Mutant killer: Tier1Link where 0x00/0xBF returns Ok(vec![]) while wired_edge == true and legacy tx 0x1f returns connected device
    fs::remove_dir_all(&or_kbd).unwrap();
    let mut tracker_legacy_edge = PeripheralLinkTracker::default();
    tracker_legacy_edge.wired_pids.insert(0x0292);
    let mut lkg_legacy_edge = BTreeMap::new();
    let mut hctx_legacy_edge = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Tier1Link,
        now_epoch: 530,
        lkg_map: &mut lkg_legacy_edge,
        prev_tier2: &[],
        tracker: &mut tracker_legacy_edge,
    };
    let (leg_edge_out, leg_edge_esc) =
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_legacy_edge, &dongle_only, |_| {
            Ok(Box::new(MockTransport::new(vec![
                Ok(make_razer_resp(0x02, 0x80, 0x50, 0x00, 0xBF, &[0x00])),
                Ok(make_razer_resp(0x01, 0x9f, 0x16, 0x00, 0x82, b"")),
                Ok(make_razer_resp(0x01, 0x9f, 0x16, 0x00, 0x82, b"")),
                Ok(make_razer_resp(0x01, 0x9f, 0x16, 0x00, 0x82, b"")),
                Ok(make_razer_resp(0x02, 0x1f, 0x16, 0x00, 0x82, b"LEG_MSE")),
                Ok(make_razer_resp(0x02, 0x1f, 0x02, 0x07, 0x80, &[0x00, 204])),
                Ok(make_razer_resp(0x02, 0x1f, 0x02, 0x07, 0x84, &[0x00, 0])),
                Ok(make_razer_resp(0x02, 0x1f, 0x01, 0x07, 0x82, &[0xff])),
                Ok(make_razer_resp(0x02, 0x1f, 0x02, 0x07, 0x83, &[0x01, 0x2c])),
                Ok(make_razer_resp(0x02, 0x1f, 0x01, 0x00, 0x85, &[0x02])),
                Ok(make_razer_resp(
                    0x02,
                    0x1f,
                    0x07,
                    0x04,
                    0x85,
                    &[0x00, 0x03, 0x20, 0x03, 0x20, 0x00, 0x00],
                )),
                Ok(make_razer_resp(0x02, 0x1f, 0x02, 0x00, 0x81, &[0x02, 0x01])),
            ])))
        })
        .unwrap();
    assert!(leg_edge_esc);
    assert_eq!(leg_edge_out.len(), 1);
    assert_eq!(leg_edge_out[0].kind, PeripheralKind::Mouse);
    assert_eq!(leg_edge_out[0].percentage, Some(80));

    // 7. Symmetric wired mouse (0x00B6 via OpenRazer razermouse + 0x0290 dongle with keyboard online & 0x00B7 connected=false)
    let or_mouse = tmp
        .path()
        .join("sys/bus/hid/drivers/razermouse/0003:1532:00B6.0015");
    fs::create_dir_all(&or_mouse).unwrap();
    fs::write(or_mouse.join("charge_level"), "230\n").unwrap();
    fs::write(or_mouse.join("charge_status"), "1\n").unwrap();
    fs::write(
        or_mouse.join("device_type"),
        "Razer DeathAdder V3 Pro (Wired)\n",
    )
    .unwrap();
    fs::write(or_mouse.join("poll_rate"), "1000\n").unwrap();
    fs::write(or_mouse.join("dpi"), "1600:800\n").unwrap();
    fs::write(or_mouse.join("firmware_version"), "v2.1\n").unwrap();

    // OpenRazer keyboard on 0x0290 is online
    let or_kbd_wireless = tmp
        .path()
        .join("sys/bus/hid/drivers/razerkbd/0003:1532:0290.0017");
    fs::create_dir_all(&or_kbd_wireless).unwrap();
    fs::write(or_kbd_wireless.join("charge_level"), "153\n").unwrap();
    fs::write(or_kbd_wireless.join("charge_status"), "0\n").unwrap();
    fs::write(
        or_kbd_wireless.join("device_type"),
        "Razer DeathStalker V2 Pro (Wireless)\n",
    )
    .unwrap();

    lkg.insert(
        "1532:0290:pid00b7".into(),
        RazerLkgEntry {
            serial: "DAV3_SER".into(),
            name: "Razer DeathAdder V3 Pro".into(),
            kind: PeripheralKind::Mouse,
            percentage: 43,
            last_seen_epoch: 100,
        },
    );
    let mouse_mixed_nodes = vec![
        (0x1532, 0x0290, PathBuf::from("/dev/hidraw_dongle")),
        (0x1532, 0x00B6, PathBuf::from("/dev/hidraw_mouse")),
    ];
    let mut tracker_mouse = PeripheralLinkTracker::default();
    let mut hctx_mouse_mixed = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Full,
        now_epoch: 540,
        lkg_map: &mut lkg,
        prev_tier2: &[],
        tracker: &mut tracker_mouse,
    };
    let (mouse_mixed_out, _) =
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_mouse_mixed, &mouse_mixed_nodes, |p| {
            assert!(p.ends_with("hidraw_dongle"));
            Ok(Box::new(MockTransport::new(vec![
                Ok(make_razer_resp(
                    0x02,
                    0x80,
                    0x50,
                    0x00,
                    0xBF,
                    &[0x02, 0x01, 0x02, 0x90, 0x00, 0x00, 0xB7],
                )),
                Ok(make_razer_resp(
                    0x02,
                    0x81,
                    0x03,
                    0x00,
                    0xC5,
                    &[0x02, 0x02, 0x90],
                )),
                Ok(make_razer_resp(0x02, 0x82, 0x01, 0x00, 0x85, &[0x01])),
                Ok(make_razer_resp(0x02, 0x83, 0x02, 0x00, 0x81, &[0x01, 0x05])),
            ])))
        })
        .unwrap();
    assert_eq!(mouse_mixed_out.len(), 2);
    assert!(mouse_mixed_out.iter().all(|d| d.online));
    let wired_mse = mouse_mixed_out
        .iter()
        .find(|d| d.kind == PeripheralKind::Mouse)
        .unwrap();
    assert_eq!(wired_mse.percentage, Some(90));
    assert_eq!(wired_mse.dpi_xy, Some((1600, 800)));
    assert_eq!(wired_mse.charging, Some(true));
    assert_eq!(lkg.get("1532:00b6:pid00b6").unwrap().percentage, 90);
    assert_eq!(lkg.get("1532:00b7:pid00b7").unwrap().percentage, 90);
    assert_eq!(lkg.get("1532:0290:pid00b7").unwrap().percentage, 90);
    // Unrelated PID key 1532:0290:pid0290 must NOT be overwritten by mouse LKG sync
    assert_eq!(lkg.get("1532:0290:pid0290").unwrap().percentage, 60);

    // Invalid dpi strings in razermouse + partial dpi enrichment + wired 0x00B6 without OpenRazer (tx 0x1f queries DPI)
    assert_eq!(super::parse_openrazer_dpi("0:800"), None);
    assert_eq!(super::parse_openrazer_dpi("800:0"), None);
    assert_eq!(super::parse_openrazer_dpi("bad"), None);
    fs::remove_file(or_mouse.join("dpi")).unwrap();
    let wired_mouse_node = vec![(0x1532, 0x00B6, PathBuf::from("/dev/hidraw_mouse"))];
    let mut hctx_mouse_dpi_enrich = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Full,
        now_epoch: 544,
        lkg_map: &mut lkg,
        prev_tier2: &[],
        tracker: &mut tracker_mouse,
    };
    let (mouse_dpi_out, _) =
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_mouse_dpi_enrich, &wired_mouse_node, |_| {
            Ok(Box::new(MockTransport::new(vec![Ok(make_razer_resp(
                0x02,
                0x1f,
                0x07,
                0x04,
                0x85,
                &[0x00, 0x03, 0x20, 0x03, 0x20, 0x00, 0x00],
            ))])))
        })
        .unwrap();
    assert_eq!(mouse_dpi_out[0].dpi_xy, Some((800, 800)));

    fs::remove_dir_all(&or_mouse).unwrap();
    let mut hctx_mouse_tx1f = RazerHyperspeedCtx {
        sys_root: tmp.path(),
        lock_path: &lock_path,
        mode: PeripheralRefreshMode::Full,
        now_epoch: 545,
        lkg_map: &mut lkg,
        prev_tier2: &[],
        tracker: &mut tracker_mouse,
    };
    let (mouse_tx1f_out, _) =
        probe_razer_hyperspeed_with_nodes_at(&mut hctx_mouse_tx1f, &wired_mouse_node, |_| {
            Ok(Box::new(MockTransport::new(vec![
                Ok(make_razer_resp(0x02, 0x1f, 0x16, 0x00, 0x82, b"WIREDMSE1")),
                Ok(make_razer_resp(0x02, 0x1f, 0x02, 0x07, 0x80, &[0x00, 204])),
                Ok(make_razer_resp(0x02, 0x1f, 0x02, 0x07, 0x84, &[0x00, 0])),
                Ok(make_razer_resp(0x02, 0x1f, 0x01, 0x07, 0x82, &[0x55])),
                Ok(make_razer_resp(0x02, 0x1f, 0x02, 0x07, 0x83, &[0x01, 0x2c])),
                Ok(make_razer_resp(0x02, 0x1f, 0x01, 0x00, 0x85, &[0x02])),
                Ok(make_razer_resp(
                    0x02,
                    0x1f,
                    0x07,
                    0x04,
                    0x85,
                    &[0x00, 0x06, 0x40, 0x06, 0x40, 0x00, 0x00],
                )),
                Ok(make_razer_resp(0x02, 0x1f, 0x02, 0x00, 0x81, &[0x02, 0x01])),
            ])))
        })
        .unwrap();
    assert_eq!(mouse_tx1f_out.len(), 1);
    assert_eq!(mouse_tx1f_out[0].kind, PeripheralKind::Mouse);
    assert_eq!(mouse_tx1f_out[0].dpi_xy, Some((1600, 1600)));
    assert_eq!(mouse_tx1f_out[0].percentage, Some(80));

    // Direct deduplicate_wired_wireless_ghosts boundary assertions
    let mk_dev =
        |name: &str, kind: PeripheralKind, online: bool, shared: bool, dpid: Option<u16>| {
            PeripheralBattery {
                name: name.into(),
                kind,
                percentage: Some(50),
                charging: None,
                online,
                source: PeripheralSource::RazerHidraw,
                last_seen_epoch: Some(1),
                capacity_level: None,
                low_battery_threshold_pct: None,
                idle_timer_secs: None,
                polling_hz: None,
                dpi_xy: None,
                firmware_version: None,
                shared_dongle: shared,
                dongle_pid: dpid,
            }
        };
    let mut dedup_list = vec![
        mk_dev(
            "Wired Kbd",
            PeripheralKind::Keyboard,
            true,
            false,
            Some(0x0292),
        ),
        mk_dev(
            "Sib 0290",
            PeripheralKind::Keyboard,
            false,
            false,
            Some(0x0290),
        ),
        mk_dev("LKG None", PeripheralKind::Keyboard, false, false, None),
        mk_dev(
            "Other 0291 Unshared",
            PeripheralKind::Keyboard,
            false,
            false,
            Some(0x0291),
        ),
        mk_dev(
            "Other 0291 Shared",
            PeripheralKind::Keyboard,
            false,
            true,
            Some(0x0291),
        ),
    ];
    super::deduplicate_wired_wireless_ghosts(&mut dedup_list);
    let kept_names: Vec<&str> = dedup_list.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(
        kept_names,
        vec!["Wired Kbd", "Other 0291 Unshared", "Other 0291 Shared"]
    );
}
