// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Tests of the chart wizards.

use super::*;

fn table(rows: &[&[&str]]) -> Vec<Vec<String>> {
    rows.iter().map(|r| r.iter().map(|c| c.to_string()).collect()).collect()
}

#[test]
fn the_critical_path_is_the_longest_chain_and_loops_are_ignored() {
    // 0 (3 days) -> 1 (2) -> 3 (4); 0 -> 2 (10) -> 3: the way through task 2 is longest.
    let after = vec![vec![], vec![0], vec![0], vec![1, 2]];
    assert_eq!(critical_path(&[3, 2, 10, 4], &after), (vec![0, 2, 3], 17));
    // No dependencies: the single longest task.
    assert_eq!(critical_path(&[3, 9, 4], &[vec![], vec![], vec![]]), (vec![1], 9));
    // A loop (0 waits for 1, 1 waits for 0) does not hang or panic.
    let (chain, len) = critical_path(&[2, 3], &[vec![1], vec![0]]);
    assert!(!chain.is_empty() && len >= 3);
    // A nonsense reference is skipped.
    assert_eq!(critical_path(&[2], &[vec![7]]).0, vec![0]);
    assert_eq!(critical_path(&[], &[]), (Vec::new(), 0));
}

#[test]
fn a_gantt_with_dependencies_draws_arrows_and_marks_the_critical_path_red() {
    let rows = table(&[
        &["Design", "2026-03-01", "2026-03-05", "Design"],
        &["Build", "2026-03-06", "2026-03-20", "Design"],
        &["Docs", "2026-03-06", "2026-03-08", "design"],
        &["Ship", "2026-03-21", "2026-03-22", "Build; Docs"],
        &["Party", "2026-03-23", "2026-03-23", "Nobody"],
    ]);
    let mut doc = Document::blank();
    let page = gantt_with(&mut doc, &rows, [Some(0), Some(1), Some(2), None, None, None], Some(3), "plan").unwrap();
    assert_eq!(page.connectors.len(), 4, "Design>Build, Design>Docs, Build>Ship, Docs>Ship; a name that matches nothing is skipped");
    let red = |c: &Connector| c.style.line == Color32::from_rgb(0xD9, 0x3B, 0x3B);
    assert_eq!(page.connectors.iter().filter(|c| red(c)).count(), 2, "Design>Build>Ship is the longest chain");
    let critical: Vec<&str> = page.shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Critical path")).map(|s| s.data[0].value.as_str()).collect();
    assert_eq!(critical, ["Design", "Build", "Ship"]);
    // Each arrow runs from the right side of the earlier bar to the left side of the later one.
    for c in &page.connectors {
        let (End::Point { shape: a, idx: 1 }, End::Point { shape: b, idx: 3 }) = (c.from, c.to) else { panic!("{c:?}") };
        let (a, b) = (page.shapes.iter().find(|s| s.id == a).unwrap(), page.shapes.iter().find(|s| s.id == b).unwrap());
        assert!(a.bounds().max.x <= b.bounds().min.x + 1.0, "the earlier task ends before the later one starts");
    }
    assert!(page.shapes.iter().any(|s| s.text.contains("critical path (red) is 3 tasks and 22 days")), "{:?}", page.shapes.iter().map(|s| &s.text).filter(|t| t.contains("Generated")).collect::<Vec<_>>());
    // Without the column nothing changes.
    let plain = gantt_with(&mut doc, &rows, [Some(0), Some(1), Some(2), None, None, None], None, "plan").unwrap();
    assert!(plain.connectors.is_empty());
}

#[test]
fn a_timeline_puts_events_in_date_order_with_room_for_every_label() {
    let rows = table(&[
        &["Kick-off", "2026-03-01", "All hands", "Project"],
        &["Beta", "2026-06-15", "", "Release"],
        &["Design done", "2026-03-20", "", "Project"],
        &["No date", "soon", "", ""],
        &["Launch", "2026-09-01", "Press day", "Release"],
        &["Same week", "2026-03-02", "", "Project"],
        &["Same week too", "2026-03-02", "", "Project"],
    ]);
    let mut doc = Document::blank();
    let page = timeline(&mut doc, &rows, [Some(0), Some(1), Some(2), Some(3), None, None], "plan").unwrap();
    let labels: Vec<&Shape> = page.shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Event")).collect();
    assert_eq!(labels.len(), 6, "the row without a date is left out");
    let order: Vec<&str> = labels.iter().map(|s| s.data[0].value.as_str()).collect();
    assert_eq!(&order[..2], ["Kick-off", "Same week"], "earliest first: {order:?}");
    assert_eq!(*order.last().unwrap(), "Launch");
    // Dates are in proportion: the beta is about 3/4 of the way... between kick-off and launch.
    let x = |name: &str| labels.iter().find(|s| s.data[0].value == name).unwrap().center.x;
    let share = (x("Beta") - x("Kick-off")) / (x("Launch") - x("Kick-off"));
    assert!((share - 106.0 / 184.0).abs() < 0.01, "{share}");
    // No two labels overlap.
    for (i, a) in labels.iter().enumerate() {
        for b in &labels[i + 1..] {
            assert!(!a.bounds().intersects(b.bounds()), "{} overlaps {}", a.data[0].value, b.data[0].value);
        }
    }
    // Events of one group share a color; an unusable table is explained.
    let fill = |name: &str| labels.iter().find(|s| s.data[0].value == name).unwrap().style.fill;
    assert_eq!(fill("Kick-off"), fill("Design done"));
    assert_ne!(fill("Kick-off"), fill("Beta"));
    assert!(timeline(&mut doc, &table(&[&["a", "never"]]), [Some(0), Some(1), None, None, None, None], "x").is_err());
    assert!(timeline(&mut doc, &rows, [None; 6], "x").is_err());
    // Events all on one day are spread out instead of piled up.
    let same = table(&[&["a", "2026-01-01"], &["b", "2026-01-01"], &["c", "2026-01-01"]]);
    let p = timeline(&mut doc, &same, [Some(0), Some(1), None, None, None, None], "x").unwrap();
    let xs: Vec<f32> = p.shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Event")).map(|s| s.center.x).collect();
    assert!(xs[0] < xs[1] && xs[1] < xs[2]);
}

#[test]
fn today_is_one_date_everywhere() {
    let (y, m, d) = today_ymd();
    assert!((2026..2200).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d));
    assert_eq!(crate::findlayers::today(), format!("{y:04}-{m:02}-{d:02}"), "the header date and the calendar agree");
    assert_eq!(days_from_civil(y, m, d), today());
    assert!(unix_secs() > 1_700_000_000);
}

#[test]
fn today_is_the_date_on_this_macs_own_clock_not_the_date_in_london() {
    // 2026-12-16 00:00:00 UTC is 6 pm on the 15th in Chicago (UTC-6) and already the 16th in Berlin (UTC+1) and Tokyo (UTC+9).
    let midnight_utc = days_from_civil(2026, 12, 16) * 86_400;
    assert_eq!(civil_from_days(day_at(midnight_utc, 0)), (2026, 12, 16));
    assert_eq!(civil_from_days(day_at(midnight_utc, -6 * 3600)), (2026, 12, 15), "Chicago");
    assert_eq!(civil_from_days(day_at(midnight_utc, 9 * 3600)), (2026, 12, 16), "Tokyo");
    assert_eq!(civil_from_days(day_at(midnight_utc - 1, 9 * 3600)), (2026, 12, 16), "Tokyo is already into the 16th an hour before");
    assert_eq!(civil_from_days(day_at(midnight_utc - 1, 0)), (2026, 12, 15));
    // The offset this Mac reports is a real one, and today() is built from it.
    let now = unix_secs();
    let off = local_offset_secs(now);
    assert!(off.abs() <= 14 * 3600 && off % 900 == 0, "{off}");
    assert!((today() - day_at(now, off)).abs() <= 1, "today() is the local day (one off only if midnight passed while testing)");
}

#[test]
fn dates_in_many_spellings_and_back() {
    let d = |y, m, dd| days_from_civil(y, m, dd);
    assert_eq!(parse_date("2026-11-09"), Some(d(2026, 11, 9)));
    assert_eq!(parse_date("9/11/2026"), Some(d(2026, 11, 9)), "day first");
    assert_eq!(parse_date("11/13/2026"), Some(d(2026, 11, 13)), "13 can't be a month");
    assert_eq!(parse_date("13.11.2026"), Some(d(2026, 11, 13)));
    assert_eq!(parse_date("9 Nov 2026"), Some(d(2026, 11, 9)));
    assert_eq!(parse_date("November 9, 2026"), Some(d(2026, 11, 9)));
    assert_eq!(parse_date("2026-11-09 08:30"), Some(d(2026, 11, 9)));
    assert_eq!(parse_date("46335"), Some(d(2026, 11, 9)), "an Excel date number");
    for bad in ["", "soon", "2026-13-01", "2026-02-30", "31/04/2026", "1899-01-01"] {
        assert_eq!(parse_date(bad), None, "{bad}");
    }
    assert_eq!(civil_from_days(d(2024, 2, 29)), (2024, 2, 29));
    assert_eq!(days_from_civil(1970, 1, 1), 0);
    assert_eq!(parse_date("2024-02-29"), Some(d(2024, 2, 29)), "a leap day");
}

#[test]
fn an_org_chart_is_a_tree_of_people_with_titles_and_department_colors() {
    let rows = table(&[
        &["Ann", "", "CEO", "Exec"],
        &["Bob", "Ann", "CTO", "Tech"],
        &["Cy", "Ann", "CFO", "Money"],
        &["Di", "Bob", "Engineer", "Tech"],
        &["Ed", "bob", "Engineer", "Tech"],
        &["Flo", "Nobody", "Contractor", ""],
        &["", "", "", ""],
    ]);
    let mut doc = Document::blank();
    let page = org_chart(&mut doc, &rows, [Some(0), Some(1), Some(2), Some(3), None, None], "staff").unwrap();
    let by = |n: &str| page.shapes.iter().find(|s| s.text.starts_with(&format!("{n}\n")) || s.text == n).unwrap();
    assert_eq!(page.generated.as_ref().map(|g| g.kind.as_str()), Some("org"));
    assert_eq!(page.connectors.len(), 4, "Ann>Bob, Ann>Cy, Bob>Di, Bob>Ed; Flo's boss isn't known");
    assert!(by("Ann").center.y < by("Bob").center.y && by("Bob").center.y < by("Di").center.y);
    assert!((by("Bob").center.y - by("Cy").center.y).abs() < 0.1);
    assert!(by("Di").center.x < by("Ed").center.x);
    assert!(((by("Bob").center.x + by("Cy").center.x) / 2.0 - by("Ann").center.x).abs() < 0.1, "a boss sits over their team");
    assert_eq!(by("Bob").style.fill, by("Di").style.fill, "same department, same color");
    assert_ne!(by("Bob").style.fill, by("Cy").style.fill);
    assert!(by("Bob").text.contains("CTO") && by("Bob").data.iter().any(|d| d.label == "Department" && d.value == "Tech"));
    assert!(page.shapes.iter().any(|s| s.text.contains("1 person(s) name a boss who isn't in the table")), "said so on the page");
    // With an id column, the boss column holds ids.
    let rows = table(&[&["Ann", "", "1"], &["Bob", "1", "2"], &["Cy", "2", "3"]]);
    let p = org_chart(&mut doc, &rows, [Some(0), Some(1), None, None, Some(2), None], "ids").unwrap();
    assert_eq!(p.connectors.len(), 2);
    // Missing choices and empty tables are explained.
    assert!(org_chart(&mut doc, &rows, [None; 6], "x").err().is_some_and(|e| e.contains("name")));
    assert!(org_chart(&mut doc, &rows, [Some(0), None, None, None, None, None], "x").err().is_some_and(|e| e.contains("boss")));
    assert!(org_chart(&mut doc, &[], [Some(0), Some(1), None, None, None, None], "x").is_err());
    // A person who is their own boss, or a loop of bosses, doesn't hang it.
    let rows = table(&[&["A", "B"], &["B", "A"], &["C", "C"]]);
    assert!(org_chart(&mut doc, &rows, [Some(0), Some(1), None, None, None, None], "loop").is_ok());
}

#[test]
fn a_gantt_chart_puts_tasks_on_a_month_scale_with_milestones_and_progress() {
    let rows = table(&[
        &["Design", "2026-11-02", "2026-11-13", "", "Ann", "50"],
        &["Build", "2026-11-16", "", "20", "Bob", "0%"],
        &["Launch", "2026-12-10", "2026-12-10", "", "Ann", ""],
        &["Broken", "someday", "2026-12-12", "", "", ""],
    ]);
    let mut doc = Document::blank();
    let page = gantt(&mut doc, &rows, [Some(0), Some(1), Some(2), Some(3), Some(4), Some(5)], "plan").unwrap();
    assert_eq!(page.generated.as_ref().map(|g| g.kind.as_str()), Some("gantt"));
    let label = |n: &str| page.shapes.iter().find(|s| s.kind == ShapeKind::Text && s.text == n).unwrap();
    assert!(label("Design").center.y < label("Build").center.y && label("Build").center.y < label("Launch").center.y);
    assert!(page.shapes.iter().all(|s| s.text != "Broken"), "the row with no usable date is left out");
    assert!(page.shapes.iter().any(|s| s.text.contains("1 row(s) without a usable date")));
    let bars: Vec<&Shape> = page.shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Task")).collect();
    assert_eq!(bars.len(), 3);
    let bar = |n: &str| *bars.iter().find(|s| s.data.iter().any(|d| d.label == "Task" && d.value == n)).unwrap();
    // Widths follow the days: Design is 12 days, Build 20 days.
    assert!(bar("Build").size.x > bar("Design").size.x * 1.5 && bar("Build").center.x > bar("Design").center.x);
    assert_eq!(bar("Launch").kind, ShapeKind::Diamond, "a task of one day is a milestone");
    assert_eq!(bar("Design").style.fill, bar("Launch").style.fill, "same owner, same color");
    assert!(page.shapes.iter().any(|s| s.text == "Nov 2026") && page.shapes.iter().any(|s| s.text == "Dec 2026"), "month headings");
    // 50% done draws a darker half over the Design bar.
    assert!(page.shapes.iter().any(|s| s.style.fill == Color32::from_rgba_unmultiplied(0, 0, 0, 90) && (s.size.x - bar("Design").size.x / 2.0).abs() < 1.0));
    // Missing choices are explained.
    assert!(gantt(&mut doc, &rows, [Some(0), None, None, None, None, None], "x").err().is_some_and(|e| e.contains("start")));
    assert!(gantt(&mut doc, &rows, [Some(0), Some(1), None, None, None, None], "x").err().is_some_and(|e| e.contains("end date")));
    assert!(gantt(&mut doc, &table(&[&["T", "never", "never"]]), [Some(0), Some(1), Some(2), None, None, None], "x").is_err());
}

#[test]
fn the_window_loads_a_file_guesses_columns_and_builds_a_replaceable_page() {
    let dir = std::env::temp_dir();
    let path = dir.join("ds_staff.csv");
    std::fs::write(&path, "Employee,Manager,Job Title,Department\nAnn,,CEO,Exec\nBob,Ann,CTO,Tech\n").unwrap();
    let mut h = crate::tests::ui::Harness::new();
    h.app.doc = Document::blank();
    h.app.page = 0;
    h.app.open_wizard(Kind::Org);
    h.app.wizard_load(path.clone(), "");
    assert_eq!(h.app.wizard.cols[..4], [Some(0), Some(1), Some(2), Some(3)], "guessed from the headers");
    h.frame();
    h.app.run_wizard();
    assert_eq!(h.app.doc.pages.len(), 2, "{}", h.app.wizard.message);
    assert!(h.app.wizard.open.is_none());
    // Again: replaced, not added.
    h.app.open_wizard(Kind::Org);
    h.app.wizard_load(path, "");
    h.app.run_wizard();
    assert_eq!(h.app.doc.pages.len(), 2);
    // Gantt from a database file made by the fixture helper: unreadable columns give a message, not a page.
    h.app.open_wizard(Kind::Gantt);
    h.app.wizard.rows = table(&[&["x"]]);
    h.app.wizard.cols = [Some(0), None, None, None, None, None];
    h.app.run_wizard();
    assert_eq!(h.app.doc.pages.len(), 2);
    assert!(!h.app.wizard.message.is_empty());
}

#[test]
fn an_active_directory_export_becomes_a_tree_of_the_domain_ous_and_what_sits_in_them() {
    let rows: Vec<Vec<String>> = [
        ("OU=Sales,DC=corp,DC=local", "organizationalUnit", "Sales"),
        ("CN=Smith\\, Ann,OU=Sales,DC=corp,DC=local", "user", "Ann Smith"),
        ("CN=Sales Team,OU=Sales,DC=corp,DC=local", "group", ""),
        ("CN=PC-0042,OU=Workstations,OU=Sales,DC=corp,DC=local", "computer", ""),
        ("CN=Admin,CN=Users,DC=corp,DC=local", "user", ""),
    ]
    .iter()
    .map(|(a, b, c)| vec![a.to_string(), b.to_string(), c.to_string()])
    .collect();
    let mut doc = Document::blank();
    let page = directory_chart(&mut doc, &rows, [Some(0), Some(1), Some(2), None, None, None], "ad").unwrap();
    let find = |t: &str| page.shapes.iter().find(|s| s.text.starts_with(t)).unwrap_or_else(|| panic!("no {t}: {:?}", page.shapes.iter().map(|s| &s.text).collect::<Vec<_>>()));
    // The domain (not in the export) and the OU between the computer and Sales are added.
    let domain = find("corp.local");
    let sales = find("Sales\nOU");
    let ws = find("Workstations");
    let ann = find("Ann Smith");
    let parent_of = |child: u64| page.connectors.iter().find(|c| c.to.glued_shape() == Some(child)).and_then(|c| c.from.glued_shape());
    assert_eq!(parent_of(sales.id), Some(domain.id));
    assert_eq!(parent_of(ann.id), Some(sales.id), "a user sits under its OU (and the escaped comma stays in the name)");
    assert_eq!(parent_of(ws.id), Some(sales.id));
    assert_eq!(parent_of(find("PC-0042").id), Some(ws.id));
    assert_eq!(parent_of(find("Users").id), Some(domain.id), "a container the export left out is added under the domain");
    assert_eq!(page.generated.as_ref().map(|g| g.kind.as_str()), Some("directory"));
    assert!(page.shapes.last().unwrap().text.contains("OUs") && page.name == "Directory (ad)");
    // The same type has the same color, a different type another.
    assert_eq!(find("Ann Smith").style.fill, find("Admin").style.fill);
    assert_ne!(find("Ann Smith").style.fill, find("PC-0042").style.fill);
    // No column chosen, an empty table, odd distinguished names: messages or pages, never a panic.
    assert!(directory_chart(&mut doc, &rows, [None; 6], "ad").is_err());
    assert!(directory_chart(&mut doc, &[], [Some(0), None, None, None, None, None], "ad").is_err());
    let odd: Vec<Vec<String>> = ["=", ",,,", "CN=", "\\", "OU=a\\", "x"].iter().map(|s| vec![s.to_string()]).collect();
    let _ = directory_chart(&mut doc, &odd, [Some(0), None, None, None, None, None], "odd");
}

#[test]
fn the_directory_wizard_loads_a_file_and_builds_the_page() {
    let dir = std::env::temp_dir().join("ds_ad_wizard");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("ad.csv");
    std::fs::write(&file, "DistinguishedName,ObjectClass,Name\n\"OU=Sales,DC=corp,DC=local\",organizationalUnit,Sales\n\"CN=Ann,OU=Sales,DC=corp,DC=local\",user,Ann\n").unwrap();
    let mut h = crate::tests::ui::Harness::new();
    h.app.open_wizard(Kind::Directory);
    h.app.wizard_load(file, "");
    assert_eq!(h.app.wizard.cols[0], Some(0), "the distinguished name column is found");
    for _ in 0..2 {
        h.frame();
    }
    let before = h.app.doc.pages.len();
    h.app.run_wizard();
    assert_eq!(h.app.doc.pages.len(), before + 1, "{}", h.app.wizard.message);
    assert!(h.app.cur().name.starts_with("Directory ("));
}

/// Find a bar of a generated Gantt chart by its task name.
fn bar(page: &Page, task: &str) -> Shape {
    page.shapes.iter().find(|s| s.data.iter().any(|d| d.label == "Task" && d.value == task)).cloned().unwrap()
}

fn dates(page: &Page, task: &str) -> (String, String) {
    let b = bar(page, task);
    let get = |l: &str| b.data.iter().find(|d| d.label == l).map(|d| d.value.clone()).unwrap();
    (get("Start"), get("End"))
}

#[test]
fn dragging_a_gantt_bar_changes_its_dates_and_pushes_back_only_the_tasks_that_wait_for_it() {
    let rows = table(&[
        &["Design", "2026-03-01", "2026-03-05", "", "", "50", ""],
        &["Build", "2026-03-08", "2026-03-20", "", "", "", "Design"],
        &["Docs", "2026-03-06", "2026-03-08", "", "", "", "Design"],
        &["Ship", "2026-03-21", "2026-03-22", "", "", "", "Build"],
        &["Party", "2026-03-23", "2026-03-23", "", "", "", ""],
    ]);
    let mut doc = Document::blank();
    let mut page = gantt_with(&mut doc, &rows, [Some(0), Some(1), Some(2), None, None, Some(5)], Some(6), "plan").unwrap();
    let scale = page.generated.as_ref().unwrap().gantt.clone().expect("the page keeps its scale");
    let day_w = scale.ppd;
    let (design, party) = (bar(&page, "Design"), bar(&page, "Party"));
    let progress_before = page.shapes.iter().find(|s| s.style.fill == Color32::from_rgba_unmultiplied(0, 0, 0, 90)).unwrap().center.x;
    let row_y = design.center.y;
    // Drag Design three days later and (carelessly) a row lower; a pixel or two off the day grid.
    let id = design.id;
    page.shape_mut(id).unwrap().center += vec2(3.0 * day_w + 0.4 * day_w, 30.0);
    let said = reschedule(&mut page, &[id], &mut || doc.alloc_id()).expect("a Gantt chart page");
    assert_eq!(dates(&page, "Design"), ("2026-03-04".into(), "2026-03-08".into()), "snapped to whole days, same length");
    assert_eq!(bar(&page, "Design").center.y, row_y, "the bar stays in its row");
    assert!((page.shapes.iter().find(|s| s.style.fill == Color32::from_rgba_unmultiplied(0, 0, 0, 90)).unwrap().center.x - progress_before - 3.0 * day_w).abs() < 0.5, "the progress shade moves with the bar");
    // Build started 3 days after Design ended: now Design ends on 8 March, so Build has to start after it; it had 2 days of room (6 and 7 March), so it moves by 1 day.
    assert_eq!(dates(&page, "Build"), ("2026-03-09".into(), "2026-03-21".into()));
    // Ship waits for Build, which moved: it is pushed too, by the same amount.
    assert_eq!(dates(&page, "Ship"), ("2026-03-22".into(), "2026-03-23".into()));
    // Docs waits for Design, but it started (6 March) before Design even ended: it keeps that relation and moves 3 days.
    assert_eq!(dates(&page, "Docs"), ("2026-03-09".into(), "2026-03-11".into()));
    // Party waits for nothing: untouched.
    assert_eq!(dates(&page, "Party"), dates(&gantt_with(&mut Document::blank(), &rows, [Some(0), Some(1), Some(2), None, None, Some(5)], Some(6), "plan").unwrap(), "Party"));
    assert_eq!(bar(&page, "Party").center, party.center);
    assert!(said.contains("Design") && said.contains("pushed back"), "{said}");
    // Moving a task earlier leaves the others where they are.
    let id = bar(&page, "Ship").id;
    page.shape_mut(id).unwrap().center.x -= 5.0 * day_w;
    reschedule(&mut page, &[id], &mut || doc.alloc_id()).unwrap();
    assert_eq!(dates(&page, "Ship"), ("2026-03-17".into(), "2026-03-18".into()));
    assert_eq!(dates(&page, "Build"), ("2026-03-09".into(), "2026-03-21".into()));
    // Dropped far off the chart it stops a year past the end, and the chart grows to hold it (months, stripes and page); a page that is not a Gantt chart is left alone.
    let (width_before, days_before) = (page.custom_size.unwrap().x, page.generated.as_ref().unwrap().gantt.as_ref().unwrap().days);
    let headings_before = page.shapes.iter().filter(|s| s.size.y == 22.0 && s.lock.pos).count();
    let id = bar(&page, "Party").id;
    page.shape_mut(id).unwrap().center.x += 50_000.0;
    reschedule(&mut page, &[id], &mut || doc.alloc_id()).unwrap();
    let (s, e) = dates(&page, "Party");
    assert!(s == e && s.starts_with("2027-"), "still a one-day milestone, a year or less past the end: {s} {e}");
    assert!(page.custom_size.unwrap().x > width_before && page.generated.as_ref().unwrap().gantt.as_ref().unwrap().days > days_before, "the chart grew");
    assert!(page.shapes.iter().filter(|s| s.size.y == 22.0 && s.lock.pos).count() > headings_before, "with more months across the top");
    assert!(page.shapes.iter().all(|s| s.bounds().max.x <= page.custom_size.unwrap().x), "everything is still on the page");
    page.generated = None;
    assert!(reschedule(&mut page, &[id], &mut || doc.alloc_id()).is_none());
}

#[test]
fn the_gantt_scale_is_saved_with_the_drawing() {
    let rows = table(&[&["A", "2026-03-01", "2026-03-05"], &["B", "2026-03-06", "2026-03-09"]]);
    let mut doc = Document::blank();
    let page = gantt_with(&mut doc, &rows, [Some(0), Some(1), Some(2), None, None, None], None, "plan").unwrap();
    doc.pages.push(page);
    let json = serde_json::to_string(&doc).unwrap();
    let back: Document = serde_json::from_str(&json).unwrap();
    assert_eq!(back.pages.last().unwrap().generated, doc.pages.last().unwrap().generated);
    assert!(back.pages.last().unwrap().generated.as_ref().unwrap().gantt.is_some());
}
