//! One credit commissions a subdepartment (all geometry variants together).
//! A second credit buys its purpose-specific interior and trim.
use super::model::*;
use eyre::{Result, bail};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

struct Brief {
    designation: &'static str,
    style: &'static str,
    id: &'static str,
    // In order of funding priority, followed by preferred specialties.
    wings: &'static [(&'static str, &'static [&'static str])],
    paint: &'static str,
}

const BRIEFS: &[Brief] = &[
    Brief {
        id: "quarantine",
        designation: "Isolation Hospital",
        style: "sterile",
        paint: "medical-blue",
        wings: &[
            ("medical", &["ward", "treatment", "pharmacy", "exam"]),
            ("security", &["checkpoint", "brig"]),
            ("engineering", &["atmospherics", "power"]),
        ],
    },
    Brief {
        id: "freight",
        designation: "Freight Exchange",
        style: "industrial",
        paint: "cargo-brown",
        wings: &[
            ("logistics", &["warehouse", "sorting", "dispatch", "cargo"]),
            ("docking", &["customs", "berth", "control"]),
            ("security", &["checkpoint", "evidence"]),
        ],
    },
    Brief {
        id: "salvage",
        designation: "Reclamation Yard",
        style: "industrial",
        paint: "engineering-yellow",
        wings: &[
            (
                "engineering",
                &["workshop", "maintenance", "equipment", "power"],
            ),
            ("logistics", &["processing", "sorting"]),
            ("ai", &["robotics", "support"]),
        ],
    },
    Brief {
        id: "listening",
        designation: "Signal Observatory",
        style: "sterile",
        paint: "ai-cyan",
        wings: &[
            ("ai", &["monitoring", "satellite", "server-closet", "core"]),
            ("command", &["communications", "records"]),
            ("security", &["operations", "armory"]),
        ],
    },
    Brief {
        id: "customs",
        designation: "Inspection Post",
        style: "fortified",
        paint: "security-red",
        wings: &[
            (
                "security",
                &["checkpoint", "interrogation", "evidence", "brig"],
            ),
            ("docking", &["customs", "control"]),
            ("command", &["liaison", "archive"]),
        ],
    },
];

#[derive(Debug, Serialize)]
pub(crate) struct Funding {
    pub purpose: &'static str,
    pub designation: &'static str,
    pub style: &'static str,
    pub budget: u32,
    pub reserve: u32,
    pub departments: BTreeMap<String, BTreeMap<String, u32>>,
    pub area_targets: BTreeMap<u16, u32>,
    pub paint: &'static str,
}

impl Funding {
    pub fn upgraded(&self, room: &CatalogRoomWire) -> bool {
        self.departments
            .get(&room.department_id)
            .and_then(|roles| roles.get(&room.role))
            == Some(&2)
    }
}

pub(super) fn allocate(
    seed: u64,
    settings: &CatalogSettingsWire,
    catalog: &BTreeMap<u16, CatalogDepartmentWire>,
    depts: &mut [DepartmentRequest],
    expanded: bool,
) -> Result<Funding> {
    let brief = match &settings.purpose {
        Some(id) => BRIEFS
            .iter()
            .find(|b| b.id == id)
            .ok_or_else(|| eyre::eyre!("unknown station purpose {id}"))?,
        None => &BRIEFS[(seed % BRIEFS.len() as u64) as usize],
    };
    // Protect required roles and three distinct workflows per wing before
    // distributing discretionary credits by highest averages.
    let mut orders = Vec::new();
    let mut minimum = 0;
    for d in depts.iter() {
        let id = &catalog[&d.id].id;
        let focus = brief.wings.iter().position(|(name, _)| name == id);
        let preferences = focus.map_or(&[][..], |i| brief.wings[i].1);
        let required: BTreeSet<_> = d
            .room_types
            .iter()
            .filter(|r| r.min_count > 0)
            .map(|r| &r.name)
            .collect();
        let mut roles: Vec<_> = d
            .room_types
            .iter()
            .filter(|r| r.max_count > 0)
            .map(|r| r.name.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        roles.sort_by_key(|name| {
            let tie = name.bytes().fold(seed ^ u64::from(d.id), |n, c| {
                n.wrapping_mul(1099511628211) ^ u64::from(c)
            });
            (
                !required.contains(name),
                preferences
                    .iter()
                    .position(|r| r == name)
                    .unwrap_or(usize::MAX),
                tie ^ (tie >> 29),
            )
        });
        let base = required.len().max(3).min(roles.len());
        minimum += base as u32;
        let priority = focus.map_or(1, |i| [8, 5, 3][i]);
        orders.push((roles, base, priority, 0u32));
    }
    let budget = settings.budget.unwrap_or(
        minimum + 12 + (seed.wrapping_mul(0x9e3779b97f4a7c15).rotate_right(32) % 8) as u32,
    );
    if budget < minimum {
        bail!("station budget {budget} cannot cover {minimum} essential credits");
    }
    let mut reserve = budget - minimum;
    // Fund an additional workflow before optional upgrades whenever
    // the expanded floor plan and the station budget support it.
    if expanded {
        for (roles, base, _, _) in &mut orders {
            if reserve > 0 && *base < 4 && roles.len() >= 4 {
                *base += 1;
                reserve -= 1;
            }
        }
    }
    while reserve > 0 {
        let next = orders
            .iter_mut()
            .filter(|(roles, base, _, extra)| *base + (*extra as usize) < 2 * roles.len())
            .max_by_key(|(_, _, weight, extra)| *weight * 1000000u32 / (extra + 1));
        let Some((_, _, _, extra)) = next else { break };
        *extra += 1;
        reserve -= 1;
    }
    let mut departments = BTreeMap::new();
    let mut area_targets = BTreeMap::new();
    for (d, (roles, base, priority, extra)) in depts.iter_mut().zip(orders) {
        let credits = base + extra as usize;
        let enabled = (base + extra as usize / 2)
            .max(credits.div_ceil(2))
            .min(roles.len());
        let mut grants = BTreeMap::new();
        for (index, name) in roles.iter().take(enabled).enumerate() {
            grants.insert(name.clone(), 1 + u32::from(index < credits - enabled));
        }
        d.room_types.retain(|r| grants.contains_key(&r.name));
        d.room_types
            .sort_by_key(|r| roles.iter().position(|name| name == &r.name));
        d.weight = priority as u16;
        d.desired_area = d
            .minimum_area
            .saturating_add(extra * 4)
            .min(d.maximum_area.max(d.minimum_area));
        area_targets.insert(d.id, d.desired_area);
        departments.insert(catalog[&d.id].id.clone(), grants);
    }
    Ok(Funding {
        purpose: brief.id,
        designation: brief.designation,
        style: brief.style,
        budget,
        reserve,
        departments,
        area_targets,
        paint: brief.paint,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::station_layout::{
        decode_catalog, encode_plan, generate, generate_station_blueprint,
    };
    use serde_json::json;

    fn catalog(purpose: &str, budget: u32) -> String {
        let mut wings = Vec::new();
        let mut rooms = Vec::new();
        for (department, roles) in [
            (
                "command",
                &[
                    "reception",
                    "operations",
                    "communications",
                    "meeting",
                    "briefing",
                    "records",
                    "liaison",
                    "archive",
                ][..],
            ),
            (
                "ai",
                &[
                    "foyer",
                    "core",
                    "satellite",
                    "support",
                    "robotics",
                    "monitoring",
                    "secure-storage",
                    "server-closet",
                ][..],
            ),
            (
                "security",
                &[
                    "reception",
                    "operations",
                    "brig",
                    "armory",
                    "interrogation",
                    "evidence",
                    "locker-room",
                    "checkpoint",
                ][..],
            ),
            (
                "medical",
                &[
                    "reception",
                    "treatment",
                    "surgery",
                    "ward",
                    "pharmacy",
                    "recovery",
                    "storage",
                    "exam",
                ][..],
            ),
            (
                "engineering",
                &[
                    "foyer",
                    "power",
                    "atmospherics",
                    "workshop",
                    "equipment",
                    "maintenance",
                    "storage",
                    "tool-room",
                ][..],
            ),
            (
                "logistics",
                &[
                    "reception",
                    "cargo",
                    "processing",
                    "warehouse",
                    "dispatch",
                    "sorting",
                    "storage",
                    "inventory",
                ][..],
            ),
            (
                "docking",
                &[
                    "reception",
                    "control",
                    "berth",
                    "security",
                    "customs",
                    "lounge",
                    "equipment",
                    "supply",
                ][..],
            ),
        ] {
            wings.push(
                json!({"id":department,"definition_id":department,"name":department,"weight":1,
                "minimum_area":48,"maximum_area":80,"room_roles":roles}),
            );
            for (index, role) in roles.iter().enumerate() {
                for variant in ["full", "compact"] {
                    let id = format!("{department}-{variant}-{role}");
                    rooms.push(json!({"id":id,"department_id":department,"definition_id":id,"role":role,
                    "min_width":3,"max_width":11,"min_height":3,"max_height":11,
                    "min_count":u16::from(index==0 && variant=="full"),"max_count":3,
                    "min_entrances":1,"max_entrances":3,"content_area":if variant=="full"{21}else{9},
                    "minimum_usable_tiles":9,"min_short_side":2,"max_aspect_ratio_millis":6000,
                    "density_min_micros":250000,"density_max_micros":700000,
                    "circulation_min_micros":200000,"wall_utilization_micros":0,
                    "aesthetic_id":"industrial","fragments":[]}));
                }
            }
        }
        json!({"schema":"station.catalog","major":1,"minor":0,"catalog_hash":"fixture",
            "seed":"41","width":160,"height":160,"departments":wings,"rooms":rooms,
            "metadata":{"station_id":"test","name":"Test","architecture_style":"industrial",
                "faction_id":"research","security_tier":1,"size_class":"large"},
            "settings":{"purpose":purpose,"budget":budget,"candidate_count":24,"hull_thickness":1,
                "maintenance_width":2,"corridor_width":2,"room_jitter":3,"architecture_choices":["bent"]}}).to_string()
    }

    #[test]
    fn funding_bounds() {
        assert!(decode_catalog(&catalog("unknown", 40)).is_err());
        assert!(decode_catalog(&catalog("customs", 20)).is_err());
        for credits in [21, 22, 30, 41, 89, 112, 200] {
            let (_, mapping) = decode_catalog(&catalog("freight", credits)).unwrap();
            let f = &mapping.funding;
            assert_eq!(
                f.departments.values().flat_map(|g| g.values()).sum::<u32>() + f.reserve,
                credits
            );
            assert_eq!(f.reserve, credits.saturating_sub(112));
        }
    }
    #[test]
    fn automatic_purpose_and_budget() {
        let mut input: serde_json::Value = serde_json::from_str(&catalog("freight", 40)).unwrap();
        let settings = input["settings"].as_object_mut().unwrap();
        settings.remove("purpose");
        settings.remove("budget");
        for seed in 1..=5 {
            input["seed"] = json!(seed.to_string());
            let payload = input.to_string();
            let (request, mapping) = decode_catalog(&payload).unwrap();
            let (_, repeat) = decode_catalog(&payload).unwrap();
            let f = &mapping.funding;
            assert_eq!(
                serde_json::to_value(f).unwrap(),
                serde_json::to_value(&repeat.funding).unwrap()
            );
            assert!((33..=40).contains(&f.budget));
            assert!(f.departments.values().all(|roles| roles.len() >= 4));
            let layout = generate(&request).unwrap();
            let blueprint = generate_station_blueprint(layout, &mapping).unwrap();
            assert!(blueprint.rooms.iter().any(|r| r.authored_area.is_some()));
        }
    }

    #[test]
    fn funded_plans() {
        for brief in BRIEFS {
            let (request, mapping) = decode_catalog(&catalog(brief.id, 40)).unwrap();
            let f = &mapping.funding;
            let (lead, roles) = brief.wings[0];
            assert_eq!(f.departments[lead][roles[0]], 2);
            let layout = generate(&request).unwrap();
            let encoded = encode_plan(&layout, &mapping).unwrap();
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&encoded).unwrap()["funding"]["purpose"],
                brief.id
            );
            let blueprint = generate_station_blueprint(layout, &mapping).unwrap();
            if let Some(dir) = std::env::var_os("STATION_REVIEW_DIR") {
                let dir = std::path::PathBuf::from(dir);
                std::fs::write(
                    dir.join(format!("{}.json", brief.id)),
                    serde_json::to_vec(&blueprint).unwrap(),
                )
                .unwrap();
                let path = dir.join(format!("{}.png", brief.id));
                std::fs::write(
                    path,
                    crate::station_layout::render_blueprint_png(&blueprint, 7),
                )
                .unwrap();
            }
            let mut used = BTreeSet::new();
            let mut areas = 0;
            for room in &blueprint.rooms {
                let id = &mapping.departments[&room.department_id].id;
                let level = f.departments[id][&room.semantic_role];
                if level == 2 {
                    assert_eq!(room.accent_style, f.paint);
                }
                if let Some(area) = &room.authored_area {
                    assert!(used.insert(area));
                    assert_eq!(level, 2);
                    areas += 1;
                }
            }
            eprintln!(
                "{}: {areas} mapped areas in {} rooms",
                brief.id,
                blueprint.rooms.len()
            );
            assert!(areas > 0, "{}", brief.id);
        }
    }
}
