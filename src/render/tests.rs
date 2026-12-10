use super::*;
#[test]
fn companion_crescent_moon_renders_radiant_rim_and_silhouette() {
    unsafe {
        let canvas = Canvas::image(65, 42).unwrap();
        canvas.target.BeginDraw();
        canvas.target.Clear(Some(&color(0x000000)));
        canvas.presence_eyes((0., 0., 65., 42.), crate::mascot::EyePose::default());
        canvas.target.EndDraw(None, None).unwrap();
        let mut pixels = [0; 65 * 42 * 4];
        canvas
            .bitmap
            .as_ref()
            .unwrap()
            .CopyPixels(std::ptr::null(), 65 * 4, &mut pixels)
            .unwrap();
        let pixel = |x: usize, y: usize| {
            let start = (y * 65 + x) * 4;
            &pixels[start..start + 4]
        };
        let mut moon_amber_found = false;
        let mut silhouette_found = false;
        for y in 0..42 {
            for x in 0..65 {
                let px = pixel(x, y);
                if px[3] > 0 && px[2] > 180 && px[1] > 120 {
                    moon_amber_found = true;
                }
                if px[3] > 0 && px[0] > 40 && px[2] < 120 && px[1] < 120 {
                    silhouette_found = true;
                }
            }
        }
        assert!(
            moon_amber_found,
            "Crescent moon renders with warm amber gradient"
        );
        assert!(
            silhouette_found,
            "Seated character silhouette renders in moon cradle"
        );
    }
}
#[test]
fn sleep_marks_appear_and_move_inside_compact_bounds() {
    unsafe {
        let canvas = Canvas::image(65, 42).unwrap();
        let mut pixels = [0; 65 * 42 * 4];
        let mut first_sleep_frame = [0; 65 * 17 * 4];
        for (sleep, sleep_phase) in [(0., 0.12), (1., 0.12), (1., 0.25)] {
            canvas.target.BeginDraw();
            canvas.target.Clear(Some(&color(0x000000)));
            canvas.presence_eyes(
                (0., 0., 65., 42.),
                crate::mascot::EyePose {
                    open: [0.; 2],
                    sleep,
                    sleep_phase,
                    ..Default::default()
                },
            );
            canvas.target.EndDraw(None, None).unwrap();
            canvas
                .bitmap
                .as_ref()
                .unwrap()
                .CopyPixels(std::ptr::null(), 65 * 4, &mut pixels)
                .unwrap();
            let above_eyes = &pixels[..first_sleep_frame.len()];
            if sleep_phase == 0.25 {
                assert_ne!(above_eyes, first_sleep_frame);
            } else if sleep > 0. {
                first_sleep_frame.copy_from_slice(above_eyes);
            }
            for region in [39..44, 45..51, 53..61] {
                let visible =
                    (3..17).any(|y| region.clone().any(|x| pixels[(y * 65 + x) * 4 + 2] > 48));
                assert_eq!(visible, sleep == 1., "Sleep mark at {region:?}");
            }
        }
    }
}
#[test]
fn clock_reflection_stays_in_the_glyphs_and_task_panels_stay_opaque() {
    unsafe {
        let canvas = Canvas::image(220, 80).unwrap();
        canvas.target.BeginDraw();
        canvas.target.Clear(Some(&D2D1_COLOR_F::default()));
        canvas.design_glass_clock("12.00", (20., 2., 147., 57.6));
        canvas.end().unwrap();
        let mut pixels = vec![0; 220 * 80 * 4];
        canvas
            .bitmap
            .as_ref()
            .unwrap()
            .CopyPixels(std::ptr::null(), 220 * 4, &mut pixels)
            .unwrap();
        let ink = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 245)
            .collect::<Vec<_>>();
        assert!(ink.len() > 300);
        assert!(
            ink.iter().filter(|p| p[2] > 210).count() > 20,
            "upper specular reflection"
        );
        assert!(
            ink.iter().filter(|p| p[2] < 150).count() > 20,
            "deeper lower glass face"
        );
        assert!(
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .enumerate()
                .filter(|(i, _)| i % 220 >= 170)
                .all(|(_, p)| p[3] == 0),
            "no clock background glow"
        );
        let canvas = Canvas::image(200, 160).unwrap();
        canvas.target.BeginDraw();
        canvas.target.Clear(Some(&D2D1_COLOR_F::default()));
        canvas.glass_panel((5., 5., 80., 150.), 10., 0x202022, 0.);
        canvas.glass_panel((105., 5., 90., 150.), 13., TASK_PROGRESS_FILL, 0.6);
        canvas.end().unwrap();
        let mut pixels = vec![0; 200 * 160 * 4];
        canvas
            .bitmap
            .as_ref()
            .unwrap()
            .CopyPixels(std::ptr::null(), 200 * 4, &mut pixels)
            .unwrap();
        let pixel = |x: usize, y: usize| &pixels[(y * 200 + x) * 4..(y * 200 + x) * 4 + 4];
        let dark = pixel(45, 80);
        let green = pixel(150, 80);
        assert_eq!(dark[3], 255);
        assert_eq!(green[3], 255);
        assert!(
            (i16::from(dark[1]) - i16::from(dark[2])).abs() <= 3,
            "list is neutral dark glass"
        );
        for (channel, shift) in green.iter().zip([0, 8, 16]) {
            let fill = ((TASK_PROGRESS_FILL >> shift) & 255) as u8;
            assert!(channel.abs_diff(fill) <= 3, "solid green progress card");
        }
        assert!(
            pixel(150, 5)[2] > green[2] + 35,
            "visible progress-card rim"
        );
    }
}
#[test]
fn play_ink_is_centered_inside_large_and_medium_buttons() {
    unsafe {
        for (scale, bounds) in [
            (1., (7., 7., 50., 50.)),
            (0.8, (7., 6., 50., 50.)),
            (1., (12., 12., 40., 39.)),
        ] {
            let canvas = Canvas::image(80, 80).unwrap();
            canvas.target.BeginDraw();
            canvas.target.Clear(Some(&D2D1_COLOR_F::default()));
            canvas.design_scale(scale);
            canvas.icon_centered("play", bounds, 24.);
            canvas.end().unwrap();
            let mut pixels = vec![0; 80 * 80 * 4];
            canvas
                .bitmap
                .as_ref()
                .unwrap()
                .CopyPixels(std::ptr::null(), 80 * 4, &mut pixels)
                .unwrap();
            let mut ink = (80, 80, 0, 0);
            for y in 0..80 {
                for x in 0..80 {
                    if pixels[(y * 80 + x) * 4 + 3] > 128 {
                        ink = (ink.0.min(x), ink.1.min(y), ink.2.max(x), ink.3.max(y));
                    }
                }
            }
            assert!(ink.2 > ink.0 && ink.3 > ink.1);
            let center = (
                (ink.0 + ink.2 + 1) as f32 / 2.,
                (ink.1 + ink.3 + 1) as f32 / 2.,
            );
            assert!(
                (center.0 - (bounds.0 + bounds.2 / 2.) * scale).abs() <= 0.75,
                "horizontal ink center: {center:?}"
            );
            assert!(
                (center.1 - (bounds.1 + bounds.3 / 2.)).abs() <= 0.75,
                "vertical ink center: {center:?}"
            );
        }
    }
}
#[test]
fn cover_glow_has_no_rectangular_cut_at_its_layout_bounds() {
    unsafe {
        let canvas = Canvas::image(680, 360).unwrap();
        canvas.target.BeginDraw();
        canvas.target.Clear(Some(&color(0x000000)));
        canvas.design_glow_at((0., 0., 680., 270.), 0x3b0808);
        canvas.end().unwrap();
        let mut pixels = vec![0; 680 * 360 * 4];
        canvas
            .bitmap
            .as_ref()
            .unwrap()
            .CopyPixels(std::ptr::null(), 680 * 4, &mut pixels)
            .unwrap();
        let red = |y: usize| i32::from(pixels[(y * 680 + 35) * 4 + 2]);
        assert!(
            red(269) > 5,
            "Fixture must reach a still-visible part of the glow"
        );
        assert!(
            (red(269) - red(270)).abs() <= 2,
            "Glow must fade across the old rectangular boundary"
        );
        assert!(
            red(300) < red(270),
            "Gradient must continue fading naturally"
        );
    }
}
#[test]
fn lyric_glows_keep_cover_hues_move_and_reuse_brushes() {
    unsafe {
        let canvas = Canvas::image(680, 280).unwrap();
        let mut frames = Vec::new();
        for (palette, seconds) in [
            ([0x3b0808; 3], 0.),
            ([0x3b0808; 3], 8.),
            ([0x083b08; 3], 8.),
            ([0x3b3b3b; 3], 8.),
        ] {
            let old = canvas
                .lyric_glow_brushes
                .borrow()
                .as_ref()
                .map(|(colors, brushes)| (*colors, brushes[0].as_raw()));
            canvas.target.BeginDraw();
            canvas.target.Clear(Some(&color(0x000000)));
            canvas.lyric_glow((382., 0., 278., 280.), palette, seconds, 42, 1.);
            canvas.end().unwrap();
            if let Some((colors, ptr)) = old
                && colors == palette
            {
                assert_eq!(
                    ptr,
                    canvas.lyric_glow_brushes.borrow().as_ref().unwrap().1[0].as_raw()
                );
            }
            let mut pixels = vec![0; 680 * 280 * 4];
            canvas
                .bitmap
                .as_ref()
                .unwrap()
                .CopyPixels(std::ptr::null(), 680 * 4, &mut pixels)
                .unwrap();
            assert!(
                pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[..3].iter().any(|v| *v > 25)),
                "glow must remain visible"
            );
            assert!(
                pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|p| p[..3].iter().all(|v| *v <= 110) && p[3] == 255),
                "bound glow brightness behind lyrics"
            );
            assert!(
                pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| i % 680 < 65)
                    .all(|(_, p)| p[..3] == [0, 0, 0]),
                "do not wash over the sidebar"
            );
            frames.push(pixels);
        }
        assert_ne!(frames[0], frames[1], "glows must move over time");
        let totals = |pixels: &[u8]| {
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .fold([0_u64; 3], |mut sum, p| {
                    for i in 0..3 {
                        sum[i] += u64::from(p[i]);
                    }
                    sum
                })
        };
        let red = totals(&frames[1]);
        let green = totals(&frames[2]);
        assert!(red[2] > red[1] * 5 && red[2] > red[0] * 5);
        assert!(green[1] > green[2] * 5 && green[1] > green[0] * 5);
    }
}
#[test]
fn compact_cover_and_context_share_one_reflective_glass_plate() {
    unsafe {
        let canvas = Canvas::image(48, 48).unwrap();
        canvas.target.BeginDraw();
        canvas.target.Clear(Some(&color(0x000000)));
        canvas.glass_content((9., 9., 29., 29.), 8., false, None, |b| {
            canvas.rect(b.0 + 1.2, b.1 + 1.2, b.2 - 2.4, b.3 - 2.4, 6.8, 0x334455);
        });
        canvas.end().unwrap();
        let mut pixels = vec![0; 48 * 48 * 4];
        canvas
            .bitmap
            .as_ref()
            .unwrap()
            .CopyPixels(std::ptr::null(), 48 * 4, &mut pixels)
            .unwrap();
        let pixel = |x: usize, y: usize| &pixels[(y * 48 + x) * 4..(y * 48 + x) * 4 + 4];
        assert!(
            pixel(23, 12)[2] > pixel(23, 28)[2],
            "reflection must cover artwork as well as the empty plate"
        );
        assert!(
            pixel(23, 22)[0] > pixel(23, 22)[2],
            "retain the artwork hue"
        );
        assert_eq!(pixel(9, 9), &[0, 0, 0, 255], "rounded outer corner");
        assert!(pixel(23, 9)[0] > pixel(23, 22)[0], "single thin upper rim");
    }
}
#[test]
fn played_rails_use_the_front_wave_colour_at_both_thicknesses() {
    unsafe {
        let ink = 0x8649cb;
        let expected = crate::motion::mix(ink, 0xffffff, 0.32);
        for thickness in [2.5, 4.] {
            let canvas = Canvas::image(200, 30).unwrap();
            canvas.target.BeginDraw();
            canvas.target.Clear(Some(&color(0x000000)));
            canvas.mini_wave_tinted(
                (10., 5., 180., 4.),
                0.5,
                0.,
                false,
                Some([ink; 2]),
                thickness,
            );
            canvas.target.EndDraw(None, None).unwrap();
            let mut pixels = vec![0; 200 * 30 * 4];
            canvas
                .bitmap
                .as_ref()
                .unwrap()
                .CopyPixels(std::ptr::null(), 200 * 4, &mut pixels)
                .unwrap();
            let p = &pixels[(11 * 200 + 30) * 4..(11 * 200 + 30) * 4 + 3];
            for (value, shift) in p.iter().zip([0, 8, 16]) {
                assert!((*value as i32 - ((expected >> shift) & 255) as i32).abs() <= 2);
            }
            let unplayed = &pixels[(11 * 200 + 150) * 4..(11 * 200 + 150) * 4 + 3];
            assert!(unplayed.iter().any(|value| *value < 100));
        }
    }
}
#[test]
fn tinted_wave_crests_cross_and_show_both_cover_colors() {
    unsafe {
        let primary = 0xcd368b;
        let secondary = 0xd92924;
        let front = crate::motion::mix(primary, 0xffffff, 0.32);
        let back = crate::motion::mix(secondary, 0xffffff, 0.12);
        let canvas = Canvas::image(200, 24).unwrap();
        let mut pixels = [0; 200 * 24 * 4];
        for amplitude in [6., 14.] {
            for seconds in [0., 1.5, 5., 30.] {
                canvas.target.BeginDraw();
                canvas.target.Clear(Some(&color(0x000000)));
                canvas.mini_wave_tinted(
                    (10., 10., 180., amplitude),
                    0.72,
                    seconds,
                    true,
                    Some([primary, secondary]),
                    4.,
                );
                canvas.target.EndDraw(None, None).unwrap();
                canvas
                    .bitmap
                    .as_ref()
                    .unwrap()
                    .CopyPixels(std::ptr::null(), 200 * 4, &mut pixels)
                    .unwrap();
                for y in 0..15 {
                    for x in (12..18).chain(133..138) {
                        let start = (y * 200 + x) * 4;
                        assert_eq!(
                            &pixels[start..start + 3],
                            &[0; 3],
                            "Wave rises above the rail near an endpoint at ({x}, {y})"
                        );
                    }
                }
                let mut leading = [0; 2];
                for x in 12..138 {
                    for y in 0..15 {
                        let start = (y * 200 + x) * 4;
                        let pixel = &pixels[start..start + 3];
                        if let Some(layer) = [back, front].into_iter().position(|ink| {
                            [0, 8, 16].into_iter().zip(pixel).all(|(shift, value)| {
                                u32::from(*value).abs_diff((ink >> shift) & 255) <= 2
                            })
                        }) {
                            leading[layer] += 1;
                            break;
                        }
                    }
                }
                assert!(
                    leading.into_iter().all(|count| count >= 12),
                    "One layer dominates at {amplitude}px, {seconds}s: {leading:?}"
                );
            }
        }
    }
}
#[test]
fn karaoke_ink_advances_and_stays_inside_wrapped_and_idle_viewports() {
    unsafe {
        let line = crate::lyrics::Line {
            at: 0.,
            end: Some(8.),
            text: "A long lyric that must remain inside its own reading area while it moves".into(),
            ..Default::default()
        };
        for scroll in [false, true] {
            let canvas = Canvas::image(240, 180).unwrap();
            let mut bright = Vec::new();
            for position in [0., 4., 8.] {
                canvas.target.BeginDraw();
                canvas.target.Clear(Some(&color(0x000000)));
                canvas.design_karaoke(
                    &line,
                    (position, 8.),
                    (20., 10., 175., 150.),
                    (15., 700, 2),
                    scroll,
                    1.,
                );
                canvas.target.EndDraw(None, None).unwrap();
                let mut pixels = vec![0; 240 * 180 * 4];
                canvas
                    .bitmap
                    .as_ref()
                    .unwrap()
                    .CopyPixels(std::ptr::null(), 240 * 4, &mut pixels)
                    .unwrap();
                let mut count = 0;
                for y in 0..180 {
                    for x in 0..240 {
                        let pixel = &pixels[(y * 240 + x) * 4..(y * 240 + x) * 4 + 3];
                        if pixel.iter().all(|v| *v > 210) {
                            count += 1;
                        }
                        if !(20..195).contains(&x) || !(10..160).contains(&y) {
                            assert!(pixel.iter().all(|v| *v <= 2), "Lyric escaped its viewport");
                        }
                    }
                }
                bright.push(count);
            }
            assert_eq!(bright[0], 0);
            assert!(bright[1] > 0);
            assert!(bright[2] > 0);
            if !scroll {
                assert!(bright[2] > bright[1]);
            }
        }
    }
}
#[test]
fn compact_wave_touches_the_bottom_without_a_rail() {
    unsafe {
        let canvas = Canvas::image(270, 42).unwrap();
        canvas.target.BeginDraw();
        canvas.target.Clear(Some(&color(0x000000)));
        canvas.mini_wave_tinted(
            (54., 37., 162., 9.),
            0.5,
            5.,
            true,
            Some([0x32cc88, 0xe057a7]),
            0.,
        );
        canvas.target.EndDraw(None, None).unwrap();
        let mut pixels = vec![0; 270 * 42 * 4];
        canvas
            .bitmap
            .as_ref()
            .unwrap()
            .CopyPixels(std::ptr::null(), 270 * 4, &mut pixels)
            .unwrap();
        let bottom = |x: usize| {
            let offset = (41 * 270 + x) * 4;
            &pixels[offset..offset + 3]
        };
        assert_ne!(bottom(95), &[0, 0, 0]);
        assert_eq!(bottom(56), &[0, 0, 0]);
        assert!((135..214).all(|x| bottom(x) == [0, 0, 0]));
    }
}
#[test]
fn tinted_idle_wave_does_not_pass_the_playhead_at_track_start() {
    unsafe {
        for progress in [0., 0.005, 0.03, 0.1, 0.5, 1.] {
            let canvas = Canvas::image(220, 24).unwrap();
            canvas.target.BeginDraw();
            canvas.target.Clear(Some(&color(0x000000)));
            canvas.mini_wave_tinted(
                (20., 5., 179., 6.),
                progress,
                5.,
                true,
                Some([0x32cc88, 0xe057a7]),
                2.5,
            );
            canvas.target.EndDraw(None, None).unwrap();
            let mut pixels = vec![0; 220 * 24 * 4];
            canvas
                .bitmap
                .as_ref()
                .unwrap()
                .CopyPixels(std::ptr::null(), 220 * 4, &mut pixels)
                .unwrap();
            let first_unplayed = (22. + 175. * progress).ceil() as usize + 1;
            for y in 0..10 {
                for x in first_unplayed..199 {
                    let p = &pixels[(y * 220 + x) * 4..(y * 220 + x) * 4 + 3];
                    let chroma = p.iter().max().unwrap() - p.iter().min().unwrap();
                    assert!(
                        chroma <= 8,
                        "Coloured wave ahead of playhead at {progress}: ({x},{y})"
                    );
                }
            }
        }
    }
}
#[test]
fn shelf_preview_keeps_aspect_ratio_and_neutral_margins() {
    unsafe {
        for (width, height, inside, margin) in
            [(80, 40, (20, 50), (50, 20)), (40, 80, (50, 20), (20, 50))]
        {
            let canvas = Canvas::image(100, 100).unwrap();
            let image = crate::artwork::PreviewImage {
                width,
                height,
                pixels: [0, 0, 255, 255].repeat((width * height) as usize),
            };
            canvas.target.BeginDraw();
            canvas.target.Clear(Some(&color(0x11171d)));
            canvas
                .image_preview("fixture", &image, 10., 10., 80., 80., 7.)
                .unwrap();
            canvas.target.EndDraw(None, None).unwrap();
            let mut pixels = vec![0; 100 * 100 * 4];
            canvas
                .bitmap
                .as_ref()
                .unwrap()
                .CopyPixels(std::ptr::null(), 400, &mut pixels)
                .unwrap();
            let pixel = |(x, y): (usize, usize)| &pixels[(y * 100 + x) * 4..(y * 100 + x) * 4 + 4];
            assert_eq!(pixel(inside), &[0, 0, 255, 255]);
            assert_eq!(pixel(margin), &[0x1d, 0x17, 0x11, 255]);
        }
    }
}
#[test]
fn fresh_surface_is_dark_before_its_first_content_frame() {
    unsafe {
        let canvas = Canvas::image(16, 16).expect("canvas");
        // Priming a surface must not make it eligible for content snapshots.
        assert!(!canvas.has_frame());
        assert!(canvas.snapshot().is_err());
        let mut pixels = vec![0u8; 16 * 16 * 4];
        canvas
            .bitmap
            .as_ref()
            .expect("bitmap")
            .CopyPixels(std::ptr::null(), 16 * 4, &mut pixels)
            .expect("pixels");
        for pixel in pixels.as_chunks::<4>().0 {
            assert_eq!(pixel, &[0x0c, 0x0a, 0x09, 0xff]);
        }
        canvas.begin_palette(palette(0));
        canvas.end().expect("first frame");
        assert!(canvas.has_frame());
        assert!(canvas.snapshot().is_ok());
    }
}
#[test]
fn interaction_cache_is_bounded_and_motion_setting_stops_frames() {
    unsafe {
        let canvas = Canvas::image(32, 32).expect("canvas");
        canvas.set_glass_motion(true);
        for x in 0..1200 {
            canvas.hover_amount((x as f32, 0., 20., 20.), false);
        }
        assert!(canvas.glass_states.borrow().len() <= 512);
        assert!(!canvas.glass_animating());
        assert_eq!(canvas.hover_amount((1199., 0., 20., 20.), true), 0.);
        assert!(canvas.glass_animating());
        canvas.set_glass_motion(false);
        assert_eq!(canvas.hover_amount((1199., 0., 20., 20.), true), 1.);
        assert!(!canvas.glass_animating());
    }
}
#[test]
fn island_mask_rounds_the_top_corners_without_losing_content() {
    unsafe {
        let canvas = Canvas::image(680, 280).unwrap();
        for (width, height, radius) in [(270., 50., 37.), (591., 101., 37.), (680., 280., 32.)] {
            let offset = (680. - width) / 2.;
            canvas
                .begin_shell_palette(
                    [0x203040; 3],
                    ShellOutline {
                        floating: 1.,
                        width,
                        height,
                        radius,
                        shape: 1.,
                        offset,
                    },
                )
                .unwrap();
            canvas.rect(0., 0., 680., 280., 0., 0x203040);
            canvas.end().unwrap();
            let mut pixels = vec![0; 680 * 280 * 4];
            canvas
                .bitmap
                .as_ref()
                .unwrap()
                .CopyPixels(std::ptr::null(), 680 * 4, &mut pixels)
                .unwrap();
            let alpha = |x: usize, y: usize| pixels[(y * 680 + x) * 4 + 3];
            assert_eq!(alpha(offset as usize, 0), 0);
            assert_eq!(alpha((offset + width - 1.) as usize, 0), 0);
            assert_eq!(alpha(340, 0), 255);
            assert_eq!(alpha(340, (height / 2.) as usize), 255);
            assert_eq!(alpha(offset as usize, (height - 1.) as usize), 0);
        }
    }
}
#[test]
fn shell_mask_preserves_fractional_corner_coverage_and_opaque_content() {
    unsafe {
        let canvas = Canvas::image(680, 280).unwrap();
        for (width, height, shape, radius) in [
            (310., 50., 0., 37.),
            (591., 101., 1., 37.),
            (680., 280., 1., 32.),
            (631.25, 177.75, 0.73, 34.5),
        ] {
            let outline = ShellOutline {
                floating: 0.,
                width,
                height,
                shape,
                radius,
                offset: (680. - width) / 2.,
            };
            canvas.begin_shell_palette([0x203040; 3], outline).unwrap();
            // Child content cannot paint outside the shell mask.
            canvas.rect(0., 0., 680., 280., 0., 0x203040);
            canvas.end().unwrap();
            let mut pixels = vec![0; 680 * 280 * 4];
            canvas
                .bitmap
                .as_ref()
                .unwrap()
                .CopyPixels(std::ptr::null(), 680 * 4, &mut pixels)
                .unwrap();
            let alpha = |x: usize, y: usize| pixels[(y * 680 + x) * 4 + 3];
            assert_eq!(alpha(340, 20), 255, "opaque center");
            assert_eq!(
                alpha(outline.offset as usize, height as usize - 1),
                0,
                "transparent corner"
            );
            let mut partial = 0;
            let mut left_coverage = 0_i64;
            let mut right_coverage = 0_i64;
            for y in (height as usize - 25)..height.ceil() as usize {
                for x in outline.offset as usize..(outline.offset + 70.) as usize {
                    let a = alpha(x, y);
                    if a > 0 && a < 255 {
                        partial += 1;
                    }
                    left_coverage += i64::from(a);
                    right_coverage += i64::from(alpha(679 - x, y));
                }
            }
            assert!(
                partial >= 12,
                "rounded corner needs partial pixel coverage: {partial}"
            );
            // Software D2D quantizes coverage per edge direction; compare
            // the total mirrored area within two pixels, not identical ink.
            assert!(
                (left_coverage - right_coverage).abs() <= 510,
                "asymmetric corner area: {left_coverage} vs {right_coverage}"
            );
            assert!(!canvas.shell_layer.get());
        }
    }
}
#[test]
fn monitor_badges_keep_fractional_edge_coverage_at_scaled_dpi() {
    unsafe {
        use crate::monitor::{Badges, Monitor};

        let outline = ShellOutline {
            floating: 1.,
            width: 250.,
            height: 34.,
            shape: 0.,
            radius: 37.,
            offset: 150.,
        };
        let badges = Badges::new(outline);
        let (x, y, w, h) = badges.memory;
        for dpi in [120, 144, 168, 192].map(crate::dpi::Scale::new) {
            let width = dpi.px(550) as usize;
            let height = dpi.px(43) as usize;
            let canvas = Canvas::image_at_dpi(width as u32, height as u32, dpi).unwrap();
            canvas.begin_shell_palette([0x203040; 3], outline).unwrap();
            canvas.finish_shell_clip();
            Monitor::default().draw_badges(&canvas, Badges::new(outline));
            canvas.end().unwrap();
            let frame = canvas.snapshot().unwrap();
            assert_eq!(frame.GetPixelSize().width as usize, width);
            assert!((frame.GetSize().width - 550.).abs() < 1.);

            let mut pixels = vec![0; width * height * 4];
            canvas
                .bitmap
                .as_ref()
                .unwrap()
                .CopyPixels(std::ptr::null(), (width * 4) as u32, &mut pixels)
                .unwrap();
            let alpha = |x, y| pixels[(y * width + x) * 4 + 3];
            let center_y = dpi.physical(y + h / 2.).round() as usize;
            assert_eq!(alpha(dpi.physical(x - 3.).round() as usize, center_y), 0);
            assert_eq!(
                alpha(dpi.physical(x + w / 2.).round() as usize, center_y),
                255
            );
            let left = dpi.physical(x).floor() as usize;
            let top = dpi.physical(y).floor() as usize;
            assert_eq!(alpha(left, top), 0);
            let radius = dpi.physical(h / 2.).ceil() as usize;
            let partial = (top..top + radius)
                .flat_map(|y| (left..left + radius).map(move |x| alpha(x, y)))
                .filter(|&a| a > 0 && a < 255)
                .count();
            assert!(
                partial >= 10,
                "rounded edge at DPI {}: {partial}",
                dpi.dpi()
            );
        }
    }
}

#[test]
fn monitor_badges_match_black_surface_and_render_load_bars() {
    unsafe {
        use crate::monitor::{Badges, Monitor};

        let outline = ShellOutline {
            floating: 1.,
            width: 250.,
            height: 34.,
            shape: 0.,
            radius: 37.,
            offset: 150.,
        };
        let badges = Badges::new(outline);
        let dpi = crate::dpi::Scale::new(192);
        let width = dpi.px(550) as usize;
        let height = dpi.px(43) as usize;
        let render_pixels = |usage| {
            let canvas = Canvas::image_at_dpi(width as u32, height as u32, dpi).unwrap();
            canvas.begin_shell_palette([0x203040; 3], outline).unwrap();
            canvas.finish_shell_clip();
            Monitor::with_usage(usage)
                .with_network(2.4 * 1024. * 1024., 128. * 1024.)
                .draw_badges(&canvas, Badges::new(outline));
            canvas.end().unwrap();
            let mut pixels = vec![0; width * height * 4];
            canvas
                .bitmap
                .as_ref()
                .unwrap()
                .CopyPixels(std::ptr::null(), (width * 4) as u32, &mut pixels)
                .unwrap();
            pixels
        };
        let pixel = |pixels: &[u8], x: f32, y: f32| {
            let px = dpi.physical(x).round() as usize;
            let py = dpi.physical(y).round() as usize;
            let i = (py * width + px) * 4;
            (pixels[i + 2], pixels[i + 1], pixels[i], pixels[i + 3])
        };

        let normal = render_pixels([Some(18.), Some(45.), Some(2.)]);
        let (nx, ny, nw, nh) = badges.net;
        // Round NET badge sits cleanly beside CPU with a transparent gap and cyan ring arc.
        assert_eq!(pixel(&normal, nx + nw + 3., ny + nh / 2.).3, 0);
        let net_ring_top = pixel(&normal, nx + nw / 2. + 4., ny + 2.8);
        assert!(net_ring_top.2 > 150 && net_ring_top.1 > 120);
        let (mx, my, _, _) = badges.memory;
        // Badge body shares the exact pure black matte surface with the island.
        assert_eq!(pixel(&normal, mx + 20., my + 24.), (0, 0, 0, 255));
        // RAM active bar at 45% paints periwinkle blue, GPU 2% paints a lavender tick.
        let ram_normal = pixel(&normal, mx + 14., my + 19.3);
        assert!(ram_normal.2 > ram_normal.0 && ram_normal.2 > 180);
        let gpu_low = pixel(&normal, mx + 63.5, my + 19.3);
        assert!(gpu_low.2 > 180 && gpu_low.0 > 150);

        // High-load (>= 85%) shifts CPU ring and RAM bar to warm amber.
        let hot = render_pixels([Some(91.), Some(88.), Some(76.)]);
        let ram_hot = pixel(&hot, mx + 14., my + 19.3);
        assert!(ram_hot.0 > 200 && ram_hot.1 > 140 && ram_hot.2 < 120);
    }
}

#[test]
#[ignore = "Creates two small temporary windows to sample DWM composition; run explicitly on an unlocked desktop"]
fn desktop_compositor_preserves_shell_alpha() {
    let _buffered_paint = crate::input::BufferedPainting::new().unwrap();
    unsafe extern "system" fn edit_proc(
        hwnd: HWND,
        msg: u32,
        wp: windows::Win32::Foundation::WPARAM,
        lp: windows::Win32::Foundation::LPARAM,
    ) -> windows::Win32::Foundation::LRESULT {
        unsafe {
            let original =
                std::mem::transmute::<isize, WNDPROC>(GetWindowLongPtrW(hwnd, GWLP_USERDATA));
            if msg == WM_ERASEBKGND {
                return windows::Win32::Foundation::LRESULT(1);
            }
            if msg == WM_PAINT && crate::input::paint_opaque(hwnd, original) {
                return windows::Win32::Foundation::LRESULT(0);
            }
            crate::input::call_opaque(hwnd, original, msg, wp, lp)
        }
    }
    unsafe extern "system" fn wndproc(
        hwnd: HWND,
        msg: u32,
        wp: windows::Win32::Foundation::WPARAM,
        lp: windows::Win32::Foundation::LPARAM,
    ) -> windows::Win32::Foundation::LRESULT {
        unsafe {
            if msg == WM_CTLCOLOREDIT {
                let dc = HDC(wp.0 as *mut _);
                let background = if GetWindowLongPtrW(hwnd, GWLP_USERDATA) == 1 {
                    crate::input::FIELD_COLORREF
                } else {
                    crate::input::TASK_FIELD_COLORREF
                };
                SetBkColor(dc, background);
                SetTextColor(dc, crate::input::TEXT_COLORREF);
                SetDCBrushColor(dc, background);
                return windows::Win32::Foundation::LRESULT(GetStockObject(DC_BRUSH).0 as isize);
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
    }
    use windows::Win32::{
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{Controls::MARGINS, WindowsAndMessaging::*},
    };
    unsafe {
        let instance = GetModuleHandleW(None).unwrap();
        let background_brush = CreateSolidBrush(windows::Win32::Foundation::COLORREF(0xff00ff));
        let class = w!("Horizon.AlphaProbe");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hbrBackground: background_brush,
            lpszClassName: class,
            ..Default::default()
        });
        let mut work = windows::Win32::Foundation::RECT::default();
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut work as *mut windows::Win32::Foundation::RECT).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .unwrap();
        let (x, y) = (work.left + 16, work.bottom - 116);
        let back = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class,
            w!("Horizon alpha test background"),
            WS_POPUP,
            x,
            y,
            100,
            100,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .unwrap();
        let front = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED,
            class,
            w!("Horizon alpha test surface"),
            WS_POPUP | WS_CLIPCHILDREN,
            x + 10,
            y + 10,
            80,
            80,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .unwrap();
        SetLayeredWindowAttributes(
            front,
            windows::Win32::Foundation::COLORREF(0),
            255,
            LWA_ALPHA,
        )
        .unwrap();
        DwmExtendFrameIntoClientArea(
            front,
            &MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            },
        )
        .unwrap();
        let guard = crate::layout::contour(82., 81., 1., 21.)
            .into_iter()
            .map(|(x, y)| windows::Win32::Foundation::POINT {
                x: (x - 1.).round() as i32,
                y: y.round() as i32,
            })
            .collect::<Vec<_>>();
        let region = CreatePolygonRgn(&guard, WINDING);
        assert_ne!(SetWindowRgn(front, Some(region), false), 0);
        let edit = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("EDIT"),
            w!(""),
            WS_CHILD | WS_VISIBLE,
            30,
            30,
            20,
            20,
            Some(front),
            None,
            Some(instance.into()),
            None,
        )
        .unwrap();
        let original = SetWindowLongPtrW(edit, GWLP_WNDPROC, edit_proc as *const () as isize);
        SetWindowLongPtrW(edit, GWLP_USERDATA, original);
        let canvas = Canvas::new(front, 80, 80, true, crate::dpi::Scale::STANDARD).unwrap();
        canvas
            .begin_shell_palette(
                [0x203040; 3],
                ShellOutline {
                    floating: 0.,
                    width: 80.,
                    height: 80.,
                    shape: 1.,
                    radius: 20.,
                    offset: 0.,
                },
            )
            .unwrap();
        canvas.end().unwrap();
        let _ = ShowWindow(back, SW_SHOWNOACTIVATE);
        let _ = UpdateWindow(back);
        let _ = ShowWindow(front, SW_SHOWNOACTIVATE);
        let _ = UpdateWindow(edit);
        // Present after show, matching the retained HWND target's lifecycle.
        canvas
            .begin_shell_palette(
                [0x203040; 3],
                ShellOutline {
                    floating: 0.,
                    width: 80.,
                    height: 80.,
                    shape: 1.,
                    radius: 20.,
                    offset: 0.,
                },
            )
            .unwrap();
        canvas.end().unwrap();
        DwmFlush().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(150));
        let dc = GetDC(None);
        let corner = GetPixel(dc, x + 11, y + 88).0;
        let center = GetPixel(dc, x + 50, y + 30).0;
        let child = GetPixel(dc, x + 50, y + 50).0;
        let mut partial = 0;
        for py in 60..80 {
            for px in 0..25 {
                let pixel = GetPixel(dc, x + 10 + px, y + 10 + py).0;
                if pixel != 0xff00ff && pixel != 0x403020 && pixel != 0xffffffff {
                    partial += 1;
                }
            }
        }
        SendMessageW(
            edit,
            WM_CHAR,
            Some(windows::Win32::Foundation::WPARAM('A' as usize)),
            Some(windows::Win32::Foundation::LPARAM(1)),
        );
        SendMessageW(
            edit,
            windows::Win32::UI::Controls::EM_SETSEL,
            Some(windows::Win32::Foundation::WPARAM(0)),
            Some(windows::Win32::Foundation::LPARAM(1)),
        );
        SendMessageW(
            edit,
            windows::Win32::UI::Controls::EM_REPLACESEL,
            Some(windows::Win32::Foundation::WPARAM(1)),
            Some(windows::Win32::Foundation::LPARAM(w!("B").0 as isize)),
        );
        let mut text = [0_u16; 8];
        let count = GetWindowTextW(edit, &mut text);
        DwmFlush().unwrap();
        let after_typing = GetPixel(dc, x + 58, y + 58).0;
        let mut letters = 0;
        for py in 40..59 {
            for px in 40..59 {
                let pixel = GetPixel(dc, x + px, y + py).0;
                if pixel & 255 > 180 && (pixel >> 8) & 255 > 180 && (pixel >> 16) & 255 > 180 {
                    letters += 1;
                }
            }
        }
        SetWindowLongPtrW(front, GWLP_USERDATA, 1);
        SendMessageW(
            edit,
            WM_SETTEXT,
            None,
            Some(windows::Win32::Foundation::LPARAM(w!("").0 as isize)),
        );
        DwmFlush().unwrap();
        let calendar_field = GetPixel(dc, x + 50, y + 50).0;
        let _ = ReleaseDC(None, dc);
        drop(canvas);
        DestroyWindow(front).unwrap();
        DestroyWindow(back).unwrap();
        UnregisterClassW(class, Some(instance.into())).unwrap();
        let _ = DeleteObject(background_brush.into());
        assert_eq!(
            corner, 0xff00ff,
            "DWM must reveal the probe background at the transparent corner; center={center:06x}"
        );
        assert_eq!(center, 0x403020, "shell interior must remain opaque");
        assert_eq!(
            child,
            crate::input::TASK_FIELD_COLORREF.0,
            "dark native child edit must remain opaque"
        );
        assert_eq!(
            String::from_utf16_lossy(&text[..count as usize]),
            "B",
            "typing and replacement remain native"
        );
        assert!(
            letters > 4,
            "typed text must remain visible on the dark input: {letters}"
        );
        assert_eq!(
            after_typing,
            crate::input::TASK_FIELD_COLORREF.0,
            "input remains opaque after native edits"
        );
        assert_eq!(
            calendar_field,
            crate::input::FIELD_COLORREF.0,
            "calendar input stays opaque too"
        );
        assert!(
            partial >= 12,
            "DWM must preserve fractional edge pixels through the guarded Win32 region: {partial}"
        );
    }
}
#[test]
fn music_toggle_marker_tracks_selected_state_without_hover() {
    unsafe {
        let canvas = Canvas::image(64, 64).unwrap();
        canvas.set_glass_motion(false);
        for active in [false, true, false] {
            canvas.begin_palette([0; 3]);
            canvas.glass_content((7., 7., 50., 50.), 17., false, Some(active), |_| {});
            canvas.end().unwrap();
            let mut pixels = vec![0; 64 * 64 * 4];
            canvas
                .bitmap
                .as_ref()
                .unwrap()
                .CopyPixels(std::ptr::null(), 64 * 4, &mut pixels)
                .unwrap();
            assert_eq!(pixels[(52 * 64 + 32) * 4] > 190, active);
        }
    }
}
#[test]
fn music_glass_is_opaque_and_its_reflection_survives_without_hover() {
    unsafe {
        let mut faces = Vec::new();
        for backdrop in [0x990000, 0x000099] {
            let canvas = Canvas::image(64, 64).unwrap();
            canvas.begin_palette([backdrop; 3]);
            assert_eq!(canvas.glass_button((7., 7., 50., 50.), 17., false), 0.);
            canvas.end().unwrap();
            let mut pixels = vec![0; 64 * 64 * 4];
            canvas
                .bitmap
                .as_ref()
                .unwrap()
                .CopyPixels(std::ptr::null(), 64 * 4, &mut pixels)
                .unwrap();
            let pixel =
                |x: usize, y: usize| pixels[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4].to_vec();
            assert_eq!(pixel(32, 32)[3], 255);
            assert!(
                pixel(32, 7)[0] > pixel(32, 32)[0] + 20,
                "visible upper rim while idle"
            );
            assert!(
                pixel(32, 13)[0] > pixel(32, 40)[0],
                "face reflection fades downwards"
            );
            faces.push(pixel(32, 32));
        }
        assert_eq!(
            faces[0], faces[1],
            "wallpaper must not tint the solid button face"
        );
        for (name, bytes) in [
            (
                "media-pause",
                include_bytes!("../../assets/figma/media-pause-glyph.png").as_slice(),
            ),
            (
                "media-lyrics",
                include_bytes!("../../assets/figma/media-lyrics-glyph.png").as_slice(),
            ),
            (
                "peek-pause",
                include_bytes!("../../assets/figma/peek-pause-glyph.png").as_slice(),
            ),
        ] {
            let canvas = Canvas::image(50, 50).unwrap();
            canvas.target.BeginDraw();
            canvas.target.Clear(Some(&D2D1_COLOR_F::default()));
            canvas
                .design_asset(name, bytes, (0., 0., 50., 50.))
                .unwrap();
            canvas.end().unwrap();
            let mut pixels = vec![0; 50 * 50 * 4];
            canvas
                .bitmap
                .as_ref()
                .unwrap()
                .CopyPixels(std::ptr::null(), 50 * 4, &mut pixels)
                .unwrap();
            assert_eq!(
                pixels[(25 * 50 + 4) * 4 + 3],
                0,
                "{name} still contains a baked-in plate"
            );
            assert!(
                pixels.as_chunks::<4>().0.iter().any(|p| p[3] > 240),
                "glyph must remain visible"
            );
        }
    }
}
#[test]
fn static_design_assets_keep_native_bitmap_dimensions() {
    unsafe {
        let canvas = Canvas::image(600, 400).unwrap();
        canvas.begin_palette(palette(0));
        canvas
            .design_asset(
                "nav-music",
                include_bytes!("../../assets/figma/nav-music.png"),
                (0., 0., 40., 40.),
            )
            .unwrap();
        canvas
            .design_asset(
                "shell",
                include_bytes!("../../assets/figma/shell.png"),
                (0., 0., 591., 369.),
            )
            .unwrap();
        canvas.end().unwrap();
        let assets = canvas.design_assets.borrow();
        let icon = assets["nav-music"].GetPixelSize();
        let shell = assets["shell"].GetPixelSize();
        assert_eq!((icon.width, icon.height), (40, 40));
        assert_eq!((shell.width, shell.height), (591, 369));
    }
}
#[test]
fn design_measurement_wraps_paragraphs_and_cache_stays_bounded() {
    unsafe {
        let c = Canvas::image(100, 100).unwrap();
        let short = c.design_measure("Rapat", 175., (18., 700, 3)).1;
        let long = c
            .design_measure(
                "Rapat koordinasi dan pembahasan desain aplikasi Horizon",
                175.,
                (18., 700, 3),
            )
            .1;
        assert!(long > short * 1.5);
        for i in 0..200 {
            c.design_measure(&format!("Judul agenda {i}"), 175., (12., 400, 3));
        }
        assert!(c.design_measurements.borrow().len() <= 128);
    }
}
#[test]
fn waveform_tapers_and_stays_in_bounds() {
    for back in [true, false] {
        assert_eq!(wave_height(0., 200., 2., back), 0.);
        assert_eq!(wave_height(200., 200., 2., back), 0.);
        for x in 0..=200 {
            assert!((0.0..=12.).contains(&wave_height(x as f64, 200., 2., back)));
        }
    }
}

#[test]
fn heart_icon_filled_draws_interior_pixels() {
    unsafe {
        let canvas = Canvas::image(32, 32).expect("Canvas creation");
        canvas.target.BeginDraw();
        canvas.target.Clear(Some(&color(0x000000)));
        canvas.icon_filled("heart", 4., 4., 24., 0xff4272);
        canvas.target.EndDraw(None, None).expect("EndDraw");
        let bitmap = canvas.bitmap.as_ref().expect("bitmap");
        let mut pixels = vec![0u8; (32 * 32 * 4) as usize];
        bitmap
            .CopyPixels(std::ptr::null(), 32 * 4, &mut pixels)
            .expect("CopyPixels");
        // Center interior of 24x24 heart at offset (4,4) is around (16, 14)
        let offset = (14 * 32 + 16) * 4;
        let b = pixels[offset];
        let g = pixels[offset + 1];
        let r = pixels[offset + 2];
        assert!(
            r > 200,
            "Heart interior must be filled with red (got r={r}, g={g}, b={b})"
        );

        // Also test unfilled icon leaves center empty
        let canvas_unfilled = Canvas::image(32, 32).expect("Canvas creation");
        canvas_unfilled.target.BeginDraw();
        canvas_unfilled.target.Clear(Some(&color(0x000000)));
        canvas_unfilled.icon("heart", 4., 4., 24., 0xcbd2d9);
        canvas_unfilled.target.EndDraw(None, None).expect("EndDraw");
        let bitmap2 = canvas_unfilled.bitmap.as_ref().expect("bitmap");
        let mut pixels2 = vec![0u8; (32 * 32 * 4) as usize];
        bitmap2
            .CopyPixels(std::ptr::null(), 32 * 4, &mut pixels2)
            .expect("CopyPixels");
        let r2 = pixels2[offset + 2];
        assert_eq!(r2, 0, "Heart interior must be hollow/empty when not filled");
    }
}
#[test]
fn liquid_glass_plate_renders_subtle_sheen_and_icon_preserves_solid_tint() {
    unsafe {
        let canvas = Canvas::image(48, 48).expect("Canvas creation");
        canvas.target.BeginDraw();
        canvas.target.Clear(Some(&color(0x0a0a0c)));
        // Render liquid glass background plate
        canvas.liquid_glass(6., 6., 36., 36., 10., Some(0x5fe0fa), true, false);
        // Render icon with solid cyan tint
        canvas.icon("droplet", 16., 16., 16., 0x5fe0fa);
        canvas.end().expect("end draw");
        let mut pixels = vec![0u8; 48 * 48 * 4];
        canvas
            .bitmap
            .as_ref()
            .unwrap()
            .CopyPixels(std::ptr::null(), 48 * 4, &mut pixels)
            .expect("CopyPixels");
        let pixel = |x: usize, y: usize| &pixels[(y * 48 + x) * 4..(y * 48 + x) * 4 + 4];

        // 1. Plate edge has top rim brighter than bottom rim
        let top_rim = pixel(24, 7);
        let bottom_rim = pixel(24, 41);
        assert!(
            top_rim[0] >= bottom_rim[0] && top_rim[1] >= bottom_rim[1],
            "Liquid glass rim highlight is brighter at the top"
        );

        // 2. The droplet outline icon stroke pixels inside 16..32 have cyan tint (b > 150, g > 150)
        let mut cyan_stroke_found = false;
        for iy in 16..32 {
            for ix in 16..32 {
                let px = pixel(ix, iy);
                if px[0] > 150 && px[1] > 150 {
                    cyan_stroke_found = true;
                    assert_eq!(px[3], 255, "Icon stroke has 100% solid opacity");
                    break;
                }
            }
            if cyan_stroke_found {
                break;
            }
        }
        assert!(
            cyan_stroke_found,
            "Droplet outline stroke preserves solid cyan tint"
        );
    }
}
#[test]
fn compact_liquid_glass_keeps_translucent_body_specular_rim_and_solid_foreground() {
    unsafe {
        use crate::monitor::{Badges, Monitor};

        let outline = ShellOutline {
            floating: 1.,
            width: 148.,
            height: 34.,
            shape: 1. - 9. / 14.,
            radius: 37.,
            offset: (550. - 148.) / 2.,
        };
        let glass_alpha = compact_glass_alpha(218);
        let canvas = Canvas::image(550, 43).expect("Canvas creation");
        canvas
            .begin_shell_surface(palette(0), outline, 1., glass_alpha)
            .expect("begin_shell_surface");
        canvas.presence_eyes(
            (outline.offset, 0., 60., outline.height),
            crate::mascot::EyePose::default(),
        );
        canvas.design_glass_clock_sized("11:00", (outline.offset + 76., 2., 58., 30.), 20.);
        canvas.draw_shell_glass_rim(outline, 1.);
        canvas.finish_shell_clip();
        let badges = Badges::new(outline);
        Monitor::with_usage([Some(18.), Some(45.), Some(12.)])
            .with_network(2.4 * 1024. * 1024., 128. * 1024.)
            .draw_badges_glass(&canvas, Badges::new(outline), 1., glass_alpha);
        canvas.end().expect("end draw");

        let mut pixels = vec![0u8; 550 * 43 * 4];
        canvas
            .bitmap
            .as_ref()
            .unwrap()
            .CopyPixels(std::ptr::null(), 550 * 4, &mut pixels)
            .expect("CopyPixels");
        let px = |x: usize, y: usize| {
            let i = (y * 550 + x) * 4;
            (pixels[i + 2], pixels[i + 1], pixels[i], pixels[i + 3])
        };

        assert_eq!(px((outline.offset - 3.) as usize, 17).3, 0);
        assert_eq!(px((outline.offset + outline.width + 3.) as usize, 17).3, 0);

        let shell_body = px((outline.offset + 68.) as usize, 17);
        assert!(
            (90..190).contains(&shell_body.3),
            "Compact shell body must be translucent smoked glass, got {:?}",
            shell_body
        );
        let shell_top_left_rim = px((outline.offset + outline.width * 0.16) as usize, 0);
        let shell_top_right_rim = px((outline.offset + outline.width * 0.84) as usize, 0);
        let shell_bottom_right_rim = px((outline.offset + outline.width * 0.84) as usize, 33);
        assert!(
            shell_top_left_rim.0 > shell_body.0 + 18,
            "Center pill top-left specular arc {:?} must exceed body {:?}",
            shell_top_left_rim,
            shell_body
        );
        assert!(
            shell_top_left_rim.0 > shell_top_right_rim.0 + 18,
            "Top-left specular arc {:?} must fade along top-right {:?}",
            shell_top_left_rim,
            shell_top_right_rim
        );
        assert!(
            shell_bottom_right_rim.0 > shell_top_right_rim.0 + 10,
            "Opposing bottom-right caustic arc {:?} must catch more light than top-right {:?}",
            shell_bottom_right_rim,
            shell_top_right_rim
        );

        let (mx, my, mw, mh) = badges.memory;
        let badge_body = px((mx + 20.) as usize, (my + 24.) as usize);
        assert!(
            (90..190).contains(&badge_body.3),
            "Monitor badge body must be translucent smoked glass, got {:?}",
            badge_body
        );
        let badge_top_left_rim = px((mx + mw * 0.16) as usize, my.round() as usize);
        let badge_bot_right_rim = px((mx + mw * 0.84) as usize, (my + mh - 1.).round() as usize);
        assert!(
            badge_top_left_rim.0 > badge_body.0 + 15,
            "Monitor badge top-left rim {:?} must exceed body {:?}",
            badge_top_left_rim,
            badge_body
        );
        assert!(
            badge_bot_right_rim.0 > badge_body.0 + 8,
            "Monitor badge bottom-right caustic rim {:?} must exceed body {:?}",
            badge_bot_right_rim,
            badge_body
        );

        let mut solid_clock = false;
        for y in 6..28 {
            for x in (outline.offset as usize + 76)..(outline.offset as usize + 132) {
                let p = px(x, y);
                if p.0 > 200 && p.3 == 255 {
                    solid_clock = true;
                    break;
                }
            }
        }
        assert!(
            solid_clock,
            "Compact clock text must render at 100% solid opacity"
        );

        let mut solid_mascot = false;
        for y in 6..28 {
            for x in (outline.offset as usize + 8)..(outline.offset as usize + 48) {
                let p = px(x, y);
                if p.0 > 200 && p.3 == 255 {
                    solid_mascot = true;
                    break;
                }
            }
        }
        assert!(
            solid_mascot,
            "Compact mascot must render at 100% solid opacity"
        );

        let ram_bar = px((mx + 14.) as usize, (my + 19.) as usize);
        assert_eq!(
            ram_bar.3, 255,
            "Active monitor load bar must stay 100% solid, got {:?}",
            ram_bar
        );
    }
}
#[test]
fn peek_liquid_glass_keeps_translucent_body_specular_rim_and_solid_foreground() {
    unsafe {
        let outline = ShellOutline {
            floating: 1.,
            width: 591.,
            height: 101.,
            shape: 1.,
            radius: 37.,
            offset: 0.,
        };
        let glass_alpha = compact_glass_alpha(242);
        let canvas = Canvas::image(591, 101).expect("Canvas creation");
        canvas
            .begin_shell_surface(palette(0), outline, 1., glass_alpha)
            .expect("begin_shell_surface");
        canvas.design_glass_clock("11.55", (71., 2., 147., 57.6));
        canvas.draw_shell_glass_rim(outline, 1.);
        canvas.finish_shell_clip();
        canvas.end().expect("end draw");

        let mut pixels = vec![0u8; 591 * 101 * 4];
        canvas
            .bitmap
            .as_ref()
            .unwrap()
            .CopyPixels(std::ptr::null(), 591 * 4, &mut pixels)
            .expect("CopyPixels");
        let px = |x: usize, y: usize| {
            let i = (y * 591 + x) * 4;
            (pixels[i + 2], pixels[i + 1], pixels[i], pixels[i + 3])
        };

        let peek_body = px(295, 50);
        assert!(
            (110..220).contains(&peek_body.3),
            "Peek shell body must be translucent smoked glass, got {:?}",
            peek_body
        );
        let peek_top_left_rim = px(95, 0);
        let peek_top_right_rim = px(495, 0);
        let peek_bot_right_rim = px(495, 100);
        assert!(
            peek_top_left_rim.0 > peek_body.0 + 18,
            "Peek top-left specular arc {:?} must exceed body {:?}",
            peek_top_left_rim,
            peek_body
        );
        assert!(
            peek_top_left_rim.0 > peek_top_right_rim.0 + 18,
            "Peek top-left specular arc {:?} must fade along top-right {:?}",
            peek_top_left_rim,
            peek_top_right_rim
        );
        assert!(
            peek_bot_right_rim.0 > peek_top_right_rim.0 + 10,
            "Peek bottom-right caustic arc {:?} must catch light vs top-right {:?}",
            peek_bot_right_rim,
            peek_top_right_rim
        );

        let mut solid_clock = false;
        for y in 8..50 {
            for x in 72..210 {
                let p = px(x, y);
                if p.0 > 200 && p.3 == 255 {
                    solid_clock = true;
                    break;
                }
            }
        }
        assert!(
            solid_clock,
            "Peek clock text must render at 100% solid opacity"
        );
    }
}
