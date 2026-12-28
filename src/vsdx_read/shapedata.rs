// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Shape data and layer membership.

use super::*;

/// Shape data (Visio "Property" rows), master values overridden by the instance.
pub(super) fn shape_data(v: &View) -> Vec<DataField> {
    let mut rows: Vec<(String, String, String)> = Vec::new();
    for src in [v.m, Some(v.r)].into_iter().flatten() {
        for sec in src.sections.iter().filter(|x| x.n == "Property" && !x.del) {
            for r in sec.rows.iter().filter(|r| !r.del) {
                let label = r.cells.get("Label").map(|c| c.v.trim_matches('"').to_string()).filter(|x| !x.is_empty());
                let value = r.cells.get("Value").map(|c| c.v.trim_matches('"').to_string());
                match rows.iter_mut().find(|x| x.0 == r.n) {
                    Some(x) => {
                        if let Some(val) = value {
                            x.2 = val;
                        }
                        if let Some(l) = label {
                            x.1 = l;
                        }
                    }
                    None => rows.push((r.n.clone(), label.unwrap_or_else(|| r.n.clone()), value.unwrap_or_default())),
                }
            }
        }
    }
    rows.into_iter().filter(|r| !r.1.is_empty()).map(|r| DataField { label: r.1, value: r.2 }).collect()
}

pub(super) fn layer_member(ctx: &Ctx, v: &View) -> Option<u32> {
    let c = ctx.cell(v, "LayerMember")?;
    c.v.split(';').next()?.trim().parse::<u32>().ok().map(|ix| ix + 1)
}
