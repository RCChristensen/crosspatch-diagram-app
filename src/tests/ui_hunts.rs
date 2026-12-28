// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The hunts that use the whole program the way a person might, looking for a window that keeps growing, one that does not fit the screen, a word broken across
//! two rows, or a program that breaks: every command's window watched while it settles, windows poked with clicks, scrolls, pinches and keys, the ribbon
//! clicked through, random use of the real drawing, and the language hunt. The longer ones are marked `#[ignore]` and run by hand (see `tests/mod.rs`).

use super::harness::Harness;
use crate::app::*;
use eframe::egui::{self, Modifiers, Pos2, Rect, pos2, vec2};

/// The windows (not menus or tips) on screen right now, with where and how big each is.
fn open_windows(h: &Harness) -> Vec<(egui::Id, Rect)> {
    h.ctx.memory(|m| m.areas().visible_layer_ids().into_iter().filter(|l| l.order == egui::Order::Middle).filter_map(|l| m.area_rect(l.id).map(|r| (l.id, r))).collect())
}

/// Run every command in the command search, one at a time, on a fresh program with a drawing in it; for each command that opens a window, watch that window
/// for a while. A window must settle to one size (not creep bigger a little every frame, as the From Template window once did) and must fit on the screen.
fn watch_every_window(doc_name: &str, load: &dyn Fn(&mut App), screen_h: f32) -> Vec<String> {
    let mut problems = Vec::new();
    for cmd in crate::commands::COMMANDS {
        let mut h = Harness::new();
        h.screen_h = screen_h;
        load(&mut h.app);
        for _ in 0..3 {
            h.frame();
        }
        let before: std::collections::HashSet<egui::Id> = open_windows(&h).into_iter().map(|w| w.0).collect();
        let ctx = h.ctx.clone();
        (cmd.run)(&mut h.app, &ctx);
        for _ in 0..4 {
            h.frame();
        }
        let opened: Vec<egui::Id> = open_windows(&h).into_iter().map(|w| w.0).filter(|id| !before.contains(id)).collect();
        if opened.is_empty() {
            continue;
        }
        // Let it settle, then watch: its size must not change from frame to frame.
        for _ in 0..12 {
            h.frame();
        }
        let steady: std::collections::HashMap<egui::Id, Rect> = open_windows(&h).into_iter().filter(|w| opened.contains(&w.0)).collect();
        for frame in 0..30 {
            h.frame();
            for (id, r) in open_windows(&h).into_iter().filter(|w| opened.contains(&w.0)) {
                let Some(base) = steady.get(&id) else { continue };
                if (r.width() - base.width()).abs() > 1.0 || (r.height() - base.height()).abs() > 1.0 {
                    problems.push(format!("[{doc_name}, screen {screen_h}] \"{}\": a window kept changing size ({:.0}x{:.0} -> {:.0}x{:.0}, frame {frame} after settling)", cmd.name, base.width(), base.height(), r.width(), r.height()));
                    break;
                }
            }
        }
        for (id, r) in open_windows(&h).into_iter().filter(|w| opened.contains(&w.0)) {
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(1440.0, screen_h));
            if r.width() > screen.width() + 1.0 || r.height() > screen.height() + 1.0 {
                problems.push(format!("[{doc_name}, screen {screen_h}] \"{}\": a window is bigger than the screen ({:.0}x{:.0} on {:.0}x{:.0}) {id:?}", cmd.name, r.width(), r.height(), screen.width(), screen.height()));
            }
        }
    }
    problems
}

#[test]
fn every_window_the_commands_open_settles_to_one_size_and_fits_the_screen() {
    let mut problems = Vec::new();
    problems.extend(watch_every_window("sample", &|_| {}, 900.0));
    problems.extend(watch_every_window(
        "example servers, two selected",
        &|a| {
            a.doc = crate::servers::example_servers();
            a.page = 0;
            a.selection = a.doc.pages[0].shapes.iter().take(2).map(|s| Sel::Shape(s.id)).collect();
        },
        700.0,
    ));
    problems.extend(watch_every_window(
        "example network",
        &|a| {
            a.doc = crate::examples::example_network();
            a.page = 0;
            a.selection.clear();
        },
        560.0,
    ));
    assert!(problems.is_empty(), "{} window problem(s):\n{}", problems.len(), problems.join("\n"));
}


/// Do something a person might do inside a window, at a random spot of it, and describe it.
fn poke(h: &mut Harness, r: Rect, rng: &mut crate::tests::random_edits::Rng) -> String {
    use eframe::egui::{Event, Key, MouseWheelUnit};
    let at = pos2(r.min.x + 4.0 + rng.range(0.0, (r.width() - 8.0).max(1.0)), r.min.y + 4.0 + rng.range(0.0, (r.height() - 8.0).max(1.0)));
    match rng.below(8) {
        0 | 1 => {
            h.click(at);
            format!("click at {:.0},{:.0}", at.x, at.y)
        }
        2 | 3 => {
            h.move_to(at);
            let delta = vec2(0.0, rng.range(-250.0, 250.0));
            h.events.push(Event::MouseWheel { unit: MouseWheelUnit::Point, delta, phase: eframe::egui::TouchPhase::Move, source: eframe::egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE });
            h.frame();
            format!("scroll {:.0} at {:.0},{:.0}", delta.y, at.x, at.y)
        }
        4 => {
            h.move_to(at);
            let delta = vec2(rng.range(-200.0, 200.0), rng.range(-50.0, 50.0));
            h.events.push(Event::MouseWheel { unit: MouseWheelUnit::Point, delta, phase: eframe::egui::TouchPhase::Move, source: eframe::egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE });
            h.frame();
            "sideways scroll".to_string()
        }
        5 => {
            h.move_to(at);
            let z = if rng.chance(50) { 1.15 } else { 0.87 };
            h.events.push(Event::Zoom(z));
            h.frame();
            format!("pinch zoom {z}")
        }
        6 => {
            let word = ["a", "net", "10.0", "zzz", "x y"][rng.below(5)];
            h.events.push(Event::Text(word.into()));
            h.frame();
            format!("type {word:?}")
        }
        _ => {
            let key = [Key::Enter, Key::Tab, Key::ArrowDown, Key::ArrowRight, Key::Backspace][rng.below(5)];
            h.key(key, Modifiers::NONE);
            format!("key {key:?}")
        }
    }
}

/// Where each open window is: its name and its box.
type WindowSizes = Vec<(egui::Id, Rect)>;

/// How big each window is, after letting the program draw a few frames: the sizes of every window, checked twice a few frames apart.
fn sizes_after_settling(h: &mut Harness) -> (WindowSizes, WindowSizes) {
    for _ in 0..6 {
        h.frame();
    }
    let first = open_windows(h);
    for _ in 0..8 {
        h.frame();
    }
    (first, open_windows(h))
}

/// Poke at the windows that are open, like a person: clicks, scrolling, pinching, typing and keys. After every poke the windows must settle to a steady size,
/// and none may be bigger than the screen. Returns what went wrong, with the pokes that led to it.
fn poke_open_windows(h: &mut Harness, screen_h: f32, pokes: usize, rng: &mut crate::tests::random_edits::Rng) -> Option<String> {
    let mut done: Vec<String> = Vec::new();
    for k in 0..pokes {
        let wins = open_windows(h);
        let &(_, r) = wins.get(rng.below(wins.len().max(1)))?;
        done.push(poke(h, r, rng));
        let (first, second) = sizes_after_settling(h);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1440.0, screen_h));
        let mut bad = None;
        let moved = |a: &Rect, b: &Rect| (a.width() - b.width()).abs() > 1.0 || (a.height() - b.height()).abs() > 1.0;
        if first.iter().any(|(id, a)| second.iter().any(|(i2, b)| i2 == id && moved(a, b))) {
            // Still changing between the two looks: a window that is only slow to settle stops soon, one that keeps growing does not.
            for _ in 0..90 {
                h.frame();
            }
            let third = open_windows(h);
            for (id, b) in &second {
                if let Some((_, c)) = third.iter().find(|w| w.0 == *id)
                    && moved(b, c)
                {
                    bad = Some(format!("a window kept changing size ({:.0}x{:.0} -> {:.0}x{:.0} 90 frames later)", b.width(), b.height(), c.width(), c.height()));
                }
            }
        }
        for (_, b) in &second {
            if b.width() > screen.width() + 1.0 || b.height() > screen.height() + 1.0 {
                bad = Some(format!("a window is bigger than the screen ({:.0}x{:.0})", b.width(), b.height()));
            }
        }
        if let Some(what) = bad {
            return Some(format!("after poke {k}: {what}. The pokes so far: {}", done.join("; ")));
        }
    }
    None
}

/// Open every window a command can open, then poke at it (see `poke_open_windows`).
fn poke_every_window(doc_name: &str, load: &dyn Fn(&mut App), screen_h: f32, pokes: usize, seed: u64) -> Vec<String> {
    let mut problems = Vec::new();
    for (n, cmd) in crate::commands::COMMANDS.iter().enumerate() {
        let mut h = Harness::new();
        h.screen_h = screen_h;
        load(&mut h.app);
        for _ in 0..3 {
            h.frame();
        }
        let before: std::collections::HashSet<egui::Id> = open_windows(&h).into_iter().map(|w| w.0).collect();
        let ctx = h.ctx.clone();
        (cmd.run)(&mut h.app, &ctx);
        for _ in 0..4 {
            h.frame();
        }
        if open_windows(&h).iter().all(|w| before.contains(&w.0)) {
            continue;
        }
        let mut rng = crate::tests::random_edits::Rng(seed * 1_000_003 + n as u64 * 7_919 + 88172645463325252);
        if let Some(what) = poke_open_windows(&mut h, screen_h, pokes, &mut rng) {
            problems.push(format!("[{doc_name}, screen {screen_h}] \"{}\" {what}", cmd.name));
        }
    }
    problems
}

/// How many times a ribbon click left a window open (a check that the clicking really reaches windows).
static RIBBON_WINDOWS_SEEN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Click about on each ribbon tab (every button is somewhere along it) and poke at whatever windows open. This reaches the windows no command opens.
fn click_through_the_ribbon(doc_name: &str, load: &dyn Fn(&mut App), screen_h: f32, clicks: usize, pokes: usize, seed: u64) -> Vec<String> {
    let mut problems = Vec::new();
    for (t, tab) in [Tab::File, Tab::Home, Tab::Insert, Tab::Design, Tab::View, Tab::Review, Tab::Network, Tab::Servers, Tab::Data].into_iter().enumerate() {
        let mut h = Harness::new();
        h.screen_h = screen_h;
        load(&mut h.app);
        h.app.tab = tab;
        for _ in 0..4 {
            h.frame();
        }
        let mut rng = crate::tests::random_edits::Rng(seed * 998_244_353 + t as u64 * 104_729 + 88172645463325252);
        for k in 0..clicks {
            // The ribbon band: under the tab names and the top bar, above the drawing.
            let at = pos2(rng.range(6.0, 1434.0), rng.range(52.0, 150.0));
            h.click(at);
            for _ in 0..4 {
                h.frame();
            }
            if !open_windows(&h).is_empty() {
                RIBBON_WINDOWS_SEEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            if let Some(what) = poke_open_windows(&mut h, screen_h, pokes, &mut rng) {
                problems.push(format!("[{doc_name}, screen {screen_h}] ribbon tab {tab:?}, click {k} at {:.0},{:.0}: {what}", at.x, at.y));
                break;
            }
            // Put the tab back (a click may have gone to another one) and close any menu.
            h.app.tab = tab;
        }
    }
    problems
}

#[test]
fn clicking_scrolling_and_typing_in_any_window_never_makes_it_keep_growing() {
    let mut problems = Vec::new();
    problems.extend(poke_every_window("sample", &|_| {}, 900.0, 10, 1));
    problems.extend(poke_every_window(
        "example servers",
        &|a| {
            a.doc = crate::servers::example_servers();
            a.page = 0;
            a.selection = a.doc.pages[0].shapes.iter().take(2).map(|s| Sel::Shape(s.id)).collect();
        },
        640.0,
        10,
        2,
    ));
    assert!(problems.is_empty(), "{} window problem(s):\n{}", problems.len(), problems.join("\n"));
}

#[test]
#[ignore = "a longer hunt: cargo test poke_every_window_long -- --ignored"]
fn poke_every_window_long() {
    let mut problems = Vec::new();
    for seed in 1..=4u64 {
        problems.extend(poke_every_window("sample", &|_| {}, 900.0, 40, seed));
        problems.extend(poke_every_window("sample, small screen", &|_| {}, 560.0, 40, seed + 10));
        problems.extend(poke_every_window(
            "example servers",
            &|a| {
                a.doc = crate::servers::example_servers();
                a.page = 0;
                a.selection = a.doc.pages[0].shapes.iter().take(3).map(|s| Sel::Shape(s.id)).collect();
            },
            700.0,
            40,
            seed + 20,
        ));
        problems.extend(poke_every_window(
            "example network",
            &|a| {
                a.doc = crate::examples::example_network();
                a.page = 0;
                a.selection.clear();
            },
            760.0,
            40,
            seed + 30,
        ));
    }
    assert!(problems.is_empty(), "{} window problem(s):\n{}", problems.len(), problems.join("\n"));
}


#[test]
fn clicking_through_the_ribbon_and_poking_what_opens_never_makes_a_window_keep_growing() {
    let problems = click_through_the_ribbon("sample", &|_| {}, 900.0, 25, 4, 5);
    assert!(RIBBON_WINDOWS_SEEN.load(std::sync::atomic::Ordering::Relaxed) >= 5, "the ribbon clicks opened hardly any windows, so the test proved little: {}", RIBBON_WINDOWS_SEEN.load(std::sync::atomic::Ordering::Relaxed));
    assert!(problems.is_empty(), "{} window problem(s):\n{}", problems.len(), problems.join("\n"));
}

#[test]
#[ignore = "a longer hunt: cargo test click_through_the_ribbon_long -- --ignored"]
fn click_through_the_ribbon_long() {
    let mut problems = Vec::new();
    for seed in 1..=4u64 {
        problems.extend(click_through_the_ribbon("sample", &|_| {}, 900.0, 80, 8, seed));
        problems.extend(click_through_the_ribbon(
            "example servers, small screen",
            &|a| {
                a.doc = crate::servers::example_servers();
                a.page = 0;
                a.selection = a.doc.pages[0].shapes.iter().take(3).map(|s| Sel::Shape(s.id)).collect();
            },
            600.0,
            80,
            8,
            seed + 10,
        ));
    }
    assert!(problems.is_empty(), "{} window problem(s):\n{}", problems.len(), problems.join("\n"));
}

/// Undo steps made by all the random use together.
static RANDOM_USE_CHANGES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// A person using the program at random: clicks, double clicks, right clicks, drags (with Option or Shift held now and then), shortcuts, typing and scrolling,
/// anywhere on the whole screen, on a real drawing. After every action nothing may panic, the drawing must be intact, and every window must settle.
fn use_the_program_at_random(doc_name: &str, load: &dyn Fn(&mut App), screen_h: f32, actions: usize, seed: u64) -> Result<(), String> {
    use eframe::egui::{Event, Key, PointerButton};
    let mut h = Harness::new();
    h.screen_h = screen_h;
    load(&mut h.app);
    h.app.need_fit = true;
    for _ in 0..4 {
        h.frame();
    }
    let mut rng = crate::tests::random_edits::Rng(seed * 6_700_417 + 88172645463325252);
    let mut done: Vec<String> = Vec::new();
    for n in 0..actions {
        // Most pointer actions aim at a shape (or near one), the rest anywhere on the screen.
        let on_a_shape = |h: &Harness, rng: &mut crate::tests::random_edits::Rng| -> Pos2 {
            let page = h.app.cur();
            if !page.shapes.is_empty() && rng.chance(70) {
                let s = &page.shapes[rng.below(page.shapes.len())];
                let p = h.screen(s.center + vec2(rng.range(-0.4, 0.4) * s.size.x, rng.range(-0.4, 0.4) * s.size.y));
                pos2(p.x.clamp(2.0, 1438.0), p.y.clamp(2.0, screen_h - 2.0))
            } else {
                pos2(rng.range(2.0, 1438.0), rng.range(2.0, screen_h - 2.0))
            }
        };
        let at = on_a_shape(&h, &mut rng);
        let to = if rng.chance(70) { pos2((at.x + rng.range(-250.0, 250.0)).clamp(2.0, 1438.0), (at.y + rng.range(-200.0, 200.0)).clamp(2.0, screen_h - 2.0)) } else { pos2(rng.range(2.0, 1438.0), rng.range(2.0, screen_h - 2.0)) };
        let what = match rng.below(14) {
            0..=3 => {
                h.click(at);
                format!("click {:.0},{:.0}", at.x, at.y)
            }
            4 => {
                h.double_click(at);
                format!("double click {:.0},{:.0}", at.x, at.y)
            }
            5 | 6 => {
                h.move_to(at);
                for pressed in [true, false] {
                    h.events.push(Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
                    h.frame();
                }
                h.frame();
                format!("right click {:.0},{:.0}", at.x, at.y)
            }
            7 | 8 => {
                h.held = if rng.chance(30) { Modifiers::ALT } else if rng.chance(30) { Modifiers::SHIFT } else { Modifiers::NONE };
                h.drag(at, to);
                let note = format!("drag {:.0},{:.0} to {:.0},{:.0} holding {:?}", at.x, at.y, to.x, to.y, h.held);
                h.held = Modifiers::NONE;
                note
            }
            9 => {
                let (key, mods) = [
                    (Key::A, Modifiers::COMMAND),
                    (Key::D, Modifiers::COMMAND),
                    (Key::G, Modifiers::COMMAND),
                    (Key::G, Modifiers::COMMAND | Modifiers::SHIFT),
                    (Key::Z, Modifiers::COMMAND),
                    (Key::Z, Modifiers::COMMAND | Modifiers::SHIFT),
                    (Key::C, Modifiers::COMMAND),
                    (Key::V, Modifiers::COMMAND),
                    (Key::V, Modifiers::COMMAND | Modifiers::SHIFT),
                    (Key::Delete, Modifiers::NONE),
                    (Key::Escape, Modifiers::NONE),
                    (Key::Tab, Modifiers::ALT),
                    (Key::CloseBracket, Modifiers::COMMAND),
                    (Key::OpenBracket, Modifiers::COMMAND | Modifiers::SHIFT),
                    (Key::ArrowLeft, Modifiers::SHIFT),
                    (Key::Num1, Modifiers::COMMAND),
                    (Key::Num3, Modifiers::COMMAND),
                    (Key::K, Modifiers::COMMAND),
                    (Key::Enter, Modifiers::NONE),
                    (Key::F2, Modifiers::NONE),
                ][rng.below(20)];
                h.key(key, mods);
                format!("key {key:?} {mods:?}")
            }
            10 => {
                h.move_to(at);
                let delta = vec2(rng.range(-80.0, 80.0), rng.range(-300.0, 300.0));
                h.events.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE });
                h.frame();
                format!("scroll {:.0},{:.0}", delta.x, delta.y)
            }
            11 => {
                let word = ["a", "net", "core", "10.0.0.1", "x\ny", "servers"][rng.below(6)];
                h.events.push(Event::Text(word.into()));
                h.frame();
                format!("type {word:?}")
            }
            12 => {
                h.app.tab = [Tab::File, Tab::Home, Tab::Insert, Tab::Design, Tab::View, Tab::Review, Tab::Network, Tab::Servers, Tab::Data][rng.below(9)];
                h.frame();
                format!("switch to the {:?} tab", h.app.tab)
            }
            _ => {
                let g = h.app.page.min(h.app.doc.pages.len() - 1);
                h.app.selection = h.app.doc.pages[g].shapes.iter().filter(|_| rng.chance(30)).map(|s| Sel::Shape(s.id)).collect();
                h.frame();
                "select some shapes".to_string()
            }
        };
        done.push(what);
        for _ in 0..3 {
            h.frame();
        }
        if let Some(bad) = crate::tests::random_edits::damage(&h.app) {
            let last: Vec<&String> = done.iter().rev().take(8).collect();
            return Err(format!("[{doc_name}, seed {seed}] after action {n}: {bad}. The last actions (newest first): {last:?}"));
        }
        // No window may be bigger than the screen.
        for (_, r) in open_windows(&h) {
            if r.width() > 1441.0 || r.height() > screen_h + 1.0 {
                let last: Vec<&String> = done.iter().rev().take(8).collect();
                return Err(format!("[{doc_name}, seed {seed}] after action {n}: a window is bigger than the screen ({:.0}x{:.0}). The last actions (newest first): {last:?}", r.width(), r.height()));
            }
        }
    }
    // (How much the random use changed the drawing is added up over all the runs, to check that they proved something.)
    RANDOM_USE_CHANGES.fetch_add(h.app.undo.len() + h.app.redo.len(), std::sync::atomic::Ordering::Relaxed);
    // Finally every window must be steady.
    let (first, second) = sizes_after_settling(&mut h);
    for (id, a) in &first {
        if let Some((_, b)) = second.iter().find(|w| w.0 == *id)
            && ((a.width() - b.width()).abs() > 1.0 || (a.height() - b.height()).abs() > 1.0)
        {
            for _ in 0..90 {
                h.frame();
            }
            let third = open_windows(&h);
            if let Some((_, c)) = third.iter().find(|w| w.0 == *id)
                && ((b.width() - c.width()).abs() > 1.0 || (b.height() - c.height()).abs() > 1.0)
            {
                return Err(format!("[{doc_name}, seed {seed}] at the end: a window kept changing size ({:.0}x{:.0} -> {:.0}x{:.0}). The last actions: {:?}", b.width(), b.height(), c.width(), c.height(), done.iter().rev().take(8).collect::<Vec<_>>()));
            }
        }
    }
    Ok(())
}

#[test]
fn using_the_program_at_random_on_a_real_drawing_never_breaks_it() {
    let mut problems = Vec::new();
    for seed in 1..=3u64 {
        if let Err(e) = use_the_program_at_random("example servers", &|a| a.doc = crate::servers::example_servers(), 800.0, 60, seed) {
            problems.push(e);
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(RANDOM_USE_CHANGES.load(std::sync::atomic::Ordering::Relaxed) >= 6, "the random use hardly changed anything, so the test proved little");
}

#[test]
#[ignore = "a longer hunt: cargo test use_the_program_long -- --ignored"]
fn use_the_program_long() {
    let mut problems = Vec::new();
    for seed in 1..=12u64 {
        for (name, doc, h) in [("example servers", 0u8, 800.0f32), ("example network", 1, 600.0), ("sample", 2, 900.0)] {
            let load = move |a: &mut App| match doc {
                0 => a.doc = crate::servers::example_servers(),
                1 => a.doc = crate::examples::example_network(),
                _ => {}
            };
            if let Err(e) = use_the_program_at_random(name, &load, h, 400, seed) {
                problems.push(e);
            }
        }
    }
    assert!(problems.is_empty(), "{} problem(s):\n{}", problems.len(), problems.join("\n"));
    assert!(RANDOM_USE_CHANGES.load(std::sync::atomic::Ordering::Relaxed) >= 100, "the random use hardly changed anything, so the test proved little");
}

/// Typing into the From Neighbors box made its "nothing recognized" message (one long line that could not wrap) stretch the window to 1,532 pixels, wider than
/// the screen (found by the window hunt after the window toolkit was updated to 0.38). The window must stay at its own width whatever is typed.
#[test]
fn from_neighbors_keeps_its_width_when_text_is_typed() {
    use eframe::egui::{Event, Key};
    let mut h = Harness::new();
    h.screen_h = 900.0;
    for _ in 0..3 {
        h.frame();
    }
    h.app.net.topo.open = true;
    for _ in 0..15 {
        h.frame();
    }
    let width = |h: &Harness| open_windows(h).into_iter().map(|(_, r)| r.width()).fold(0.0f32, f32::max);
    let opened = width(&h);
    assert!(opened > 100.0 && opened <= 561.0, "the window opened {opened} wide");
    let (_, r) = open_windows(&h)[0];
    h.click(pos2(r.center().x, r.min.y + 120.0));
    for word in ["a", "net", "10.0", "x y"] {
        h.events.push(Event::Text(word.into()));
        for _ in 0..4 {
            h.frame();
        }
        assert!(width(&h) <= 561.0, "typing {word:?} stretched the window to {}", width(&h));
    }
    h.key(Key::Enter, Modifiers::NONE);
    for _ in 0..6 {
        h.frame();
    }
    assert!(width(&h) <= 561.0, "Enter stretched the window to {}", width(&h));
}

/// Every language and spelling: the ribbon still fits its card and the window, and every window still settles to a size that fits the screen (a longer Swedish
/// or Danish word must not push a button off the ribbon). It switches the program's language for the run, so it is run by hand, by itself:
/// `cargo test every_language_fits_the_ribbon_and_the_windows -- --ignored`.
#[test]
#[ignore = "switches the language for the whole program: run by itself"]
fn every_language_fits_the_ribbon_and_the_windows() {
    let mut problems = Vec::new();
    for l in crate::locale::Locale::ALL {
        crate::locale::set_current(l);
        let mut h = Harness::new();
        for tab in [Tab::File, Tab::Home, Tab::Insert, Tab::Design, Tab::View, Tab::Review, Tab::Network, Tab::Servers, Tab::Data] {
            h.app.tab = tab;
            for _ in 0..3 {
                h.frame();
            }
            // English fits the ordinary 1440-point window without scrolling. Swedish and Danish words are longer, so on the two fullest tabs (File and
            // Network) the ribbon may scroll sideways a little on that window (it has always been able to); more than 150 points would be a problem.
            // No ribbon label may have a word broken across two rows (a stray letter on the next row).
            for w in &h.broken_words {
                problems.push(format!("[{}] {tab:?}: a word is broken across rows: {w}", l.code()));
            }
            let allowed = if l.code().starts_with("en") { 1.0 } else { 150.0 };
            if h.app.ribbon_content_w > h.app.ribbon_room_w + allowed {
                problems.push(format!("[{}] {tab:?} needs {:.0} points and the ribbon has {:.0}", l.code(), h.app.ribbon_content_w, h.app.ribbon_room_w));
            }
            if h.app.ribbon_content_h > 111.0 {
                problems.push(format!("[{}] {tab:?} is {:.0} points tall, the card holds 111", l.code(), h.app.ribbon_content_h));
            }
        }
        problems.extend(watch_every_window(&format!("sample in {}", l.code()), &|_| {}, 900.0));
    }
    crate::locale::set_current(crate::locale::Locale::default());
    assert!(problems.is_empty(), "{} problem(s):\n{}", problems.len(), problems.join("\n"));
}

