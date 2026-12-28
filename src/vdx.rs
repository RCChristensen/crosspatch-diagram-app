// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Visio XML 2003 (.vdx / .vsx / .vtx): translated into an in-memory .vsdx package and read
//! with the normal Visio reader, so masters, styles, pictures and connections all carry over.

use base64::Engine;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::Write;

const NS: &str = r#"xmlns="http://schemas.microsoft.com/office/visio/2012/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xml:space="preserve""#;

/// Sections that hold indexed rows (everything else with children is a group of plain cells).
const ROW_SECTIONS: [(&str, &str); 9] = [
    ("Geom", "Geometry"),
    ("Char", "Character"),
    ("Para", "Paragraph"),
    ("Prop", "Property"),
    ("User", "User"),
    ("Connection", "Connection"),
    ("Layer", "Layer"),
    ("Tabs", "Tabs"),
    ("Scratch", "Scratch"),
];
/// Elements that aren't cells at all.
const SKIP: [&str; 9] = ["Shapes", "Text", "ForeignData", "Data1", "Data2", "Data3", "Hyperlink", "Field", "Action"];

fn esc(s: &str) -> String {
    crate::limits::xml_clean(s).replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

struct Ctx {
    colors: HashMap<String, String>,
    media: Vec<(String, Vec<u8>)>,
}

impl Ctx {
    /// Color cells may hold an index into the file's own color table.
    fn value(&self, cell: &str, v: &str) -> String {
        let colorish = cell.contains("Color") || cell.ends_with("Foregnd") || cell.ends_with("Bkgnd");
        if colorish
            && let Some(rgb) = self.colors.get(v.trim()) {
                return rgb.clone();
            }
        v.trim().to_string()
    }

    fn cell(&self, out: &mut String, n: roxmltree::Node) {
        let name = n.tag_name().name();
        let v = self.value(name, n.text().unwrap_or(""));
        let _ = write!(out, "<Cell N=\"{}\" V=\"{}\"", name, esc(&v));
        if let Some(f) = n.attribute("F") {
            let _ = write!(out, " F=\"{}\"", esc(f));
        }
        out.push_str("/>");
    }

    fn sections(&self, out: &mut String, node: roxmltree::Node) {
        // Plain cell groups first (cells must come before sections), then indexed sections.
        for g in node.children().filter(|c| c.is_element()) {
            let n = g.tag_name().name();
            if SKIP.contains(&n) || ROW_SECTIONS.iter().any(|(v, _)| *v == n) {
                continue;
            }
            for c in g.children().filter(|c| c.is_element()) {
                self.cell(out, c);
            }
        }
        for (vdx, vsdx) in ROW_SECTIONS {
            let secs: Vec<_> = node.children().filter(|c| c.tag_name().name() == vdx).collect();
            if secs.is_empty() {
                continue;
            }
            if vdx == "Geom" {
                for g in secs {
                    let _ = write!(out, "<Section N=\"Geometry\" IX=\"{}\">", g.attribute("IX").unwrap_or("0"));
                    for c in g.children().filter(|c| c.is_element()) {
                        if c.children().any(|x| x.is_element()) {
                            let _ = write!(out, "<Row T=\"{}\" IX=\"{}\"{}>", c.tag_name().name(), c.attribute("IX").unwrap_or("0"), if c.attribute("Del") == Some("1") { " Del=\"1\"" } else { "" });
                            for x in c.children().filter(|x| x.is_element()) {
                                self.cell(out, x);
                            }
                            out.push_str("</Row>");
                        } else {
                            self.cell(out, c);
                        }
                    }
                    out.push_str("</Section>");
                }
                continue;
            }
            // Other sections: one VSDX section, one row per VDX element.
            let _ = write!(out, "<Section N=\"{vsdx}\">");
            for r in secs {
                match r.attribute("NameU").or(r.attribute("Name")) {
                    Some(name) => {
                        let _ = write!(out, "<Row N=\"{}\">", esc(name));
                    }
                    None => {
                        let _ = write!(out, "<Row IX=\"{}\">", r.attribute("IX").unwrap_or("0"));
                    }
                }
                for x in r.children().filter(|x| x.is_element()) {
                    self.cell(out, x);
                }
                out.push_str("</Row>");
            }
            out.push_str("</Section>");
        }
    }

    fn shape(&mut self, out: &mut String, s: roxmltree::Node, rels: &mut Vec<(String, String)>, depth: u32) {
        // Groups nested deeper than any real drawing are left out (they would overflow the stack).
        if depth > 64 {
            crate::limits::note_nesting_cut();
            return;
        }
        out.push_str("<Shape");
        for a in ["ID", "Type", "Master", "MasterShape", "LineStyle", "FillStyle", "TextStyle", "NameU", "Name", "Del"] {
            if let Some(v) = s.attribute(a) {
                let _ = write!(out, " {a}=\"{}\"", esc(v));
            }
        }
        out.push('>');
        self.sections(out, s);
        if let Some(t) = s.children().find(|c| c.tag_name().name() == "Text") {
            let text: String = t.descendants().filter(|d| d.is_text()).filter_map(|d| d.text()).collect();
            let _ = write!(out, "<Text>{}</Text>", esc(&text));
        }
        if let Some(fd) = s.children().find(|c| c.tag_name().name() == "ForeignData") {
            let b64: String = fd.text().unwrap_or("").chars().filter(|c| !c.is_whitespace()).collect();
            if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64) {
                let ext = if crate::emf::is_emf(&bytes) {
                    "emf"
                } else if bytes.starts_with(&[0x89, b'P']) {
                    "png"
                } else if bytes.starts_with(&[0xFF, 0xD8]) {
                    "jpeg"
                } else {
                    "bin"
                };
                let file = format!("image{}.{ext}", self.media.len() + 1);
                self.media.push((file.clone(), bytes));
                let rid = format!("rId{}", rels.len() + 1);
                rels.push((rid.clone(), file));
                let _ = write!(out, "<ForeignData ForeignType=\"{}\"><Rel r:id=\"{rid}\"/></ForeignData>", esc(fd.attribute("ForeignType").unwrap_or("Bitmap")));
            }
        }
        if let Some(children) = s.children().find(|c| c.tag_name().name() == "Shapes") {
            out.push_str("<Shapes>");
            for c in children.children().filter(|c| c.tag_name().name() == "Shape") {
                self.shape(out, c, rels, depth + 1);
            }
            out.push_str("</Shapes>");
        }
        out.push_str("</Shape>");
    }

    /// Shapes and connections of a page or master as a VSDX contents part.
    fn contents(&mut self, root_tag: &str, node: roxmltree::Node) -> (String, Vec<(String, String)>) {
        let mut rels = Vec::new();
        let mut out = format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><{root_tag} {NS}><Shapes>");
        if let Some(shapes) = node.children().find(|c| c.tag_name().name() == "Shapes") {
            for s in shapes.children().filter(|c| c.tag_name().name() == "Shape") {
                self.shape(&mut out, s, &mut rels, 0);
            }
        }
        out.push_str("</Shapes>");
        if let Some(cs) = node.children().find(|c| c.tag_name().name() == "Connects") {
            out.push_str("<Connects>");
            for c in cs.children().filter(|c| c.tag_name().name() == "Connect") {
                out.push_str("<Connect");
                for a in ["FromSheet", "FromCell", "FromPart", "ToSheet", "ToCell", "ToPart"] {
                    if let Some(v) = c.attribute(a) {
                        let _ = write!(out, " {a}=\"{}\"", esc(v));
                    }
                }
                out.push_str("/>");
            }
            out.push_str("</Connects>");
        }
        let _ = write!(out, "</{root_tag}>");
        (out, rels)
    }
}

fn rels_xml(items: &[(String, String, String)]) -> String {
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
    for (id, t, target) in items {
        let _ = write!(s, "<Relationship Id=\"{id}\" Type=\"{t}\" Target=\"{target}\"/>");
    }
    s.push_str("</Relationships>");
    s
}

const VISIO_REL: &str = "http://schemas.microsoft.com/visio/2010/relationships/";
const IMAGE_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

/// Translate a .vdx file into .vsdx bytes.
pub fn to_vsdx(xml: &[u8]) -> Result<Vec<u8>, String> {
    let text = String::from_utf8_lossy(xml);
    let text = text.trim_start_matches('\u{feff}');
    // No DTD: Visio's XML never has one, and entity definitions are a way to make a tiny file expand to gigabytes.
    let doc = roxmltree::Document::parse(text).map_err(|e| format!("not a Visio XML file ({e})"))?;
    let root = doc.root_element();
    if root.tag_name().name() != "VisioDocument" {
        return Err("not a Visio XML drawing".into());
    }
    let mut ctx = Ctx { colors: HashMap::new(), media: Vec::new() };
    for c in root.descendants().filter(|n| n.tag_name().name() == "ColorEntry") {
        if let (Some(ix), Some(rgb)) = (c.attribute("IX"), c.attribute("RGB")) {
            ctx.colors.insert(ix.to_string(), rgb.to_string());
        }
    }
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();

    // Styles.
    let mut docxml = format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><VisioDocument {NS}><StyleSheets>");
    for st in root.descendants().filter(|n| n.tag_name().name() == "StyleSheet") {
        docxml.push_str("<StyleSheet");
        for a in ["ID", "NameU", "Name", "LineStyle", "FillStyle", "TextStyle"] {
            if let Some(v) = st.attribute(a) {
                let _ = write!(docxml, " {a}=\"{}\"", esc(v));
            }
        }
        docxml.push('>');
        ctx.sections(&mut docxml, st);
        docxml.push_str("</StyleSheet>");
    }
    docxml.push_str("</StyleSheets></VisioDocument>");
    let mut doc_rels = vec![("rId1".to_string(), format!("{VISIO_REL}pages"), "pages/pages.xml".to_string())];

    // Masters.
    let masters: Vec<_> = root.descendants().filter(|n| n.tag_name().name() == "Master").collect();
    if !masters.is_empty() {
        let mut list = format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><Masters {NS}>");
        let mut list_rels = Vec::new();
        for (i, m) in masters.iter().enumerate() {
            let rid = format!("rId{}", i + 1);
            let _ = write!(
                list,
                "<Master ID=\"{}\" NameU=\"{}\" Name=\"{}\"{}><Rel r:id=\"{rid}\"/></Master>",
                m.attribute("ID").unwrap_or("0"),
                esc(m.attribute("NameU").or(m.attribute("Name")).unwrap_or("Shape")),
                esc(m.attribute("Name").or(m.attribute("NameU")).unwrap_or("Shape")),
                if m.attribute("Hidden") == Some("1") { " Hidden=\"1\"" } else { "" }
            );
            list_rels.push((rid, format!("{VISIO_REL}master"), format!("master{}.xml", i + 1)));
            let (xml, rels) = ctx.contents("MasterContents", *m);
            files.push((format!("visio/masters/master{}.xml", i + 1), xml.into_bytes()));
            if !rels.is_empty() {
                let r: Vec<_> = rels.into_iter().map(|(id, f)| (id, IMAGE_REL.to_string(), format!("../media/{f}"))).collect();
                files.push((format!("visio/masters/_rels/master{}.xml.rels", i + 1), rels_xml(&r).into_bytes()));
            }
        }
        list.push_str("</Masters>");
        files.push(("visio/masters/masters.xml".into(), list.into_bytes()));
        files.push(("visio/masters/_rels/masters.xml.rels".into(), rels_xml(&list_rels).into_bytes()));
        doc_rels.push(("rId2".into(), format!("{VISIO_REL}masters"), "masters/masters.xml".into()));
    }

    // Pages.
    let mut pages = format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><Pages {NS}>");
    let mut page_rels = Vec::new();
    let page_nodes: Vec<_> = root.descendants().filter(|n| n.tag_name().name() == "Page").collect();
    for (i, p) in page_nodes.iter().enumerate() {
        let rid = format!("rId{}", i + 1);
        let _ = write!(pages, "<Page ID=\"{}\" NameU=\"{}\" Name=\"{}\"><PageSheet>", p.attribute("ID").unwrap_or("0"), esc(p.attribute("NameU").or(p.attribute("Name")).unwrap_or("Page")), esc(p.attribute("Name").or(p.attribute("NameU")).unwrap_or("Page")));
        if let Some(ps) = p.children().find(|c| c.tag_name().name() == "PageSheet") {
            ctx.sections(&mut pages, ps);
        }
        let _ = write!(pages, "</PageSheet><Rel r:id=\"{rid}\"/></Page>");
        page_rels.push((rid, format!("{VISIO_REL}page"), format!("page{}.xml", i + 1)));
        let (xml, rels) = ctx.contents("PageContents", *p);
        files.push((format!("visio/pages/page{}.xml", i + 1), xml.into_bytes()));
        if !rels.is_empty() {
            let r: Vec<_> = rels.into_iter().map(|(id, f)| (id, IMAGE_REL.to_string(), format!("../media/{f}"))).collect();
            files.push((format!("visio/pages/_rels/page{}.xml.rels", i + 1), rels_xml(&r).into_bytes()));
        }
    }
    pages.push_str("</Pages>");
    files.push(("visio/pages/pages.xml".into(), pages.into_bytes()));
    files.push(("visio/pages/_rels/pages.xml.rels".into(), rels_xml(&page_rels).into_bytes()));
    files.push(("visio/document.xml".into(), docxml.into_bytes()));
    files.push(("visio/_rels/document.xml.rels".into(), rels_xml(&doc_rels).into_bytes()));
    files.push(("_rels/.rels".into(), rels_xml(&[("rId1".into(), format!("{VISIO_REL}document"), "visio/document.xml".into())]).into_bytes()));
    for (name, bytes) in std::mem::take(&mut ctx.media) {
        files.push((format!("visio/media/{name}"), bytes));
    }

    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, data) in files {
            z.start_file(name, opts).map_err(|e| e.to_string())?;
            z.write_all(&data).map_err(|e| e.to_string())?;
        }
        z.finish().map_err(|e| e.to_string())?;
    }
    Ok(buf.into_inner())
}

#[cfg(test)]
mod tests {
    use crate::model::*;

    #[test]
    fn reads_a_visio_2003_xml_drawing() {
        let vdx = r##"<?xml version='1.0' encoding='utf-8' ?>
<VisioDocument xmlns='http://schemas.microsoft.com/visio/2003/core'>
 <Colors><ColorEntry IX='0' RGB='#000000'/><ColorEntry IX='24' RGB='#12AB34'/></Colors>
 <StyleSheets><StyleSheet ID='0' NameU='No Style'><Line><LineWeight>0.01</LineWeight><LineColor>0</LineColor><LinePattern>1</LinePattern></Line><Fill><FillForegnd>24</FillForegnd><FillPattern>1</FillPattern></Fill></StyleSheet></StyleSheets>
 <Masters><Master ID='2' NameU='Server box'><Shapes><Shape ID='5' Type='Shape' LineStyle='0' FillStyle='0'>
   <XForm><PinX>0.5</PinX><PinY>0.5</PinY><Width>1</Width><Height>1</Height></XForm>
   <Geom IX='0'><NoFill>0</NoFill><MoveTo IX='1'><X>0</X><Y>0</Y></MoveTo><LineTo IX='2'><X>1</X><Y>0</Y></LineTo><LineTo IX='3'><X>0.5</X><Y>1</Y></LineTo><LineTo IX='4'><X>0</X><Y>0</Y></LineTo></Geom>
 </Shape></Shapes></Master></Masters>
 <Pages><Page ID='0' NameU='Net'>
  <PageSheet><PageProps><PageWidth Unit='IN'>11</PageWidth><PageHeight>8.5</PageHeight></PageProps></PageSheet>
  <Shapes>
   <Shape ID='1' Master='2'><XForm><PinX>2</PinX><PinY>6</PinY></XForm><Text><cp IX='0'/>web01</Text>
     <Prop NameU='IP'><Value Unit='STR'>10.9.9.9</Value><Label>IP Address</Label></Prop></Shape>
   <Shape ID='2' Type='Shape' LineStyle='0' FillStyle='0'><XForm><PinX>6</PinX><PinY>6</PinY><Width>2</Width><Height>1</Height></XForm>
     <Geom IX='0'><MoveTo IX='1'><X>0</X><Y>0</Y></MoveTo><LineTo IX='2'><X>2</X><Y>0</Y></LineTo><LineTo IX='3'><X>2</X><Y>1</Y></LineTo><LineTo IX='4'><X>0</X><Y>1</Y></LineTo><LineTo IX='5'><X>0</X><Y>0</Y></LineTo></Geom><Text>db01</Text></Shape>
   <Shape ID='3' Type='Shape'><XForm1D><BeginX>2.5</BeginX><BeginY>6</BeginY><EndX>5</EndX><EndY>6</EndY></XForm1D><Line><EndArrow>4</EndArrow></Line></Shape>
  </Shapes>
  <Connects><Connect FromSheet='3' FromCell='BeginX' ToSheet='1' ToCell='PinX'/><Connect FromSheet='3' FromCell='EndX' ToSheet='2' ToCell='PinX'/></Connects>
 </Page></Pages>
</VisioDocument>"##;
        let vsdx = super::to_vsdx(vdx.as_bytes()).unwrap();
        let v = crate::vsdx_read::read_bytes(&vsdx).unwrap();
        let p = &v.doc.pages[0];
        assert_eq!(p.name, "Net");
        assert_eq!(p.shapes.len(), 2);
        let web = p.shapes.iter().find(|s| s.text == "web01").unwrap();
        assert_eq!(web.data[0].value, "10.9.9.9");
        assert!(web.paths.iter().any(|g| g.closed), "master geometry inherited");
        let db = p.shapes.iter().find(|s| s.text == "db01").unwrap();
        assert_eq!(db.kind, ShapeKind::Rectangle);
        assert_eq!(db.style.fill, eframe::egui::Color32::from_rgb(0x12, 0xAB, 0x34), "color from the file's own table");
        assert_eq!(p.connectors.len(), 1);
        assert!(matches!(p.connectors[0].to, End::Shape { .. }));
        assert_eq!(v.masters.len(), 1);
        assert_eq!(v.masters[0].name, "Server box");
    }
}
