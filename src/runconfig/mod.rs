// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Read pasted `show running-config` output (IOS, IOS-XE, NX-OS, ASA) for the topology builder:
//! interface names, descriptions, addresses and masks, VLANs, trunk / access mode and port-channel
//! membership, from one device or several pasted together. Links between devices are worked out
//! from interface descriptions that name the device at the other end, and from point-to-point
//! subnets two devices share; the VLAN and address data lands in the same fields that the
//! VLAN and IP views are generated from.

use crate::limits::{INTERFACE_NUMBER_MAX, INTERFACE_PREFIX_MIN, PORT_CHANNEL_MAX, PREFIX_MAX, VLAN_MAX, VLAN_MIN};
use crate::model::{DataField, LinkType};
use crate::topology::{Topology, canonical_port};
use crate::vlanview::{Mode, parse_vlans};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::net::Ipv4Addr;

mod vlanset;
mod iface;
mod reader;
mod link;
mod merge;

pub use vlanset::*;
pub use iface::*;
pub use reader::*;
pub use link::*;
pub use merge::*;

#[cfg(test)]
mod tests;
