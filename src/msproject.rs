// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Microsoft Project files saved as XML (File > Save As > XML Format in Project, "MSPDI") as a table for the Gantt chart wizard: one row per task with its
//! name, start, finish, owner (the resources assigned to it), percent complete and the tasks it waits for. The binary .mpp format is closed and is not read:
//! in Project choose Save As > XML Format and give that file to the wizard.
//!
//! Summary tasks (the grouping rows) and the project's own first row are left out; a milestone is a task that starts and finishes on the same day.

use std::collections::HashMap;

/// The wizard's column names, in order.
pub const HEADERS: [&str; 7] = ["Task", "Start", "End", "Owner", "Percent complete", "Depends on", "Milestone"];

/// Most tasks read from one file.
pub const MAX_TASKS: usize = 5000;
/// Most XML nodes accepted (a hostile file cannot make the reader build an enormous tree).
const MAX_NODES: u32 = 1_000_000;

/// Does this text look like a Project XML file?
pub fn looks_like_mspdi(text: &str) -> bool {
    let head: String = text.chars().take(2000).collect();
    head.contains("schemas.microsoft.com/project")
}

fn child_text<'a>(n: roxmltree::Node<'a, '_>, name: &str) -> &'a str {
    n.children().find(|c| c.tag_name().name() == name).and_then(|c| c.text()).unwrap_or("").trim()
}

/// "2026-01-05T08:00:00" as "2026-01-05".
fn date_of(s: &str) -> String {
    s.split('T').next().unwrap_or("").to_string()
}

/// The headers and rows of the tasks in a Project XML text.
pub fn read_text(text: &str) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
    if !looks_like_mspdi(text) {
        return Err("this XML file is not a Microsoft Project export (in Project use Save As > XML Format)".into());
    }
    let opt = roxmltree::ParsingOptions { allow_dtd: false, nodes_limit: MAX_NODES, ..Default::default() };
    let doc = roxmltree::Document::parse_with_options(text, opt).map_err(|e| format!("this isn't a readable Project XML file: {e}"))?;
    // Resource names by number, and who is assigned to which task.
    let mut resources: HashMap<String, String> = HashMap::new();
    for r in doc.descendants().filter(|n| n.tag_name().name() == "Resource") {
        let (uid, name) = (child_text(r, "UID"), child_text(r, "Name"));
        if !uid.is_empty() && !name.is_empty() {
            resources.insert(uid.to_string(), name.to_string());
        }
    }
    let mut owners: HashMap<String, Vec<String>> = HashMap::new();
    for a in doc.descendants().filter(|n| n.tag_name().name() == "Assignment") {
        if let Some(name) = resources.get(child_text(a, "ResourceUID")) {
            let list = owners.entry(child_text(a, "TaskUID").to_string()).or_default();
            if !list.contains(name) {
                list.push(name.clone());
            }
        }
    }
    // Every task's name by number first, so a dependency can name the task it waits for.
    let tasks: Vec<roxmltree::Node> = doc.descendants().filter(|n| n.tag_name().name() == "Task" && n.parent().is_some_and(|p| p.tag_name().name() == "Tasks")).collect();
    let names: HashMap<String, String> = tasks.iter().map(|t| (child_text(*t, "UID").to_string(), child_text(*t, "Name").to_string())).collect();
    let mut rows: Vec<Vec<String>> = Vec::new();
    for t in tasks {
        let uid = child_text(t, "UID");
        let name = child_text(t, "Name");
        if uid == "0" || name.is_empty() || child_text(t, "Summary") == "1" {
            continue;
        }
        let (start, end) = (date_of(child_text(t, "Start")), date_of(child_text(t, "Finish")));
        if start.is_empty() {
            continue;
        }
        let waits: Vec<String> = t
            .children()
            .filter(|c| c.tag_name().name() == "PredecessorLink")
            .filter_map(|c| names.get(child_text(c, "PredecessorUID")).cloned())
            .filter(|n| !n.is_empty())
            .collect();
        let milestone = child_text(t, "Milestone") == "1" || start == end;
        rows.push(vec![
            name.to_string(),
            start,
            end,
            owners.get(uid).map(|o| o.join(", ")).unwrap_or_default(),
            child_text(t, "PercentComplete").to_string(),
            waits.join("; "),
            if milestone { "yes".into() } else { String::new() },
        ]);
        if rows.len() >= MAX_TASKS {
            break;
        }
    }
    if rows.is_empty() {
        return Err("this Project file has no tasks with dates".into());
    }
    Ok((HEADERS.iter().map(|h| h.to_string()).collect(), rows))
}

/// The tasks of a Project XML file.
pub fn read(path: &std::path::Path) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    read_text(&String::from_utf8_lossy(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>Network refresh</Name>
  <Resources>
    <Resource><UID>0</UID><Name></Name></Resource>
    <Resource><UID>1</UID><Name>Ann</Name></Resource>
    <Resource><UID>2</UID><Name>Raj</Name></Resource>
  </Resources>
  <Tasks>
    <Task><UID>0</UID><ID>0</ID><Name>Network refresh</Name><Summary>1</Summary><Start>2026-01-05T08:00:00</Start><Finish>2026-02-27T17:00:00</Finish></Task>
    <Task><UID>1</UID><ID>1</ID><Name>Survey</Name><Start>2026-01-05T08:00:00</Start><Finish>2026-01-16T17:00:00</Finish><PercentComplete>100</PercentComplete></Task>
    <Task><UID>2</UID><ID>2</ID><Name>Install switches</Name><Start>2026-01-19T08:00:00</Start><Finish>2026-02-13T17:00:00</Finish><PercentComplete>40</PercentComplete>
      <PredecessorLink><PredecessorUID>1</PredecessorUID><Type>1</Type></PredecessorLink></Task>
    <Task><UID>3</UID><ID>3</ID><Name>Go live</Name><Milestone>1</Milestone><Start>2026-02-16T08:00:00</Start><Finish>2026-02-16T08:00:00</Finish>
      <PredecessorLink><PredecessorUID>2</PredecessorUID></PredecessorLink><PredecessorLink><PredecessorUID>1</PredecessorUID></PredecessorLink></Task>
  </Tasks>
  <Assignments>
    <Assignment><TaskUID>1</TaskUID><ResourceUID>1</ResourceUID></Assignment>
    <Assignment><TaskUID>2</TaskUID><ResourceUID>1</ResourceUID></Assignment>
    <Assignment><TaskUID>2</TaskUID><ResourceUID>2</ResourceUID></Assignment>
  </Assignments>
</Project>"#;

    #[test]
    fn tasks_come_out_with_dates_owners_progress_dependencies_and_milestones() {
        let (h, rows) = read_text(SAMPLE).unwrap();
        assert_eq!(h, HEADERS.map(String::from));
        assert_eq!(rows.len(), 3, "the summary row is left out: {rows:?}");
        assert_eq!(rows[0], ["Survey", "2026-01-05", "2026-01-16", "Ann", "100", "", ""]);
        assert_eq!(rows[1][3], "Ann, Raj");
        assert_eq!(rows[1][5], "Survey");
        assert_eq!(rows[2][5], "Install switches; Survey");
        assert_eq!(rows[2][6], "yes", "a milestone");
    }

    #[test]
    fn the_gantt_wizard_builds_a_chart_from_a_project_file_and_other_files_are_refused() {
        let (h, rows) = read_text(SAMPLE).unwrap();
        let col = |name: &str| h.iter().position(|x| x == name);
        let mut doc = crate::model::Document::blank();
        let page = crate::wizards::gantt_with(&mut doc, &rows, [col("Task"), col("Start"), col("End"), None, col("Owner"), col("Percent complete")], col("Depends on"), "Network refresh").unwrap();
        assert!(page.shapes.len() >= 3, "{} shapes", page.shapes.len());
        assert!(page.connectors.len() >= 2, "dependencies are arrows: {}", page.connectors.len());
        assert!(read_text("<other/>").unwrap_err().contains("not a Microsoft Project"));
        assert!(read_text("<Project xmlns=\"http://schemas.microsoft.com/project\"><Tasks/></Project>").unwrap_err().contains("no tasks"));
        assert!(read_text("<Project xmlns=\"http://schemas.microsoft.com/project\"><Tasks>").is_err());
        // A file with a DTD (an entity bomb) is refused rather than expanded.
        let bomb = "<?xml version=\"1.0\"?><!DOCTYPE p [<!ENTITY a \"aaaaaaaaaa\"><!ENTITY b \"&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;\">]><Project xmlns=\"http://schemas.microsoft.com/project\"><Tasks><Task><UID>1</UID><Name>&b;</Name></Task></Tasks></Project>";
        assert!(read_text(bomb).is_err());
    }
}
