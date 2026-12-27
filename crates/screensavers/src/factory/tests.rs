use super::{BASES, Factory, LOOP, Mode, Of, plan::World, route::*};
use crate::Options;
use crate::ShadeDraw;
use std::{collections::BTreeSet, time::Duration};

#[test]
fn mode_option_falls_back_to_normal() {
    let parse = |v: Option<&str>| {
        let mut o = Options::new();
        if let Some(v) = v {
            o.insert("mode".into(), v.into());
        }
        Mode::from_options(&o)
    };
    assert_eq!(parse(None), Mode::Normal);
    assert_eq!(parse(Some("")), Mode::Normal);
    assert_eq!(parse(Some("bad")), Mode::Normal);
    assert_eq!(parse(Some("99")), Mode::Normal);
    assert_eq!(parse(Some("0")), Mode::Economic);
    assert_eq!(parse(Some("1")), Mode::Normal);
    assert_eq!(parse(Some("2")), Mode::Ultra);
}

/// A number written down brings the same factory back.
#[test]
fn a_number_is_always_the_same_factory() {
    for (number, journey, event, made) in [
        (0, Journey::Gates, Event::None, [3856, 1100]),
        (3, Journey::Canyon, Event::None, [4668, 1100]),
        (5, Journey::Spire, Event::None, [4798, 1100]),
        (172, Journey::Wheel, Event::Giant, [4045, 1101]),
        (4_018_044_090, Journey::Canyon, Event::None, [3371, 1100]),
    ] {
        let traits = Traits::new(number);
        let path = fly_through(&traits);
        let w = World::new(traits, &path, false);
        assert_eq!((w.traits.journey, w.traits.event), (journey, event), "{number}");
        assert_eq!([w.locals.sizes.len(), w.flights], made, "{number}");
    }
}

/// All the shader's entry points, and a whole minute of what they are given:
/// every stretch a draw takes is instances that are there.
#[test]
fn a_minute_of_frames_stays_in_its_data() {
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    let read = |mode| {
        let source = super::shader(mode);
        let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|err| panic!("{}", err.emit_to_string(source)));
        let info = Validator::new(ValidationFlags::all() - ValidationFlags::BINDINGS, Capabilities::empty()).validate(&module).unwrap();
        // The entry points that need shadow maps to be there.
        let maps: Vec<_> = module.global_variables.iter().filter(|(_, v)| v.name.as_ref().is_some_and(|n| n.ends_with("_shadow"))).map(|(h, _)| h).collect();
        let shadowed: BTreeSet<String> = module.entry_points.iter().enumerate().filter(|(i, _)| maps.iter().any(|m| !info.get_entry_point(*i)[*m].is_empty())).map(|(_, e)| e.name.clone()).collect();
        (module, shadowed)
    };
    let (module, _) = read(Mode::Ultra);
    let mut used = BTreeSet::new();
    let fireworks = (0..).find(|n| Traits::new(*n).event == Event::Fireworks).unwrap();
    for mode in [Mode::Economic, Mode::Normal, Mode::Ultra] {
        let (_, shadowed) = read(mode);
        assert_eq!(shadowed.is_empty(), mode != Mode::Ultra);
        for number in [0, 3, 5, 172, 26, fireworks] {
            let mut f = Factory::new(Some(number), mode, 1);
            let world = f.show.coming.recv_timeout(Duration::from_secs(60)).expect("a factory");
            assert!(world.kept.iter().flatten().all(|v| v.is_finite()));
            f.show.world = Some(world);
            for (w, h) in [(1920, 1080), (3840, 2160), (260, 160), (1080, 1920)] {
                for tick in 0..240 {
                    f.time = tick as f64 * LOOP / 240.0;
                    f.advance(0.0);
                    f.frame(w, h);
                    assert!(f.data.iter().flatten().all(|v| v.is_finite()), "{number} at {}", f.time);
                    let world = f.show.world.as_ref().unwrap();
                    // A list ends before the next one starts, or the data does.
                    let listed = |f: &Factory, of: Of| (f.data.len() as f32 - f.data[BASES + of as usize / 4][of as usize % 4]) as u32 * 4;
                    let len = |l: &super::Layer| l.sizes.len() as u32;
                    // The roofs become the mark, though the camera is as
                    // straight above them as it is over the plan.
                    let bays = f.draws.iter().filter(|d| d.vertex == "vs_bay" && (51.25..54.95).contains(&f.time));
                    assert!(bays.clone().all(|d| d.fragment.starts_with("fs_seal")), "{mode:?} {number} at {}", f.time);
                    // The plan has no depth, palette or dither of its own.
                    assert!(f.time < 26.0 || f.draws.iter().all(|d| !d.fragment.starts_with("fs_plan")), "{mode:?} {number} at {}", f.time);
                    // Its shaders were made ready before it came.
                    let in_3d = (super::TILT..54.95).contains(&f.time);
                    let ready = super::soon(mode, super::samples_for(mode, true, w, h));
                    let ready = |d: &ShadeDraw, casts| ready.iter().any(|s| (s.draw.vertex, s.draw.fragment, s.draw.blend, s.depth, s.casts) == (d.vertex, d.fragment, d.blend, in_3d, casts));
                    for d in &f.draws {
                        assert!(in_3d || !shadowed.contains(d.fragment), "{mode:?} at {}: {d:?} has no shadow maps", f.time);
                        assert!(d.vertex == "vs_ink" || ready(d, false), "{mode:?} at {}: {d:?} is not made ready", f.time);
                    }
                    for d in f.casts.iter().flatten() {
                        assert!(!shadowed.contains(d.fragment));
                        assert!(ready(d, true), "{mode:?} at {}: {d:?} is not made ready", f.time);
                    }
                    for d in f.draws.iter().chain(f.casts.iter().flatten()) {
                        let (each, there) = match d.vertex {
                            "vs_ring" | "vs_cast_ring" | "vs_cast_far_ring" => (1008, world.wheels.1),
                            "vs_box" | "vs_cast_box" | "vs_cast_far_box" => (12, len(&world.boxes)),
                            "vs_box_listed" => (12, listed(&f, Of::BoxList)),
                            "vs_card_listed" => (4, listed(&f, Of::CardList)),
                            "vs_ware" | "vs_cast_ware" => (12, len(&world.cargo)),
                            "vs_drum" => (72, len(&world.drums)),
                            "vs_drum_fine" | "vs_cast_drum" | "vs_cast_far_drum" => (144, len(&world.drums)),
                            "vs_card_fine" | "vs_cast_card" | "vs_cast_far_card" => (4, len(&world.cards)),
                            "vs_arm" | "vs_cast_arm" => (60, len(&world.arms)),
                            "vs_local" | "vs_cast_local" => (60, len(&world.locals)),
                            "vs_glow_local" => (4, len(&world.locals)),
                            "vs_glow" => (4, world.travellers.1),
                            "vs_belt" | "vs_belt_far" | "vs_cast_belt" => (12, len(&world.belts)),
                            "vs_belt_flat" | "vs_belt_flat_fine" => (4, len(&world.belts)),
                            "vs_bay" | "vs_bay_outer" | "vs_bay_emblem" | "vs_bay_bar" | "vs_bay_word" => (4, len(&world.bays)),
                            "vs_light" => (4, world.lights.1),
                            "vs_smoke" => (4, world.puffs.1),
                            "vs_crowd" => (4, world.crowd.1),
                            "vs_sign" => (16, world.signs.1),
                            "vs_ink" => (4, f.ink.len() as u32),
                            _ if d.quads => (4, u32::MAX / 4),
                            _ => (3, u32::MAX / 3),
                        };
                        if d.quads {
                            assert!(d.first % 4 == 0 && d.count % 4 == 0, "{mode:?} {number} at {}: {d:?}", f.time);
                        }
                        assert!(d.count > 0 && d.first % each == 0 && d.count % each == 0 && d.first + d.count <= each * there, "{mode:?} {number} at {}: {d:?}", f.time);
                        if (51.25..54.95).contains(&f.time) && d.vertex == "vs_bay" {
                            assert!(d.fragment.starts_with("fs_seal"), "{mode:?} {number} at {}", f.time);
                        }
                        for name in [d.vertex, d.fragment].into_iter().filter(|n| !n.is_empty()) {
                            assert!(module.entry_points.iter().any(|e| e.name == name), "missing {name}");
                            used.insert(name);
                        }
                    }
                }
            }
        }
    }
    for e in &module.entry_points {
        assert!(used.contains(e.name.as_str()), "{} is never drawn", e.name);
    }
}

#[test]
fn simd_cull_matches_scalar() {
    use super::cull::CullParams;
    for number in [0, 3, 5, 172] {
        let traits = Traits::new(number);
        let route = Route::new(&traits);
        let path = fly_through(&traits);
        let world = World::new(traits, &path, false);
        let mut s_near = Vec::new();
        let mut s_glow = Vec::new();
        let mut v_near = Vec::new();
        let mut v_glow = Vec::new();
        for &t in &[22.5, 25.0, 28.0, 33.0, 38.0, 42.0, 47.0, 52.0] {
            let c = Camera::new(&route, t, 16.0 / 9.0);
            for glow_step in [1usize, 2, 4] {
                let p = CullParams::new(&c, 480.0, 270.0, 3.9, t, t, t >= 26.6, true, glow_step);
                world.cull.cull_scalar(&p, &mut s_near, &mut s_glow);
                world.cull.cull(&p, &mut v_near, &mut v_glow);
                assert_eq!(s_near, v_near, "near mismatch for factory {number} at {t} step {glow_step}");
                assert_eq!(s_glow, v_glow, "glow mismatch for factory {number} at {t} step {glow_step}");
                for &id in s_near.iter().chain(s_glow.iter()) {
                    assert!(id < world.travellers.1, "index {id} out of bounds");
                }
            }
        }
    }
}

/// Only a shaded picture carries the list of shaders to make ready, so the
/// opening must be one until that list was sent.
#[test]
fn the_opening_asks_for_its_shaders() {
    for mode in [Mode::Economic, Mode::Normal, Mode::Ultra] {
        let mut f = Factory::new(Some(0), mode, 1);
        let mut later = 0;
        for i in 0..60 {
            f.time = i as f64 * 0.05;
            f.age = 0.0;
            f.frame(1920, 1080);
            assert!(!f.sparse, "{mode:?} at {} asks for nothing", f.time);
            f.age = super::ASKING;
            f.frame(1920, 1080);
            later += f.sparse as u32;
        }
        assert!(later > 0, "{mode:?} never leaves the opening to the window");
    }
}

/// The time is on screens the camera comes to, wherever it flies.
#[test]
fn the_time_is_on_the_way() {
    use super::signs;
    for (text, shown) in [("23:40", [2, 3, 4, 0]), ("9:05", [10, 9, 0, 5]), ("09:05", [0, 9, 0, 5]), ("0:07", [10, 0, 0, 7])] {
        let n = signs::digits(text) as u32;
        assert_eq!([n / 1331, n / 121 % 11, n / 11 % 11, n % 11], shown, "{text}");
    }
    assert_eq!(signs::digits("٩:٠٥"), -1.0);
    // One of each journey, and one with a carrier in its sky.
    for number in [0, 3, 5, 26, 172] {
        let traits = Traits::new(number);
        let path = fly_through(&traits);
        let w = World::new(traits, &path, false);
        let shown = w.legible(&path);
        let read = shown.iter().filter(|k| **k > 0.5).count();
        assert!((2..=8).contains(&w.signs.1) && read * 5 > shown.len() * 2, "{number}: {} screens, read at {read} of {} steps", w.signs.1, shown.len());
    }
}
