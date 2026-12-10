use super::*;

#[test]
fn badges_stay_separate_at_minimum_compact_width() {
    for height in [34., 42.] {
        for width in [148., 250., 310.] {
            let offset = (COMPACT_CLIENT_WIDTH as f32 - width) / 2.;
            let outline = render::ShellOutline {
                floating: 0.,
                width,
                height,
                shape: 0.,
                radius: 0.,
                offset,
            };
            let badges = Badges::new(outline);
            assert_eq!(offset - badges.cpu.0 - badges.cpu.2, 6.);
            assert_eq!(badges.cpu.0 - badges.net.0 - badges.net.2, 6.);
            assert_eq!(badges.net.2, badges.net.3);
            assert!(badges.net.0 > 1.);
            assert_eq!(badges.memory.0 - offset - width, 6.);
            assert!(badges.memory.0 + badges.memory.2 + 1. < COMPACT_CLIENT_WIDTH as f32);
        }
    }
}

#[test]
fn network_adapter_summing_prefers_hardware_and_skips_filters_and_loopback() {
    let rows = [
        AdapterCounters {
            hardware: true,
            filter: false,
            active: true,
            loopback_or_tunnel: false,
            in_bytes: 5000,
            out_bytes: 1200,
        },
        AdapterCounters {
            hardware: true,
            filter: true,
            active: true,
            loopback_or_tunnel: false,
            in_bytes: 5000,
            out_bytes: 1200,
        },
        AdapterCounters {
            hardware: false,
            filter: false,
            active: true,
            loopback_or_tunnel: false,
            in_bytes: 4900,
            out_bytes: 1100,
        },
        AdapterCounters {
            hardware: false,
            filter: false,
            active: true,
            loopback_or_tunnel: true,
            in_bytes: 99999,
            out_bytes: 99999,
        },
    ];
    assert_eq!(sum_adapter_octets(&rows), Some((5000, 1200)));
    assert_eq!(sum_adapter_octets(&rows[2..]), Some((4900, 1100)));
    assert_eq!(sum_adapter_octets(&rows[3..]), None);
}

#[test]
fn network_speed_formatting_and_ring_scale_stay_compact_and_bounded() {
    assert_eq!(format_speed_compact(None), ("—".into(), "NET"));
    assert_eq!(format_speed_compact(Some(0.)), ("0".into(), "B/s"));
    assert_eq!(format_speed_compact(Some(512.)), ("512".into(), "B/s"));
    assert_eq!(format_speed_compact(Some(4.2 * KIB)), ("4.2".into(), "KB"));
    assert_eq!(format_speed_compact(Some(48. * KIB)), ("48".into(), "KB"));
    assert_eq!(
        format_speed_compact(Some(2.4 * KIB * KIB)),
        ("2.4".into(), "MB")
    );
    assert_eq!(
        format_speed_compact(Some(125. * KIB * KIB)),
        ("125".into(), "MB")
    );
    assert_eq!(format_speed(2.4 * KIB * KIB), "2.4 MB/s");
    assert_eq!(format_speed(48. * KIB), "48 KB/s");
    assert_eq!(net_ring_percent(None), None);
    assert_eq!(net_ring_percent(Some(0.)), Some(0.));
    assert!(net_ring_percent(Some(10. * KIB)).unwrap() > 20.);
    assert!(net_ring_percent(Some(10. * KIB * KIB)).unwrap() > 75.);
    assert_eq!(net_ring_percent(Some(200. * KIB * KIB)), Some(100.));
    let rate = network_rate((1000, 500), (1000 + 2048, 500 + 512), 2.0).unwrap();
    assert_eq!(rate.down_bps, 1024.);
    assert_eq!(rate.up_bps, 256.);
    let reset = network_rate((5000, 5000), (100, 100), 1.0).unwrap();
    assert_eq!(reset.down_bps, 0.);
    assert_eq!(reset.up_bps, 0.);
}

#[test]
fn badge_metrics_handle_threshold_and_low_usage_bars() {
    assert_eq!(metric_color(None, COLORS[0]), COLORS[0]);
    assert_eq!(metric_color(Some(84.9), COLORS[1]), COLORS[1]);
    assert_eq!(metric_color(Some(85.0), COLORS[1]), HIGH_LOAD_COLOR);
    assert_eq!(bar_fill_width(34., 2., None), None);
    assert_eq!(bar_fill_width(34., 2., Some(0.)), None);
    assert_eq!(bar_fill_width(34., 2., Some(2.)), Some(2.));
    assert_eq!(bar_fill_width(34., 2., Some(50.)), Some(17.));
    assert_eq!(bar_fill_width(34., 2., Some(120.)), Some(34.));
}

#[test]
fn cpu_calculates_busy_time_across_samples() {
    assert_eq!(cpu_usage(Some((80, 100)), Some((140, 200))), Some(40.));
    assert_eq!(cpu_usage(Some((80, 100)), Some((80, 100))), None);
}

#[test]
fn gpu_node_utilization_handles_deltas_and_clamps() {
    assert_eq!(gpu_node_utilization(1_000, 3_500, 10_000.), Some(25.));
    assert_eq!(gpu_node_utilization(1_000, 20_000, 10_000.), Some(100.));
    assert_eq!(gpu_node_utilization(5_000, 4_000, 10_000.), None);
    assert_eq!(gpu_node_utilization(1_000, 2_000, 0.), None);
}

#[test]
fn hybrid_discrete_is_skipped_when_integrated_gpu_is_present() {
    let igpu = AdapterLuid { low: 1, high: 0 };
    let dgpu = AdapterLuid { low: 2, high: 0 };
    let warp = AdapterLuid { low: 3, high: 0 };
    let chosen = select_poll_luids(&[
        (dgpu, ADAPTER_RENDER_SUPPORTED | ADAPTER_HYBRID_DISCRETE),
        (igpu, ADAPTER_RENDER_SUPPORTED | 0x20),
        (warp, ADAPTER_RENDER_SUPPORTED | ADAPTER_SOFTWARE_DEVICE),
    ]);
    assert_eq!(chosen, vec![igpu]);

    let desktop_only = select_poll_luids(&[(dgpu, ADAPTER_RENDER_SUPPORTED)]);
    assert_eq!(desktop_only, vec![dgpu]);
}

#[test]
fn process_grouping_combines_instances_and_keeps_top_four() {
    let grouped = group_processes(vec![
        ("chrome.exe".into(), 400 * MIB),
        ("Code.exe".into(), 700 * MIB),
        ("CHROME.EXE".into(), 600 * MIB),
        ("Discord.exe".into(), 300 * MIB),
        ("Spotify.exe".into(), 200 * MIB),
        ("notepad.exe".into(), 50 * MIB),
    ]);
    assert_eq!(grouped.len(), 4);
    assert_eq!(
        grouped[0],
        ProcessGroup {
            name: "chrome.exe".into(),
            bytes: 1000 * MIB,
            count: 2,
        }
    );
    assert_eq!(grouped[1].name, "Code.exe");
    assert_eq!(grouped[1].count, 1);
    assert_eq!(format_bytes_compact(2 * GIB + 512 * MIB), "2.50 GB");
    assert_eq!(format_bytes_compact(420 * MIB), "420 MB");
    assert_eq!(format_count(3420), "3.4k");
}
