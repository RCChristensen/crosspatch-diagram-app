// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Diagrams from files you already have: a docker-compose file, Kubernetes YAML, Terraform, an Ansible inventory, or a JSON or YAML tree (drawn as an org
//! chart). Each reader turns the file into boxes and lines (a graph); one layout draws any graph, left to right by how far along each box is (top to bottom
//! for a tree). Nothing in the file is run: it is only read, and only the names, kinds and links that make the picture are taken from it.
//!
//! The YAML reader is a small one for the plain block and flow forms these files use (maps, lists, quoted and plain text, comments, block text, several
//! documents in one file); anchors, tags and the rarer forms are not read.

use crate::app::*;
use crate::model::*;
use eframe::egui::{pos2, vec2};
use std::collections::{BTreeMap, HashMap, HashSet};

const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_NODES: usize = 400;
const MAX_DEPTH: usize = 40;

// ---------------------------------------------------------------- YAML

#[derive(Clone, Debug, PartialEq)]
pub enum Y {
    Map(Vec<(String, Y)>),
    List(Vec<Y>),
    Str(String),
}

impl Y {
    pub fn get(&self, key: &str) -> Option<&Y> {
        match self {
            Y::Map(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn str(&self) -> Option<&str> {
        match self {
            Y::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn list(&self) -> &[Y] {
        match self {
            Y::List(l) => l,
            _ => &[],
        }
    }

    pub fn entries(&self) -> &[(String, Y)] {
        match self {
            Y::Map(m) => m,
            _ => &[],
        }
    }

    fn path(&self, keys: &[&str]) -> Option<&Y> {
        keys.iter().try_fold(self, |y, k| y.get(k))
    }
}

fn unquote(s: &str) -> String {
    let t = s.trim();
    for q in ['"', '\''] {
        if t.len() >= 2 && t.starts_with(q) && t.ends_with(q) {
            return t[1..t.len() - 1].to_string();
        }
    }
    t.to_string()
}

/// A line without its comment (a # after a space or at the start, outside quotes).
fn strip_comment(line: &str) -> &str {
    let mut quote: Option<char> = None;
    let mut prev = ' ';
    for (i, c) in line.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == '#' && prev.is_whitespace() => return &line[..i],
            None => {}
        }
        prev = c;
    }
    line
}

/// Where `key: value` splits (at the first colon that is followed by a space or the end), unless the text is quoted.
fn split_key(content: &str) -> Option<(String, String)> {
    let t = content.trim_start();
    if t.starts_with('"') || t.starts_with('\'') {
        let q = t.chars().next()?;
        let close = t[1..].find(q)? + 1;
        let rest = t[close + 1..].trim_start();
        let after = rest.strip_prefix(':')?;
        if after.is_empty() || after.starts_with(' ') {
            return Some((t[1..close].to_string(), after.trim().to_string()));
        }
        return None;
    }
    let bytes = t.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] == b':' && (i + 1 == bytes.len() || bytes[i + 1] == b' ') {
            return Some((t[..i].trim().to_string(), t[i + 1..].trim().to_string()));
        }
    }
    None
}

fn flow_value(v: &str) -> Y {
    let t = v.trim();
    if t.starts_with('[') && t.ends_with(']') {
        let inner = &t[1..t.len() - 1];
        return Y::List(inner.split(',').map(|p| p.trim()).filter(|p| !p.is_empty()).map(|p| Y::Str(unquote(p))).collect());
    }
    if t == "{}" {
        return Y::Map(Vec::new());
    }
    Y::Str(unquote(t))
}

struct Line {
    indent: usize,
    text: String,
}

fn parse_block(lines: &[Line], i: &mut usize, indent: usize, depth: usize) -> Result<Y, String> {
    if depth > MAX_DEPTH {
        return Err("the file is nested too deeply".into());
    }
    let is_list = lines.get(*i).is_some_and(|l| l.text == "-" || l.text.starts_with("- "));
    if is_list {
        let mut items = Vec::new();
        while *i < lines.len() && lines[*i].indent == indent && (lines[*i].text == "-" || lines[*i].text.starts_with("- ")) {
            let rest = lines[*i].text[1..].trim_start().to_string();
            let item_indent = indent + (lines[*i].text.len() - rest.len());
            if rest.is_empty() {
                *i += 1;
                if *i < lines.len() && lines[*i].indent > indent {
                    let ind = lines[*i].indent;
                    items.push(parse_block(lines, i, ind, depth + 1)?);
                } else {
                    items.push(Y::Str(String::new()));
                }
            } else if split_key(&rest).is_some() && !rest.starts_with('[') && !rest.starts_with('{') {
                // A map that starts on the dash's line: its other keys line up with the first.
                let lines_ptr: &[Line] = lines;
                let mut sub: Vec<Line> = vec![Line { indent: item_indent, text: rest }];
                let mut j = *i + 1;
                while j < lines_ptr.len() && lines_ptr[j].indent >= item_indent {
                    sub.push(Line { indent: lines_ptr[j].indent, text: lines_ptr[j].text.clone() });
                    j += 1;
                }
                let mut k = 0;
                items.push(parse_block(&sub, &mut k, item_indent, depth + 1)?);
                *i = j;
            } else {
                items.push(flow_value(&rest));
                *i += 1;
            }
        }
        return Ok(Y::List(items));
    }
    let mut entries: Vec<(String, Y)> = Vec::new();
    while *i < lines.len() && lines[*i].indent == indent {
        let text = lines[*i].text.clone();
        let Some((key, value)) = split_key(&text) else {
            // Not a map line: the rest of the block is one piece of text.
            *i += 1;
            continue;
        };
        *i += 1;
        if value == "|" || value == ">" || value.starts_with("|-") || value.starts_with(">-") || value.starts_with("|+") || value.starts_with(">+") {
            let mut body = Vec::new();
            while *i < lines.len() && lines[*i].indent > indent {
                body.push(lines[*i].text.clone());
                *i += 1;
            }
            entries.push((key, Y::Str(body.join("\n"))));
        } else if value.is_empty() {
            if *i < lines.len() && lines[*i].indent > indent {
                let ind = lines[*i].indent;
                entries.push((key, parse_block(lines, i, ind, depth + 1)?));
            } else if *i < lines.len() && lines[*i].indent == indent && (lines[*i].text == "-" || lines[*i].text.starts_with("- ")) {
                // A list written at the same indent as its key.
                entries.push((key, parse_block(lines, i, indent, depth + 1)?));
            } else {
                entries.push((key, Y::Str(String::new())));
            }
        } else {
            entries.push((key, flow_value(&value)));
        }
    }
    Ok(Y::Map(entries))
}

/// Read one YAML document.
pub fn parse_yaml(text: &str) -> Result<Y, String> {
    let mut lines: Vec<Line> = Vec::new();
    for raw in text.lines() {
        let l = strip_comment(raw).trim_end().replace('\t', "  ");
        if l.trim().is_empty() || l.trim() == "---" || l.trim() == "..." || l.trim_start().starts_with('%') {
            continue;
        }
        let indent = l.len() - l.trim_start().len();
        lines.push(Line { indent, text: l.trim_start().to_string() });
    }
    if lines.is_empty() {
        return Err("the file is empty".into());
    }
    let mut i = 0;
    let first = lines[0].indent;
    parse_block(&lines, &mut i, first, 0)
}

/// The documents of a multi-document YAML file.
pub fn yaml_documents(text: &str) -> Vec<String> {
    let mut docs: Vec<String> = vec![String::new()];
    for l in text.lines() {
        if l.trim_end() == "---" {
            docs.push(String::new());
        } else if let Some(d) = docs.last_mut() {
            d.push_str(l);
            d.push('\n');
        }
    }
    docs.into_iter().filter(|d| d.lines().any(|l| !strip_comment(l).trim().is_empty())).collect()
}

// ---------------------------------------------------------------- The graph

#[derive(Clone, Debug)]
pub struct Node {
    pub key: String,
    pub label: String,
    pub kind: ShapeKind,
    pub group: String,
    pub data: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub edges: Vec<(String, String, String)>,
    /// Drawn top to bottom (a tree) rather than left to right.
    pub top_down: bool,
    /// What kind of file it was read as.
    pub source: &'static str,
}

impl Graph {
    fn node(&mut self, key: &str, label: &str, kind: ShapeKind, group: &str, data: Vec<(String, String)>) {
        if !self.nodes.iter().any(|n| n.key == key) {
            self.nodes.push(Node { key: key.into(), label: label.into(), kind, group: group.into(), data: data.into_iter().filter(|(_, v)| !v.is_empty()).collect() });
        }
    }

    fn edge(&mut self, from: &str, to: &str, label: &str) {
        if from != to && !self.edges.iter().any(|e| e.0 == from && e.1 == to) {
            self.edges.push((from.into(), to.into(), label.into()));
        }
    }

    fn has(&self, key: &str) -> bool {
        self.nodes.iter().any(|n| n.key == key)
    }
}

fn names_of(y: Option<&Y>) -> Vec<String> {
    match y {
        Some(Y::List(l)) => l.iter().filter_map(|v| v.str().map(String::from)).collect(),
        Some(Y::Map(m)) => m.iter().map(|(k, _)| k.clone()).collect(),
        Some(Y::Str(s)) if !s.is_empty() => vec![s.clone()],
        _ => Vec::new(),
    }
}

// ---------------------------------------------------------------- docker-compose

pub fn read_compose(text: &str) -> Result<Graph, String> {
    let y = parse_yaml(text)?;
    let services = y.get("services").ok_or("no services: in the file")?;
    let mut g = Graph { source: "docker-compose", ..Default::default() };
    for (name, s) in services.entries() {
        let ports = s.get("ports").map(|p| p.list().iter().filter_map(|x| x.str().map(String::from)).collect::<Vec<_>>().join(", ")).unwrap_or_default();
        g.node(&format!("svc:{name}"), name, ShapeKind::Server, "Services", vec![("Image".into(), s.get("image").and_then(Y::str).unwrap_or("").into()), ("Ports".into(), ports)]);
    }
    for (name, s) in services.entries() {
        let me = format!("svc:{name}");
        for dep in names_of(s.get("depends_on")).into_iter().chain(names_of(s.get("links"))) {
            let dep = dep.split(':').next().unwrap_or("").to_string();
            if services.get(&dep).is_some() {
                g.edge(&me, &format!("svc:{dep}"), "depends on");
            }
        }
        for net in names_of(s.get("networks")) {
            g.node(&format!("net:{net}"), &net, ShapeKind::Cloud, "Networks", vec![]);
            g.edge(&me, &format!("net:{net}"), "");
        }
        for v in s.get("volumes").map(|v| v.list()).unwrap_or(&[]) {
            let name = v.str().map(|t| t.split(':').next().unwrap_or("").to_string()).or_else(|| v.get("source").and_then(Y::str).map(String::from)).unwrap_or_default();
            // A named volume (not a folder path).
            if !name.is_empty() && !name.starts_with(['.', '/', '~', '$']) {
                g.node(&format!("vol:{name}"), &name, ShapeKind::Database, "Volumes", vec![]);
                g.edge(&me, &format!("vol:{name}"), "");
            }
        }
    }
    Ok(g)
}

// ---------------------------------------------------------------- Kubernetes

fn labels_of(y: Option<&Y>) -> BTreeMap<String, String> {
    y.map(|m| m.entries().iter().filter_map(|(k, v)| v.str().map(|s| (k.clone(), s.to_string()))).collect()).unwrap_or_default()
}

pub fn read_kubernetes(text: &str) -> Result<Graph, String> {
    let mut g = Graph { source: "Kubernetes", ..Default::default() };
    struct Workload {
        key: String,
        labels: BTreeMap<String, String>,
        refs: Vec<String>,
    }
    let mut workloads: Vec<Workload> = Vec::new();
    let mut services: Vec<(String, BTreeMap<String, String>)> = Vec::new();
    let mut ingresses: Vec<(String, Vec<String>)> = Vec::new();
    for doc in yaml_documents(text) {
        let Ok(y) = parse_yaml(&doc) else { continue };
        let kind = y.get("kind").and_then(Y::str).unwrap_or("");
        let name = y.path(&["metadata", "name"]).and_then(Y::str).unwrap_or("");
        if kind.is_empty() || name.is_empty() {
            continue;
        }
        let ns = y.path(&["metadata", "namespace"]).and_then(Y::str).unwrap_or("default");
        let key = format!("{kind}/{ns}/{name}");
        match kind {
            "Deployment" | "StatefulSet" | "DaemonSet" | "Job" | "CronJob" | "Pod" | "ReplicaSet" => {
                let template = if kind == "Pod" { Some(&y) } else if kind == "CronJob" { y.path(&["spec", "jobTemplate", "spec", "template"]) } else { y.path(&["spec", "template"]) };
                let labels = labels_of(template.and_then(|t| t.path(&["metadata", "labels"])));
                let spec = template.and_then(|t| t.get("spec"));
                let images: Vec<String> = spec.and_then(|s| s.get("containers")).map(|c| c.list().iter().filter_map(|x| x.get("image").and_then(Y::str).map(String::from)).collect()).unwrap_or_default();
                let mut refs = Vec::new();
                for v in spec.and_then(|s| s.get("volumes")).map(|v| v.list()).unwrap_or(&[]) {
                    if let Some(n) = v.path(&["configMap", "name"]).and_then(Y::str) {
                        refs.push(format!("ConfigMap/{ns}/{n}"));
                    }
                    if let Some(n) = v.path(&["secret", "secretName"]).and_then(Y::str) {
                        refs.push(format!("Secret/{ns}/{n}"));
                    }
                    if let Some(n) = v.path(&["persistentVolumeClaim", "claimName"]).and_then(Y::str) {
                        refs.push(format!("PersistentVolumeClaim/{ns}/{n}"));
                    }
                }
                for c in spec.and_then(|s| s.get("containers")).map(|c| c.list()).unwrap_or(&[]) {
                    for e in c.get("envFrom").map(|e| e.list()).unwrap_or(&[]) {
                        if let Some(n) = e.path(&["configMapRef", "name"]).and_then(Y::str) {
                            refs.push(format!("ConfigMap/{ns}/{n}"));
                        }
                        if let Some(n) = e.path(&["secretRef", "name"]).and_then(Y::str) {
                            refs.push(format!("Secret/{ns}/{n}"));
                        }
                    }
                }
                let replicas = y.path(&["spec", "replicas"]).and_then(Y::str).unwrap_or("").to_string();
                g.node(&key, name, ShapeKind::Server, ns, vec![("Kind".into(), kind.into()), ("Namespace".into(), ns.into()), ("Image".into(), images.join(", ")), ("Replicas".into(), replicas)]);
                workloads.push(Workload { key, labels, refs });
            }
            "Service" => {
                let sel = labels_of(y.path(&["spec", "selector"]));
                let ports: Vec<String> = y.path(&["spec", "ports"]).map(|p| p.list().iter().filter_map(|x| x.get("port").and_then(Y::str).map(String::from)).collect()).unwrap_or_default();
                g.node(&key, name, ShapeKind::Router, ns, vec![("Kind".into(), "Service".into()), ("Namespace".into(), ns.into()), ("Type".into(), y.path(&["spec", "type"]).and_then(Y::str).unwrap_or("ClusterIP").into()), ("Ports".into(), ports.join(", "))]);
                services.push((key, sel));
            }
            "Ingress" => {
                let mut backends = Vec::new();
                for rule in y.path(&["spec", "rules"]).map(|r| r.list()).unwrap_or(&[]) {
                    for p in rule.path(&["http", "paths"]).map(|p| p.list()).unwrap_or(&[]) {
                        if let Some(n) = p.path(&["backend", "service", "name"]).and_then(Y::str).or_else(|| p.path(&["backend", "serviceName"]).and_then(Y::str)) {
                            backends.push(format!("Service/{ns}/{n}"));
                        }
                    }
                }
                let host = y.path(&["spec", "rules"]).and_then(|r| r.list().first()).and_then(|r| r.get("host")).and_then(Y::str).unwrap_or("").to_string();
                g.node(&key, name, ShapeKind::Firewall, ns, vec![("Kind".into(), "Ingress".into()), ("Namespace".into(), ns.into()), ("Host".into(), host)]);
                ingresses.push((key, backends));
            }
            "ConfigMap" => g.node(&key, name, ShapeKind::Document, ns, vec![("Kind".into(), kind.into()), ("Namespace".into(), ns.into())]),
            "Secret" => g.node(&key, name, ShapeKind::Document, ns, vec![("Kind".into(), kind.into()), ("Namespace".into(), ns.into())]),
            "PersistentVolumeClaim" => g.node(&key, name, ShapeKind::Database, ns, vec![("Kind".into(), kind.into()), ("Namespace".into(), ns.into()), ("Size".into(), y.path(&["spec", "resources", "requests", "storage"]).and_then(Y::str).unwrap_or("").into())]),
            _ => {}
        }
    }
    if g.nodes.is_empty() {
        return Err("no Deployments, Services or other known Kubernetes objects found".into());
    }
    for (skey, sel) in &services {
        if sel.is_empty() {
            continue;
        }
        let ns = skey.split('/').nth(1).unwrap_or("");
        for w in &workloads {
            if w.key.split('/').nth(1) == Some(ns) && sel.iter().all(|(k, v)| w.labels.get(k) == Some(v)) {
                g.edge(skey, &w.key, "selects");
            }
        }
    }
    for (ikey, backends) in &ingresses {
        for b in backends {
            if g.has(b) {
                g.edge(ikey, b, "routes to");
            }
        }
    }
    for w in &workloads {
        for r in &w.refs {
            if g.has(r) {
                g.edge(&w.key, r, "uses");
            }
        }
    }
    Ok(g)
}

// ---------------------------------------------------------------- Terraform

fn terraform_kind(t: &str) -> ShapeKind {
    let has = |w: &str| t.contains(w);
    if has("vpc") || has("network") && !has("interface") || has("virtual_network") {
        ShapeKind::Cloud
    } else if has("subnet") {
        ShapeKind::Switch
    } else if has("security_group") || has("firewall") || has("waf") || has("nsg") {
        ShapeKind::Firewall
    } else if has("_lb") || has("load_balancer") || has("alb") || has("elb") || has("gateway") || has("route") {
        ShapeKind::Router
    } else if has("db_") || has("rds") || has("database") || has("sql") || has("dynamodb") || has("bucket") || has("storage") || has("volume") || has("disk") {
        ShapeKind::Database
    } else if has("instance") || has("virtual_machine") || has("compute") || has("cluster") || has("function") || has("lambda") {
        ShapeKind::Server
    } else {
        ShapeKind::Process
    }
}

pub fn read_terraform(text: &str) -> Result<Graph, String> {
    let mut g = Graph { source: "Terraform", ..Default::default() };
    // Blocks: resource "type" "name" { ... } found by counting braces.
    let mut blocks: Vec<(String, String, String)> = Vec::new();
    let clean: String = text.lines().map(strip_hash_comment).collect::<Vec<_>>().join("\n");
    let clean_chars: Vec<char> = clean.chars().collect();
    let mut i = 0;
    while i < clean_chars.len() {
        let rest: String = clean_chars[i..clean_chars.len().min(i + 200)].iter().collect();
        let starts_line = i == 0 || clean_chars[i - 1] == '\n';
        if starts_line && (rest.starts_with("resource ") || rest.starts_with("data ") || rest.starts_with("module ")) {
            let header: String = rest.lines().next().unwrap_or("").to_string();
            let words: Vec<&str> = header.split('"').collect();
            let kind_word = header.split_whitespace().next().unwrap_or("");
            let (typ, name) = match kind_word {
                "module" => ("module".to_string(), words.get(1).unwrap_or(&"").to_string()),
                "data" => (format!("data.{}", words.get(1).unwrap_or(&"")), words.get(3).unwrap_or(&"").to_string()),
                _ => (words.get(1).unwrap_or(&"").to_string(), words.get(3).unwrap_or(&"").to_string()),
            };
            // The body: from the first { to its matching }.
            let mut depth = 0i32;
            let mut j = i;
            let mut body_start = None;
            while j < clean_chars.len() {
                match clean_chars[j] {
                    '{' => {
                        depth += 1;
                        if body_start.is_none() {
                            body_start = Some(j + 1);
                        }
                    }
                    '}' => {
                        depth -= 1;
                        if depth == 0 && body_start.is_some() {
                            break;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            if let (Some(s), true) = (body_start, !typ.is_empty() && !name.is_empty()) {
                blocks.push((typ, name, clean_chars[s..j.min(clean_chars.len())].iter().collect()));
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    if blocks.is_empty() {
        return Err("no resource, data or module blocks found".into());
    }
    if blocks.len() > MAX_NODES {
        return Err(format!("more than {MAX_NODES} blocks: draw a smaller part"));
    }
    for (typ, name, body) in &blocks {
        let addr = format!("{typ}.{name}");
        let group = typ.split('_').next().unwrap_or("").to_string();
        let label = if typ == "module" { format!("module.{name}") } else { addr.clone() };
        let kind = if typ == "module" { ShapeKind::Container } else if typ.starts_with("data.") { ShapeKind::Document } else { terraform_kind(typ) };
        let cidr = body.lines().find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == "cidr_block" || k.trim() == "address_prefix").map(|(_, v)| unquote(v)));
        g.node(&addr, &label, kind, &group, vec![("Type".into(), typ.clone()), ("Address range".into(), cidr.unwrap_or_default())]);
    }
    let addrs: Vec<String> = blocks.iter().map(|(t, n, _)| format!("{t}.{n}")).collect();
    for (typ, name, body) in &blocks {
        let me = format!("{typ}.{name}");
        // Every word in the body that is the address of another block is a reference to it.
        let mut seen: HashSet<String> = HashSet::new();
        let words: Vec<&str> = body.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.' || c == '-')).collect();
        for w in words {
            let w = w.trim_matches('.');
            for a in &addrs {
                if a != &me && (w == a || w.starts_with(&format!("{a}."))) && seen.insert(a.clone()) {
                    g.edge(&me, a, "uses");
                }
            }
            // module.x outputs
            if let Some(rest) = w.strip_prefix("module.") {
                let m = format!("module.{}", rest.split('.').next().unwrap_or(""));
                if addrs.contains(&m) && m != me && seen.insert(m.clone()) {
                    g.edge(&me, &m, "uses");
                }
            }
        }
    }
    Ok(g)
}

fn strip_hash_comment(l: &str) -> &str {
    let t = l.trim_start();
    if t.starts_with('#') || t.starts_with("//") {
        return "";
    }
    l
}

// ---------------------------------------------------------------- Ansible inventory

pub fn read_ansible(text: &str) -> Result<Graph, String> {
    let mut g = Graph { source: "Ansible inventory", ..Default::default() };
    let mut group = String::from("ungrouped");
    #[derive(PartialEq)]
    enum Section {
        Hosts,
        Children,
        Vars,
    }
    let mut section = Section::Hosts;
    for raw in text.lines() {
        let l = raw.split(['#', ';']).next().unwrap_or("").trim();
        if l.is_empty() {
            continue;
        }
        if let Some(h) = l.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
            let (name, kind) = h.split_once(':').map_or((h, ""), |(n, k)| (n, k));
            group = name.trim().to_string();
            section = match kind {
                "children" => Section::Children,
                "vars" => Section::Vars,
                _ => Section::Hosts,
            };
            g.node(&format!("group:{group}"), &group, ShapeKind::Container, "Groups", vec![]);
            continue;
        }
        match section {
            Section::Vars => {}
            Section::Children => {
                let child = l.split_whitespace().next().unwrap_or("");
                g.node(&format!("group:{child}"), child, ShapeKind::Container, "Groups", vec![]);
                g.edge(&format!("group:{group}"), &format!("group:{child}"), "includes");
            }
            Section::Hosts => {
                let mut parts = l.split_whitespace();
                let host = parts.next().unwrap_or("");
                let vars: HashMap<&str, &str> = parts.filter_map(|p| p.split_once('=')).collect();
                let ip = vars.get("ansible_host").copied().unwrap_or("");
                g.node(&format!("host:{host}"), host, ShapeKind::Server, "Hosts", vec![("IP address".into(), ip.into()), ("User".into(), vars.get("ansible_user").copied().unwrap_or("").into()), ("Port".into(), vars.get("ansible_port").copied().unwrap_or("").into())]);
                g.edge(&format!("group:{group}"), &format!("host:{host}"), "");
            }
        }
    }
    if g.nodes.is_empty() {
        return Err("no groups or hosts found".into());
    }
    // The ungrouped group is only there when something is in it.
    let used: HashSet<&String> = g.edges.iter().map(|e| &e.0).collect();
    let keep: Vec<Node> = g.nodes.iter().filter(|n| !n.key.starts_with("group:") || used.contains(&n.key) || g.edges.iter().any(|e| e.1 == n.key)).cloned().collect();
    g.nodes = keep;
    Ok(g)
}

// ---------------------------------------------------------------- JSON and YAML trees

fn json_to_y(v: &serde_json::Value, depth: usize) -> Y {
    if depth > MAX_DEPTH {
        return Y::Str(String::new());
    }
    match v {
        serde_json::Value::Object(m) => Y::Map(m.iter().map(|(k, v)| (k.clone(), json_to_y(v, depth + 1))).collect()),
        serde_json::Value::Array(a) => Y::List(a.iter().map(|v| json_to_y(v, depth + 1)).collect()),
        serde_json::Value::String(s) => Y::Str(s.clone()),
        serde_json::Value::Null => Y::Str(String::new()),
        other => Y::Str(other.to_string()),
    }
}

/// A tree of objects as an org chart: each object is a box named by its name, title or id, with its other plain values as data; objects inside it (or in a list inside it) are the boxes below.
pub fn read_tree(y: &Y) -> Result<Graph, String> {
    let mut g = Graph { source: "tree", top_down: true, ..Default::default() };
    fn name_of(m: &Y, fallback: &str) -> String {
        for k in ["name", "title", "label", "id", "role", "hostname"] {
            if let Some(s) = m.get(k).and_then(Y::str).filter(|s| !s.is_empty()) {
                return s.to_string();
            }
        }
        fallback.to_string()
    }
    fn walk(g: &mut Graph, y: &Y, key: &str, fallback: &str, parent: Option<&str>, depth: usize) {
        if g.nodes.len() >= MAX_NODES || depth > MAX_DEPTH {
            return;
        }
        match y {
            Y::Map(entries) => {
                let label = name_of(y, fallback);
                let data: Vec<(String, String)> = entries.iter().filter_map(|(k, v)| v.str().map(|s| (k.clone(), s.to_string()))).filter(|(k, _)| !["name", "title", "label"].contains(&k.as_str())).take(8).collect();
                g.node(key, &label, ShapeKind::Position, "", data);
                if let Some(p) = parent {
                    g.edge(p, key, "");
                }
                for (k, v) in entries {
                    match v {
                        Y::Map(_) => walk(g, v, &format!("{key}/{k}"), k, Some(key), depth + 1),
                        Y::List(items) if items.iter().any(|i| matches!(i, Y::Map(_))) => {
                            for (n, item) in items.iter().enumerate() {
                                walk(g, item, &format!("{key}/{k}/{n}"), &format!("{k} {}", n + 1), Some(key), depth + 1);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Y::List(items) => {
                for (n, item) in items.iter().enumerate() {
                    walk(g, item, &format!("{key}/{n}"), &format!("{fallback} {}", n + 1), parent, depth + 1);
                }
            }
            Y::Str(_) => {}
        }
    }
    walk(&mut g, y, "root", "Top", None, 0);
    if g.nodes.is_empty() {
        return Err("no objects found to draw".into());
    }
    Ok(g)
}

// ---------------------------------------------------------------- Reading a file

/// Read a file into a graph, going by its name and what is in it.
pub fn read_file(path: &std::path::Path) -> Result<Graph, String> {
    // The readers for each kind of file run under the guard: a file that makes one panic gives a message instead of ending the program.
    crate::limits::guard_parse(|| read_file_unguarded(path))
}

fn read_file_unguarded(path: &std::path::Path) -> Result<Graph, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return Err(format!("not a file of a sensible size (up to {} MB)", MAX_FILE_BYTES / (1024 * 1024)));
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let text = String::from_utf8(bytes).map_err(|_| "the file is not text".to_string())?;
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    graph_from_text(&name, &ext, &text)
}

pub fn graph_from_text(name: &str, ext: &str, text: &str) -> Result<Graph, String> {
    if ext == "tf" {
        return read_terraform(text);
    }
    if ext == "json" {
        let v: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("not valid JSON: {e}"))?;
        return read_tree(&json_to_y(&v, 0));
    }
    let looks_yaml = matches!(ext, "yaml" | "yml");
    let has_line = |p: &str| text.lines().any(|l| l.starts_with(p));
    if looks_yaml && (name.contains("compose") || has_line("services:")) {
        return read_compose(text);
    }
    if looks_yaml && has_line("apiVersion:") {
        return read_kubernetes(text);
    }
    let ini_like = text.lines().any(|l| {
        let t = l.trim();
        t.starts_with('[') && t.ends_with(']')
    });
    if !looks_yaml && (ini_like || name.contains("inventory") || name == "hosts") {
        return read_ansible(text);
    }
    if looks_yaml {
        return read_tree(&parse_yaml(text)?);
    }
    Err("the file type is not one of docker-compose, Kubernetes or Terraform files, Ansible inventories, or JSON and YAML trees".into())
}

// ---------------------------------------------------------------- Drawing

/// How far along each box is: the longest chain of boxes before it (a line that goes back to an earlier box is a loop and doesn't count).
pub fn layer_ranks(n: usize, edges: &[(usize, usize)]) -> Vec<usize> {
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (a, b) in edges {
        if a != b {
            out[*a].push(*b);
        }
    }
    let has_in: HashSet<usize> = edges.iter().map(|e| e.1).collect();
    let mut state = vec![0u8; n];
    let mut post = Vec::new();
    let mut forward: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut roots: Vec<usize> = (0..n).filter(|i| !has_in.contains(i)).collect();
    roots.extend(0..n);
    for r in roots {
        if state[r] != 0 {
            continue;
        }
        let mut stack: Vec<(usize, usize)> = vec![(r, 0)];
        state[r] = 1;
        while let Some(&mut (v, ref mut k)) = stack.last_mut() {
            if *k < out[v].len() {
                let w = out[v][*k];
                *k += 1;
                match state[w] {
                    0 => {
                        forward[v].push(w);
                        state[w] = 1;
                        stack.push((w, 0));
                    }
                    2 => forward[v].push(w),
                    _ => {}
                }
            } else {
                state[v] = 2;
                post.push(v);
                stack.pop();
            }
        }
    }
    let mut rank = vec![0usize; n];
    for &v in post.iter().rev() {
        for &w in &forward[v] {
            rank[w] = rank[w].max(rank[v] + 1);
        }
    }
    rank
}

impl App {
    /// Draw a graph below whatever is on the page. Returns (boxes, lines).
    pub fn draw_graph(&mut self, g: &Graph) -> (usize, usize) {
        let index: HashMap<&str, usize> = g.nodes.iter().enumerate().map(|(i, n)| (n.key.as_str(), i)).collect();
        let edges: Vec<(usize, usize)> = g.edges.iter().filter_map(|(a, b, _)| Some((*index.get(a.as_str())?, *index.get(b.as_str())?))).collect();
        let rank = layer_ranks(g.nodes.len(), &edges);
        let mut order: Vec<usize> = (0..g.nodes.len()).collect();
        order.sort_by(|a, b| rank[*a].cmp(&rank[*b]).then(g.nodes[*a].group.cmp(&g.nodes[*b].group)).then(g.nodes[*a].label.to_lowercase().cmp(&g.nodes[*b].label.to_lowercase())));
        let (col_w, row_h) = if g.top_down { (170.0, 120.0) } else { (230.0, 96.0) };
        let mut slot_in_rank: HashMap<usize, usize> = HashMap::new();
        let mut places: Vec<(usize, usize)> = vec![(0, 0); g.nodes.len()];
        for i in order {
            let k = slot_in_rank.entry(rank[i]).or_insert(0);
            places[i] = (rank[i], *k);
            *k += 1;
        }
        let widest = slot_in_rank.values().copied().max().unwrap_or(1);
        self.checkpoint();
        let below = self.cur().shapes.iter().map(|s| s.bounds().max.y).fold(0.0f32, f32::max);
        let (x0, y0) = (60.0, if below > 0.0 { below + 60.0 } else { 60.0 });
        let mut ids: Vec<u64> = Vec::new();
        for (i, n) in g.nodes.iter().enumerate() {
            let (r, k) = places[i];
            let at = if g.top_down {
                // Each level centred under the widest.
                let level = slot_in_rank.get(&r).copied().unwrap_or(1) as f32;
                pos2(x0 + (k as f32 + (widest as f32 - level) / 2.0) * col_w + col_w / 2.0, y0 + r as f32 * row_h + 30.0)
            } else {
                pos2(x0 + r as f32 * col_w + 90.0, y0 + k as f32 * row_h + 30.0)
            };
            let id = self.doc.alloc_id();
            let mut s = Shape::new(id, n.kind, at);
            let d = n.kind.default_size();
            s.size = vec2(d.x.clamp(110.0, 160.0), d.y.clamp(48.0, 72.0));
            if n.kind == ShapeKind::Container {
                s.size = vec2(150.0, 56.0);
            }
            s.text = n.label.clone();
            for (l, v) in &n.data {
                s.data.push(DataField { label: l.clone(), value: v.clone() });
            }
            if !n.group.is_empty() {
                s.data.push(DataField { label: "Group".into(), value: n.group.clone() });
            }
            self.theme_new_shape(&mut s);
            self.cur_mut().shapes.push(s);
            ids.push(id);
        }
        let mut lines = 0;
        for (a, b, label) in &g.edges {
            if let (Some(&x), Some(&y)) = (index.get(a.as_str()), index.get(b.as_str())) {
                let id = self.doc.alloc_id();
                let mut c = Connector::new(id, End::Shape { shape: ids[x] }, End::Shape { shape: ids[y] }, Routing::RightAngle);
                c.text = label.clone();
                self.cur_mut().connectors.push(c);
                lines += 1;
            }
        }
        let max_rank = rank.iter().copied().max().unwrap_or(0) as f32;
        let need = if g.top_down { vec2(x0 + widest as f32 * col_w + 60.0, y0 + (max_rank + 1.0) * row_h + 60.0) } else { vec2(x0 + (max_rank + 1.0) * col_w + 120.0, y0 + widest as f32 * row_h + 60.0) };
        let size = self.cur().size();
        if need.x > size.x || need.y > size.y {
            self.cur_mut().custom_size = Some(vec2(size.x.max(need.x), size.y.max(need.y)));
            self.need_fit = true;
        }
        (ids.len(), lines)
    }

    pub fn diagram_from_file_dialog(&mut self) {
        let picked = crate::dialog::FileDialog::new().set_title("Choose a file to draw").add_filter("docker-compose, Kubernetes, Terraform, Ansible, JSON, YAML", &["yaml", "yml", "tf", "json", "ini", "cfg", "txt"]).pick_file();
        if let Some(p) = picked {
            self.diagram_from_file(&p);
        }
    }

    /// Read a file and draw it. The answer is in `status`.
    pub fn diagram_from_file(&mut self, path: &std::path::Path) -> bool {
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        match read_file(path) {
            Ok(g) => {
                if g.nodes.len() > MAX_NODES {
                    self.status = format!("{name} has {} boxes to draw, more than {MAX_NODES}: draw a smaller part", g.nodes.len());
                    return false;
                }
                let (boxes, lines) = self.draw_graph(&g);
                self.status = format!("Drew {boxes} box{} and {lines} line{} from {name} (read as {})", if boxes == 1 { "" } else { "es" }, if lines == 1 { "" } else { "s" }, g.source);
                true
            }
            Err(e) => {
                self.status = format!("Couldn't draw {name}: {e}");
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMPOSE: &str = "\
version: \"3.8\"
services:
  web:
    image: nginx:1.25   # the front
    ports:
      - \"80:80\"
      - \"443:443\"
    depends_on:
      - api
    networks: [front, back]
  api:
    image: myorg/api
    depends_on:
      db:
        condition: service_healthy
    networks:
      - back
    volumes:
      - ./config:/etc/api
      - cache:/var/cache
  db:
    image: postgres:16
    volumes:
      - pgdata:/var/lib/postgresql/data
networks:
  front: {}
  back:
volumes:
  pgdata:
  cache:
";

    const K8S: &str = "\
apiVersion: apps/v1
kind: Deployment
metadata:
  name: shop
  namespace: prod
spec:
  replicas: 3
  selector:
    matchLabels:
      app: shop
  template:
    metadata:
      labels:
        app: shop
    spec:
      containers:
        - name: shop
          image: shop:2.1
          envFrom:
            - configMapRef:
                name: shop-config
      volumes:
        - name: data
          persistentVolumeClaim:
            claimName: shop-data
---
apiVersion: v1
kind: Service
metadata:
  name: shop-svc
  namespace: prod
spec:
  type: ClusterIP
  selector:
    app: shop
  ports:
    - port: 80
---
apiVersion: networking.k8s.io/v1
kind: Ingress
metadata:
  name: shop-ing
  namespace: prod
spec:
  rules:
    - host: shop.example.com
      http:
        paths:
          - path: /
            backend:
              service:
                name: shop-svc
---
apiVersion: v1
kind: ConfigMap
metadata:
  name: shop-config
  namespace: prod
---
apiVersion: v1
kind: PersistentVolumeClaim
metadata:
  name: shop-data
  namespace: prod
spec:
  resources:
    requests:
      storage: 10Gi
";

    const TF: &str = "\
# network
resource \"aws_vpc\" \"main\" {
  cidr_block = \"10.0.0.0/16\"
}

resource \"aws_subnet\" \"app\" {
  vpc_id     = aws_vpc.main.id
  cidr_block = \"10.0.1.0/24\"
}

resource \"aws_security_group\" \"web\" {
  vpc_id = aws_vpc.main.id
  ingress { from_port = 443 }
}

resource \"aws_instance\" \"web\" {
  subnet_id              = aws_subnet.app.id
  vpc_security_group_ids = [aws_security_group.web.id]
}

resource \"aws_db_instance\" \"db\" {
  depends_on = [aws_subnet.app]
}
";

    const INVENTORY: &str = "\
[web]
web1 ansible_host=10.0.0.11 ansible_user=deploy
web2 ansible_host=10.0.0.12

[db]
db1 ansible_host=10.0.0.21 ansible_port=2222

[prod:children]
web
db

[prod:vars]
env=production
";

    fn keys(g: &Graph) -> Vec<&str> {
        g.nodes.iter().map(|n| n.key.as_str()).collect()
    }

    fn has_edge(g: &Graph, a: &str, b: &str) -> bool {
        g.edges.iter().any(|e| e.0 == a && e.1 == b)
    }

    #[test]
    fn the_yaml_reader_reads_maps_lists_flow_lists_block_text_comments_and_documents() {
        let y = parse_yaml("a: 1\nb:\n  - x\n  - y: 2\n    z: \"q # not a comment\"\nc: [p, 'q', r]\nd: |\n  line one\n  line two\ne:\n- k\n- l\nf: {}\n# end\n").unwrap();
        assert_eq!(y.get("a").and_then(Y::str), Some("1"));
        assert_eq!(y.get("b").unwrap().list().len(), 2);
        assert_eq!(y.get("b").unwrap().list()[1].get("z").and_then(Y::str), Some("q # not a comment"));
        assert_eq!(y.get("c").unwrap().list().iter().filter_map(Y::str).collect::<Vec<_>>(), ["p", "q", "r"]);
        assert_eq!(y.get("d").and_then(Y::str), Some("line one\nline two"));
        assert_eq!(y.get("e").unwrap().list().len(), 2, "a list at its key's indent");
        assert_eq!(y.get("f"), Some(&Y::Map(Vec::new())));
        assert_eq!(yaml_documents("a: 1\n---\nb: 2\n---\n# nothing\n").len(), 2);
        assert!(parse_yaml("\n# only a comment\n").is_err());
        // Deep nesting is refused, not followed.
        let deep: String = (0..80).map(|i| format!("{}k:\n", " ".repeat(i * 2))).collect();
        assert!(parse_yaml(&deep).is_err());
    }

    #[test]
    fn a_compose_file_gives_services_networks_volumes_and_their_links() {
        let g = read_compose(COMPOSE).unwrap();
        assert_eq!(keys(&g).iter().filter(|k| k.starts_with("svc:")).count(), 3);
        assert!(has_edge(&g, "svc:web", "svc:api") && has_edge(&g, "svc:api", "svc:db"), "depends_on as a list and as a map");
        assert!(has_edge(&g, "svc:web", "net:front") && has_edge(&g, "svc:api", "net:back"));
        assert!(has_edge(&g, "svc:db", "vol:pgdata") && has_edge(&g, "svc:api", "vol:cache"));
        assert!(!g.has("vol:./config"), "a folder is not a volume");
        let web = g.nodes.iter().find(|n| n.key == "svc:web").unwrap();
        assert!(web.data.contains(&("Image".into(), "nginx:1.25".into())) && web.data.contains(&("Ports".into(), "80:80, 443:443".into())));
        assert!(read_compose("foo: bar\n").is_err());
    }

    #[test]
    fn kubernetes_yaml_links_services_to_the_workloads_they_select_and_ingresses_to_services() {
        let g = read_kubernetes(K8S).unwrap();
        assert!(has_edge(&g, "Service/prod/shop-svc", "Deployment/prod/shop"), "{:?}", g.edges);
        assert!(has_edge(&g, "Ingress/prod/shop-ing", "Service/prod/shop-svc"));
        assert!(has_edge(&g, "Deployment/prod/shop", "ConfigMap/prod/shop-config"));
        assert!(has_edge(&g, "Deployment/prod/shop", "PersistentVolumeClaim/prod/shop-data"));
        let d = g.nodes.iter().find(|n| n.label == "shop").unwrap();
        assert!(d.data.contains(&("Replicas".into(), "3".into())) && d.data.contains(&("Image".into(), "shop:2.1".into())));
        assert!(read_kubernetes("a: b\n").is_err());
    }

    #[test]
    fn terraform_blocks_link_by_the_addresses_they_mention() {
        let g = read_terraform(TF).unwrap();
        assert_eq!(g.nodes.len(), 5);
        assert!(has_edge(&g, "aws_subnet.app", "aws_vpc.main") && has_edge(&g, "aws_instance.web", "aws_subnet.app") && has_edge(&g, "aws_instance.web", "aws_security_group.web"));
        assert!(has_edge(&g, "aws_db_instance.db", "aws_subnet.app"), "depends_on counts");
        assert_eq!(g.nodes.iter().find(|n| n.key == "aws_vpc.main").unwrap().kind, ShapeKind::Cloud);
        assert_eq!(g.nodes.iter().find(|n| n.key == "aws_db_instance.db").unwrap().kind, ShapeKind::Database);
        assert!(g.nodes.iter().find(|n| n.key == "aws_subnet.app").unwrap().data.contains(&("Address range".into(), "10.0.1.0/24".into())));
        assert!(read_terraform("variable \"x\" {}\n").is_err());
    }

    #[test]
    fn an_ansible_inventory_gives_groups_hosts_and_nesting() {
        let g = read_ansible(INVENTORY).unwrap();
        assert!(has_edge(&g, "group:web", "host:web1") && has_edge(&g, "group:db", "host:db1"));
        assert!(has_edge(&g, "group:prod", "group:web") && has_edge(&g, "group:prod", "group:db"));
        let h = g.nodes.iter().find(|n| n.key == "host:web1").unwrap();
        assert!(h.data.contains(&("IP address".into(), "10.0.0.11".into())) && h.data.contains(&("User".into(), "deploy".into())));
        assert!(!g.nodes.iter().any(|n| n.key == "group:ungrouped"));
        assert!(read_ansible("# nothing\n").is_err());
    }

    #[test]
    fn json_and_yaml_trees_become_org_charts_with_the_people_in_them() {
        let json = r#"{"name":"CEO","title":"Chief","reports":[{"name":"CTO","team":"Eng","reports":[{"name":"Dev A"},{"name":"Dev B"}]},{"name":"CFO"}]}"#;
        let g = graph_from_text("org.json", "json", json).unwrap();
        assert!(g.top_down);
        assert_eq!(g.nodes.iter().map(|n| n.label.as_str()).collect::<Vec<_>>().len(), 5);
        assert!(g.edges.len() == 4);
        let cto = g.nodes.iter().find(|n| n.label == "CTO").unwrap();
        assert!(cto.data.contains(&("team".into(), "Eng".into())));
        let y = graph_from_text("org.yaml", "yaml", "name: Boss\nreports:\n  - name: A\n  - name: B\n").unwrap();
        assert_eq!(y.nodes.len(), 3);
        assert!(graph_from_text("x.json", "json", "{ not json").is_err());
        assert!(graph_from_text("notes.md", "md", "hello").is_err());
    }

    #[test]
    fn the_file_kind_is_found_from_its_name_and_content() {
        assert_eq!(graph_from_text("docker-compose.yml", "yml", COMPOSE).unwrap().source, "docker-compose");
        assert_eq!(graph_from_text("app.yaml", "yaml", K8S).unwrap().source, "Kubernetes");
        assert_eq!(graph_from_text("main.tf", "tf", TF).unwrap().source, "Terraform");
        assert_eq!(graph_from_text("inventory", "", INVENTORY).unwrap().source, "Ansible inventory");
        assert_eq!(graph_from_text("hosts.ini", "ini", INVENTORY).unwrap().source, "Ansible inventory");
    }

    #[test]
    fn layers_follow_the_links_and_loops_do_not_hang() {
        assert_eq!(layer_ranks(3, &[(0, 1), (1, 2)]), [0, 1, 2]);
        assert_eq!(layer_ranks(3, &[(0, 1), (1, 2), (2, 0)]), [0, 1, 2], "the line back is a loop");
        assert_eq!(layer_ranks(4, &[(0, 3), (0, 1), (1, 3)]), [0, 1, 0, 2]);
        assert_eq!(layer_ranks(0, &[]), Vec::<usize>::new());
    }

    #[test]
    fn a_file_is_drawn_with_its_boxes_data_and_lines_and_a_bad_file_says_why() {
        let dir = std::env::temp_dir();
        let path = dir.join("dpp_docker-compose.yml");
        std::fs::write(&path, COMPOSE).unwrap();
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        assert!(a.diagram_from_file(&path), "{}", a.status);
        assert!(a.status.contains("docker-compose"), "{}", a.status);
        let page = a.cur();
        assert_eq!(page.shapes.len(), 3 + 2 + 2, "three services, two networks, two volumes");
        assert_eq!(page.connectors.len(), g_edges(&read_compose(COMPOSE).unwrap()));
        let web = page.shapes.iter().find(|s| s.text == "web").unwrap();
        assert!(web.data.iter().any(|d| d.label == "Image" && d.value == "nginx:1.25"));
        let all = page.shapes.iter().fold(eframe::egui::Rect::NOTHING, |r, s| r.union(s.bounds()));
        assert!(eframe::egui::Rect::from_min_size(eframe::egui::Pos2::ZERO, page.size()).contains_rect(all), "everything is on the page");
        // Drawn again it goes below, not on top.
        a.diagram_from_file(&path);
        assert_eq!(a.cur().shapes.len(), 14);
        // A tree is drawn top down.
        let tree = dir.join("dpp_org.json");
        std::fs::write(&tree, r#"{"name":"A","kids":[{"name":"B"},{"name":"C"}]}"#).unwrap();
        a.diagram_from_file(&tree);
        let a_s = a.cur().shapes.iter().find(|s| s.text == "A").unwrap().center;
        let b_s = a.cur().shapes.iter().find(|s| s.text == "B").unwrap().center;
        assert!(b_s.y > a_s.y + 50.0, "children are below");
        // Wrong things.
        let bad = dir.join("dpp_notes.md");
        std::fs::write(&bad, "# hello").unwrap();
        assert!(!a.diagram_from_file(&bad) && a.status.starts_with("Couldn't draw"), "{}", a.status);
        assert!(!a.diagram_from_file(&dir.join("dpp_no_such_file.yaml")));
    }

    fn g_edges(g: &Graph) -> usize {
        g.edges.iter().filter(|(a, b, _)| g.has(a) && g.has(b)).count()
    }
}
