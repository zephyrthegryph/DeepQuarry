//! Occupied masks on a one-tile grid. All choices are deterministic, including tie breaks.
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::LazyLock,
};

type P = (i32, i32);
const DIR: [P; 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
fn add(a: P, b: P) -> P {
    (a.0 + b.0, a.1 + b.1)
}
fn sub(a: P, b: P) -> P {
    (a.0 - b.0, a.1 - b.1)
}
fn rot(mut p: P, r: usize) -> P {
    for _ in 0..r {
        p = (-p.1, p.0)
    }
    p
}
fn dir(d: P) -> u8 {
    match d {
        (1, 0) => 4,
        (-1, 0) => 8,
        (0, 1) => 1,
        _ => 2,
    }
}
fn rotate_dir(d: u8, r: usize) -> u8 {
    dir(rot(DIR.into_iter().find(|&p| dir(p) == d).unwrap(), r))
}

#[derive(Deserialize, Clone, Copy, Debug)]
struct Cell(&'static str, &'static str, &'static str, u8);
impl Cell {
    fn wall(&self) -> bool {
        matches!(self.0, "wall" | "glass")
    }
    fn clear(&self) -> bool {
        !self.wall() && matches!(self.2, "" | "door")
    }
    fn door(d: P) -> Self {
        Cell("steel_grid", "Threshold", "door", dir(d))
    }
}
type Grid = BTreeMap<P, Cell>;
#[derive(Deserialize)]
struct Scene {
    points: BTreeMap<String, P>,
    #[serde(bound(deserialize = "'de: 'static"))]
    cells: Vec<(P, Cell)>,
}
static SCENES: LazyLock<BTreeMap<String, Scene>> =
    LazyLock::new(|| serde_json::from_str(include_str!("workplaces.json")).unwrap());
struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((z ^ (z >> 31)) % n as u64) as usize
    }
    fn shuffle<T>(&mut self, x: &mut [T]) {
        for i in (1..x.len()).rev() {
            x.swap(i, self.roll(i + 1))
        }
    }
}
fn walk(g: &Grid, a: P, b: P, closed: Option<P>, pull: bool) -> Option<Vec<P>> {
    let start = (a, a);
    let mut prev = BTreeMap::from([(start, start)]);
    let mut q = VecDeque::from([start]);
    while let Some((p, load)) = q.pop_front() {
        if (if pull { load } else { p }) == b {
            let mut path = vec![p];
            let mut node = (p, load);
            while node != start {
                node = prev[&node];
                path.push(node.0)
            }
            path.reverse();
            return Some(path);
        }
        for d in DIR {
            let t = add(p, d);
            if t == load || Some(t) == closed || !g.get(&t).is_some_and(Cell::clear) {
                continue;
            }
            let next = (t, if pull { p } else { t });
            if let std::collections::btree_map::Entry::Vacant(v) = prev.entry(next) {
                v.insert((p, load));
                q.push_back(next);
            }
        }
    }
    None
}
// A reachable room can still have a useless door if a crate seals one approach.
fn approaches_open(g: &Grid, outer: P) -> bool {
    g.iter().all(|(&p, c)| {
        if c.2 != "door" {
            return true;
        }
        let axis = if c.3 <= 2 { DIR[1] } else { DIR[0] };
        [add(p, axis), sub(p, axis)]
            .iter()
            .all(|side| g.get(side).map_or(p == outer, Cell::clear))
    })
}
fn reach(g: &Grid, a: P, closed: P) -> bool {
    let mut q = VecDeque::from([a]);
    let mut seen = BTreeSet::from([a]);
    while let Some(p) = q.pop_front() {
        for d in DIR {
            let t = add(p, d);
            if t != closed && g.get(&t).is_some_and(Cell::clear) && seen.insert(t) {
                q.push_back(t)
            }
        }
    }
    g.iter().all(|(&p, c)| {
        p == closed
            || c.wall()
            || seen.contains(&p)
            || (!c.clear() && DIR.iter().any(|&d| seen.contains(&add(p, d))))
    })
}
fn bounds(g: &Grid) -> (P, P) {
    g.keys()
        .fold(((999, 999), (-999, -999)), |((l, b), (r, t)), &(x, y)| {
            ((l.min(x), b.min(y)), (r.max(x), t.max(y)))
        })
}
fn sockets(g: &Grid) -> Vec<(P, usize)> {
    let mut v = vec![];
    for (&p, c) in g {
        if c.0 != "wall" {
            continue;
        }
        for (r, d) in DIR.into_iter().enumerate() {
            let side = rot(d, 1);
            if g.get(&sub(p, d))
                .is_some_and(|x| x.clear() && x.2.is_empty() && x.0 != "grate")
                && !g.contains_key(&add(p, d))
                && [add(p, side), sub(p, side)]
                    .iter()
                    .all(|t| g.get(t).is_some_and(Cell::wall))
            {
                v.push((p, r))
            }
        }
    }
    v
}
// Join two existing frontages only if the link saves a substantial walk.
// Protect private branches and the void that gives each workplace its shape.
fn bypass(g: &mut Grid, keep: &BTreeSet<P>, rng: &mut Dice) -> usize {
    let mut ports = sockets(g);
    rng.shuffle(&mut ports);
    let pairs: BTreeSet<_> = ports.iter().copied().collect();
    for (p, r) in ports {
        let d = DIR[r];
        let side = rot(d, 1);
        let start = sub(p, d);
        for dist in 2..=9 {
            let end = add(p, (dist * d.0, dist * d.1));
            if !pairs.contains(&(end, (r + 2) % 4)) {
                continue;
            }
            let target = add(end, d);
            if g[&start].1 == g[&target].1
                || [start, target].iter().any(|k| {
                    matches!(
                        g[k].1,
                        "Archive"
                            | "Vault"
                            | "Evidence"
                            | "Isolation"
                            | "Intercept"
                            | "Ward"
                            | "Plant"
                            | "Transfer"
                            | "Airlock"
                            | "Arrival"
                            | "Lift"
                            | "Ambulance"
                            | "Berth"
                            | "Loading"
                            | "Pressurization"
                            | "Recorders"
                            | "Listening"
                            | "Link"
                    )
                })
            {
                continue;
            }
            let mut link = Grid::new();
            for i in 1..dist {
                let mid = add(p, (i * d.0, i * d.1));
                link.insert(mid, Cell("steel_ridged", "Bypass", "", 2));
                for wall in [add(mid, side), sub(mid, side)] {
                    link.insert(
                        wall,
                        Cell(if i % 2 == 1 { "glass" } else { "wall" }, "", "", 2),
                    );
                }
            }
            if link.keys().any(|k| keep.contains(k) || g.contains_key(k)) {
                continue;
            }
            if walk(g, start, target, None, false)
                .is_some_and(|path| path.len() > dist as usize + 10)
            {
                g.extend(link);
                g.insert(p, Cell::door(d));
                g.insert(end, Cell::door(d));
                return dist as usize;
            }
        }
    }
    0
}
// A bridge owns its full cross-section. Never carve through an occupied mask.
fn extend(
    g: &mut Grid,
    scene: &Scene,
    key: &str,
    rng: &mut Dice,
    exclusion: &BTreeSet<P>,
) -> Option<usize> {
    let mut ports = sockets(g);
    rng.shuffle(&mut ports);
    ports.retain(|&(p, r)| {
        let room = g[&sub(p, DIR[r])].1;
        match room {
            "Hospice" | "Isolation" | "Pathology" | "Evidence" | "Intercept" | "DryStores"
            | "Plant" | "Transfer" | "Airlock" | "Ambulance" | "Berth" | "Arrival" | "Loading"
            | "Lift" | "Pressurization" | "Link" | "Barracks" | "Cleanroom" | "Aftercare"
            | "Orchard" | "Auction" | "Signals" => false,
            "Recorders" | "Vault" | "Archive" | "Listening" => key == "Signals",
            "Ward" | "Recovery" | "Surgery" | "Garden" => {
                matches!(key, "Aftercare" | "Cleanroom" | "Orchard")
            }
            _ => true,
        }
    });
    ports.sort_by_key(|&(p, r)| g[&sub(p, DIR[r])].1 != "Concourse");
    let mut distances = [0, 2, 3, 5, 7];
    rng.shuffle(&mut distances);
    for gap in distances {
        for &(p, r) in ports.iter().take(64) {
            let d = DIR[r];
            let side = rot(d, 1);
            let end = add(p, (gap * d.0, gap * d.1));
            let at = |t| add(end, rot(sub(t, scene.points["outer"]), r));
            if scene.cells.iter().any(|(t, c)| {
                let u = at(*t);
                exclusion.contains(&u)
                    || g.get(&u)
                        .is_some_and(|old| c.0 != "wall" || old.0 != "wall")
            }) {
                continue;
            }
            let mut bridge = Grid::new();
            for i in 1..gap {
                let k = add(p, (i * d.0, i * d.1));
                bridge.insert(k, Cell("techmaint", "Link", "", 2));
                for w in [add(k, side), sub(k, side)] {
                    bridge.insert(
                        w,
                        Cell(if i % 3 == 1 { "glass" } else { "wall" }, "", "", 2),
                    );
                }
            }
            if bridge
                .keys()
                .any(|t| g.contains_key(t) || exclusion.contains(t))
            {
                continue;
            }
            let mut extra = None;
            for (t, c) in &scene.cells {
                let u = at(*t);
                if u != p && g.contains_key(&u) && (u.0 - p.0).abs() + (u.1 - p.1).abs() > 3 {
                    for n in DIR {
                        if g.get(&sub(u, n))
                            .is_some_and(|v| v.clear() && v.2.is_empty())
                            && scene
                                .cells
                                .iter()
                                .any(|(q, v)| at(*q) == add(u, n) && v.clear() && v.2.is_empty())
                        {
                            extra = Some((u, n));
                        }
                    }
                }
                g.insert(u, Cell(c.0, c.1, c.2, rotate_dir(c.3, r)));
            }
            if let Some((u, n)) = extra {
                g.insert(u, Cell::door(n));
            }
            g.extend(bridge);
            g.insert(p, Cell::door(d));
            g.insert(end, Cell::door(d));
            return Some(gap as usize);
        }
    }
    None
}
// Thruster clearance determines how a visiting crew transfers between vessels.
// A lateral port protects the inner lock from the direct approach line.
// A station has a common structural datum at the bulkhead between the
// public terminal and the principal. Local x runs outboard, y runs port.
fn terminal(
    g: &mut Grid,
    marks: &mut BTreeMap<String, P>,
    profile: u64,
    deck: u64,
    kind: &str,
    service: &str,
) -> usize {
    let origin = marks["outer"];
    let v = sub(origin, marks["entry"]);
    let outward = (v.0.signum(), v.1.signum());
    let style = ((profile / 3 + profile) % 5) as i32;
    let side = rot(outward, if profile % 2 == 0 { 1 } else { 3 });
    let hull = origin;
    let origin = add(hull, (8 * outward.0, 8 * outward.1));
    let turn = (0..4)
        .find(|&n| rot(outward, n) == rot((1, 0), profile as usize % 4))
        .unwrap();
    let at = |x: i32, y: i32| {
        add(
            origin,
            (x * outward.0 + y * side.0, x * outward.1 + y * side.1),
        )
    };
    let dept = match service {
        "inn" => "Inn",
        "foundry" => "Assay office",
        "workshop" => "Workshop",
        "armory" => "Outfitter",
        "canteen" => "Canteen",
        "fuel" => "Fuel exchange",
        "power" => "Power exchange",
        "clinic" => "Dispensary",
        _ => match kind {
            "clinic" => "Dispensary",
            "yard" => "Fuel exchange",
            _ => "Power exchange",
        },
    };
    let width = 14 + style;
    // The stack has one structural frame. The public shafts, inspection
    // gallery and utility chase never move when the tenant changes.
    let wall = Cell("wall", "", "", 2);
    let pane = Cell("glass", "", "", 2);
    let service_floor = Cell("techmaint", "Maintenance", "", 2);
    for x in -7..=0 {
        for y in -2i32..=2 {
            let tile = if y.abs() == 2 || (x == -4 && y != 0) {
                if y == 2 && x != -4 { pane } else { wall }
            } else {
                Cell("steel_ridged", "Transfer", "", 2)
            };
            g.insert(at(x, y), tile);
        }
    }
    g.insert(hull, Cell::door(outward));
    marks.insert("inner_checkpoint".into(), marks["shutter"]);
    marks.insert("shutter".into(), at(-4, 0));
    g.insert(at(-4, 0), Cell::door(outward));
    marks.insert("via".into(), at(-7, -5));
    // A dogleg keeps the service entrance out of sight of the guard post.
    let bottom = -8 - style % 3;
    let hatch = width - 4;
    for y in bottom..=-3 {
        for x in -8..=-6 {
            g.entry(at(x, y)).or_insert(wall);
        }
        g.insert(at(-7, y), service_floor);
    }
    for x in -8..=hatch + 1 {
        for y in bottom - 1..=bottom + 1 {
            g.entry(at(x, y)).or_insert(wall);
        }
        if x >= -7 && x <= hatch {
            g.insert(at(x, bottom), service_floor);
        }
    }
    for y in bottom..=-7 {
        for x in hatch - 1..=hatch + 1 {
            g.entry(at(x, y)).or_insert(wall);
        }
        g.insert(at(hatch, y), service_floor);
    }
    g.insert(at(-7, -2), Cell::door(side));
    g.insert(
        at(-3, 1),
        Cell("steel_ridged", "Transfer", "reinforced_table", 2),
    );
    for x in 0..=width {
        for y in -6..=6 {
            let p = at(x, y);
            if x == 0 && g.contains_key(&p) {
                continue;
            }
            let c = if x == 0 || x == width || y.abs() == 6 {
                Cell(
                    if y.abs() == 6 && (x == 4 || x == 5 || x == 10 || x == 11) {
                        "glass"
                    } else {
                        "wall"
                    },
                    "",
                    "",
                    2,
                )
            } else if y.abs() == 2 {
                if x == 3 || x == width - 3 {
                    Cell::door(side)
                } else {
                    Cell(
                        if (5..9).contains(&x) { "glass" } else { "wall" },
                        "",
                        "",
                        2,
                    )
                }
            } else if y > 2 {
                Cell(
                    if dept == "Canteen" {
                        "wood"
                    } else {
                        "tiled/neutral"
                    },
                    dept,
                    "",
                    2,
                )
            } else if y < -2 {
                Cell("steel_ridged", "Transfer bay", "", 2)
            } else {
                Cell("steel_grid", "Transfer", "", 2)
            };
            g.insert(p, c);
        }
    }
    g.insert(origin, Cell::door(outward));
    g.insert(at(width, 0), Cell::door(outward));
    for (id, x, y) in [
        ("outer", width, 0),
        ("entry", width - 1, 0),
        ("freight", width - 3, -4),
        ("ladder", 3, -4),
        ("bulkhead", 0, 0),
        ("clerk", 7, 5),
        ("register", 7, 4),
        ("guard", -2, 1),
        ("worker", 5, -4),
        ("customer", 7, 3),
    ] {
        marks.insert(id.into(), at(x, y));
    }
    let mut put = |x, y, key| {
        g.get_mut(&at(x, y)).unwrap().2 = key;
    };
    put(1, 1, "plant");
    put(width - 1, -1, "plant");
    put(1, 5, "shelf");
    // Leave a clear working face for the corner shelf.
    put(2, 4, "plant");
    put(width - 1, 5, "water_cooler");
    for (name, x) in [("display1", 6), ("display2", 8), ("display3", 9)] {
        marks.insert(name.into(), at(x, 4));
    }
    put(6, 4, "sales_case");
    put(8, 4, "sales_case");
    put(9, 4, "sales_case");
    put(1, -5, "equipment_recharger");
    put(1, -3, "air_canister");
    put(7, -5, "shelf");
    put(8, -5, "shelf");
    marks.insert("warehouse".into(), at(width - 1, -5));
    put(width - 1, -5, "stockroom");
    put(width - 1, -3, "pallet");
    let kit = match dept {
        "Inn" => ["microwave", "sink", "coffee_vendor"],
        "Workshop" => ["autolathe", "tool_vendor", "equipment_recharger"],
        "Assay office" => ["reagent_grinder", "chem_master", "reinforced_table"],
        "Outfitter" => [
            "armory_autolathe",
            "equipment_recharger",
            "security_console",
        ],
        "Canteen" => ["microwave", "fridge", "coffee_vendor"],
        "Dispensary" => ["medical_locker", "sink", "medical_console"],
        "Fuel exchange" => ["air_canister", "engineering_vendor", "equipment_recharger"],
        _ => ["power_monitor", "equipment_recharger", "engineering_vendor"],
    };
    put(4, 5, kit[0]);
    put(width - 2, 5, kit[1]);
    put(width - 1, 3, kit[2]);
    if deck > 1 {
        put(6, -5, "filing_cabinet");
    }
    // Keep the entire front aisle open. Fit a sit-down booth, a triage
    // station, a bottle cart or a charging bench alongside the sales cases.
    match dept {
        "Canteen" | "Dispensary" => {
            put(
                width - 4,
                4,
                if dept == "Canteen" {
                    "visitor_bench"
                } else {
                    "chair"
                },
            );
            put(width - 3, 4, "table");
            g.get_mut(&at(width - 4, 4)).unwrap().3 = dir(outward);
        }
        "Fuel exchange" => {
            put(5, 5, "air_canister");
            put(width - 3, 4, "freight_cart");
        }
        _ => {
            put(10, 5, "equipment_recharger");
            put(11, 5, "reinforced_table");
        }
    }
    g.insert(at(hatch, -6), Cell::door(side));
    // Each builder offers a different public frontage and seating plan.
    // Move the entire sales island with the clerk and all display anchors.
    let shift = style - 1;
    for x in 6..=9 {
        g.get_mut(&at(x, 4)).unwrap().2 = "";
    }
    for (name, x, y) in [
        ("display1", 6, 4),
        ("display2", 8, 4),
        ("display3", 9, 4),
        ("customer", 7, 3),
        ("register", 7, 4),
        ("clerk", 7, 5),
    ] {
        marks.insert(name.into(), at(x + shift, y));
        if name.starts_with("display") {
            g.get_mut(&at(x + shift, y)).unwrap().2 = "sales_case";
        }
    }
    let alcove = match style {
        0 => (1, 6, 9),
        1 => (width - 6, width - 1, 10),
        2 => (3, width - 3, 9),
        3 => (1, 8, 11),
        _ => (4, width - 1, 10),
    };
    let (left, right, top) = if dept == "Inn" {
        (1, width - 1, 11)
    } else {
        alcove
    };
    for x in left..=right {
        for y in 6..=top {
            let c = if x == left || x == right || y == top {
                if y == top && x != left && x != right {
                    pane
                } else {
                    wall
                }
            } else if y == 6 {
                if x == left + 2 || x == right - 2 {
                    Cell::door(side)
                } else {
                    wall
                }
            } else {
                Cell(
                    if style % 2 == 0 {
                        "wood"
                    } else {
                        "tiled/neutral"
                    },
                    "Visitor lounge",
                    "",
                    2,
                )
            };
            if c.2 == "door" {
                g.get_mut(&at(x, 5)).unwrap().2 = "";
            }
            g.insert(at(x, y), c);
        }
    }
    if dept == "Inn" {
        // Two sleeping rooms with separate entrances and shared guest services.
        for x in left + 1..right {
            for y in 7..top {
                let c = if x == width / 2 {
                    wall
                } else {
                    let fixture = match (x, y) {
                        (_, 10) if x == left + 1 || x == right - 1 => "guest_bed",
                        (_, 9) if x == left + 1 || x == right - 1 => "table",
                        (_, 10) if x == width / 2 - 1 || x == width / 2 + 1 => "plant",
                        (_, 7) if x == width / 2 - 1 || x == width / 2 + 1 => "guest_locker",
                        _ => "",
                    };
                    Cell(
                        if y == 8 { "carpet" } else { "wood" },
                        "Guest cabin",
                        fixture,
                        dir(rot(side, 2)),
                    )
                };
                g.insert(at(x, y), c);
            }
        }
    }
    // Stock and circulation follow the tenant. A pharmacy has two
    // consultation cubicles, the canteen opens onto the concourse, and
    // the freight operator has a divided loading floor with a through aisle.
    match dept {
        "Canteen" => {
            for x in 2..width - 1 {
                g.insert(at(x, 2), Cell("wood", dept, "", 2));
            }
            for x in [4, width - 5] {
                g.insert(at(x, 1), Cell("wood", dept, "table", 2));
                g.insert(at(x, 2), Cell("wood", dept, "chair", dir(rot(side, 2))));
                g.insert(
                    at(x + 1, 1),
                    Cell("wood", dept, "chair", dir(rot(outward, 2))),
                );
            }
        }
        "Dispensary" => {
            g.insert(at(7 + shift, 2), Cell::door(side));
            for x in [4, width - 5] {
                g.insert(at(x, 3), pane);
            }
            g.insert(
                at(2, 1),
                Cell("tiled/neutral", dept, "visitor_bench", dir(rot(side, 2))),
            );
        }
        "Fuel exchange" => {
            for x in 4..width - 3 {
                g.insert(at(x, -2), Cell("steel_ridged", "Transfer bay", "", 2));
            }
            for x in [5, 6, width - 5] {
                g.insert(
                    at(x, -2),
                    Cell(
                        "steel_ridged",
                        "Transfer bay",
                        if x == 6 { "freight_cart" } else { "pallet" },
                        2,
                    ),
                );
            }
        }
        _ => {
            for x in 5..width - 4 {
                g.insert(at(x, 2), Cell("tiled/neutral", dept, "", 2));
            }
            for x in [5, width - 5] {
                g.insert(
                    at(x, 1),
                    Cell("tiled/neutral", dept, "equipment_recharger", 2),
                );
                g.insert(at(x, 2), Cell("tiled/neutral", dept, "reinforced_table", 2));
            }
        }
    }
    // Stackable repair bays break up the long return crawl. None of
    // the lockers or workbenches obstruct its single clear walking lane.
    for x in [0, hatch - 5] {
        for i in -2i32..=2 {
            for j in 1..=4 {
                let tile = if i.abs() == 2 || j == 4 {
                    wall
                } else if j == 1 {
                    if i == 0 { Cell::door(side) } else { wall }
                } else {
                    Cell(
                        "techmaint",
                        "Maintenance",
                        match (i, j) {
                            (-1, 3) => "shelf",
                            (1, 3) => {
                                if x == 0 {
                                    "equipment_recharger"
                                } else {
                                    "reinforced_table"
                                }
                            }
                            _ => "",
                        },
                        2,
                    )
                };
                g.insert(at(x + i, bottom - j), tile);
            }
        }
    }
    // The two leaves enclose three tiles of actual air. The ship meets
    // the outside face, never the interior visitor spawn.
    for x in width + 1..=width + 4 {
        for y in -1..=1 {
            let tile = if y != 0 {
                if x == width + 2 { pane } else { wall }
            } else if x == width + 4 {
                Cell::door(outward)
            } else {
                Cell("steel_ridged", "Airlock", "", 2)
            };
            g.insert(at(x, y), tile);
        }
    }
    marks.insert("inner".into(), at(width, 0));
    marks.insert("outer".into(), at(width + 4, 0));
    marks.insert("entry".into(), at(width + 3, 0));
    marks.insert("lounge".into(), at(left + 2, 7));
    marks.insert("inspection".into(), at(-5, 1));
    marks.insert("service_hatch".into(), at(hatch, -6));
    turn
}

fn arrival(g: &mut Grid, marks: &mut BTreeMap<String, P>, seed: u32, kind: &str) -> P {
    let origin = marks["outer"];
    let (x, y) = sub(origin, marks["entry"]);
    let forward = (x.signum(), y.signum());
    let mut dice = Dice(u64::from(seed) ^ 0x55a344);
    let side = rot(forward, if dice.roll(2) == 0 { 1 } else { 3 });
    let depth = 3 + dice.roll(4) as i32;
    let width = if kind == "yard" {
        4
    } else {
        2 + dice.roll(3) as i32
    };
    let point = |x: i32, y: i32| {
        add(
            origin,
            (x * forward.0 + y * side.0, x * forward.1 + y * side.1),
        )
    };
    g.insert(origin, Cell::door(forward));
    if dice.roll(4) == 0 {
        return forward;
    }
    let lateral = dice.roll(2) == 0;
    let door = if lateral {
        point(depth - 1, width)
    } else {
        point(depth, 1)
    };
    let normal = if lateral { side } else { forward };
    let mut lock = Grid::new();
    for x in 0..=depth {
        for y in -2..=width {
            let p = point(x, y);
            if g.contains_key(&p) {
                if x == 0 && (p == origin || g[&p].0 == "wall") {
                    continue;
                }
                return forward;
            }
            let tile = if x == 0 || y == -2 || y == width || x == depth {
                Cell(
                    if y == -2 && x > 0 && x < depth {
                        "glass"
                    } else {
                        "wall"
                    },
                    "",
                    "",
                    2,
                )
            } else if y == -1 && x == 1 {
                Cell("steel_grid", "Transfer", "internals_crate", 2)
            } else if y == width - 1 && x == 1 && width > 2 {
                Cell(
                    "steel_grid",
                    "Transfer",
                    match kind {
                        "clinic" => "medical_locker",
                        "yard" => "pallet",
                        _ => "supply_crate",
                    },
                    2,
                )
            } else {
                Cell(
                    if y == 0 { "steel_ridged" } else { "steel_grid" },
                    "Transfer",
                    "",
                    2,
                )
            };
            lock.insert(p, tile);
        }
    }
    // A side berth has a recessed transfer threshold. Carry a sealed
    // neck past the hull so the shuttle can approach parallel to the lock.
    let door = if lateral {
        let next = add(door, normal);
        for p in [sub(next, forward), add(next, forward)] {
            if g.contains_key(&p) {
                return forward;
            }
            lock.insert(p, Cell("wall", "", "", 2));
        }
        if g.contains_key(&next) {
            return forward;
        }
        lock.insert(door, Cell("steel_grid", "Transfer", "", 2));
        next
    } else {
        door
    };
    g.extend(lock);
    g.insert(door, Cell::door(normal));
    marks.insert("entry".into(), sub(door, normal));
    marks.insert("outer".into(), door);
    normal
}
fn owner(c: &Cell) -> &'static str {
    match c.1 {
        "Plant" | "Breakers" => "engineering",
        "Ward" | "Nurses" | "Garden" | "Dispensary" | "Aftercare" | "Cleanroom" | "Triage"
        | "Recovery" | "Surgery" | "Pharmacy" | "Orchard" | "Pathology" | "Hospice"
        | "Isolation" => "medical",
        "Vault" | "Listening" | "Archive" | "Recorders" | "Signals" | "Switchboard"
        | "Intercept" | "Evidence" => "ai",
        "Auction" | "Office" => "command",
        "Strip bench" | "Hot cell" | "Outbound" | "Dock floor" | "Sorting" | "Repair"
        | "Bonded" | "Fabrication" | "Parts" | "Clamp" | "Rigging" | "DryStores" | "Casting"
        | "Salvage" | "Inspection" => "logistics",
        _ => "docking",
    }
}
// Trace a service route through the empty band around the pressure hull. New
// walls may share solid hull, never windows, floors, the EVA span or the berth.
fn service_walk(
    g: &mut Grid,
    keep: &BTreeSet<P>,
    rng: &mut Dice,
    w: i32,
    h: i32,
    turn: usize,
    perimeter: bool,
) -> usize {
    let mut ports = sockets(g);
    ports.retain(|&(p, r)| {
        if perimeter {
            // Branch only from an existing maintenance route. This gives
            // bypasses between corridors without punching through secure rooms.
            return g[&sub(p, DIR[r])].1 == "Maintenance";
        }
        !matches!(
            g[&sub(p, DIR[r])].1,
            "Vault"
                | "Evidence"
                | "Archive"
                | "Isolation"
                | "Ward"
                | "Surgery"
                | "Transfer"
                | "Plant"
                | "Link"
                | "Bypass"
                | "Maintenance"
                | "Airlock"
                | "Berth"
                | "Ambulance"
                | "Arrival"
                | "Loading"
                | "Lift"
                | "Pressurization"
        )
    });
    rng.shuffle(&mut ports);
    let mut band = BTreeSet::new();
    for (&p, c) in g.iter() {
        if c.0 != "wall" {
            continue;
        }
        for d in DIR {
            if g.contains_key(&add(p, d)) {
                continue;
            }
            for i in 1..=4 {
                let t = add(p, (i * d.0, i * d.1));
                for j in -2..=2 {
                    band.insert(add(t, (j * d.1, j * d.0)));
                }
            }
        }
    }
    band.retain(|&p| {
        !g.contains_key(&p)
            && (-1..=1).all(|i| {
                (-1..=1).all(|j| {
                    let q = add(p, (i, j));
                    !keep.contains(&q) && g.get(&q).is_none_or(|c| c.0 == "wall")
                })
            })
    });
    ports.retain(|&(p, r)| band.contains(&add(p, DIR[r])));
    let mut best = None;
    let mut score = 0;
    for (attempt, &(p, r)) in ports.iter().enumerate() {
        if attempt >= 18 && best.is_some() {
            break;
        }
        let start = add(p, DIR[r]);
        let mut prev = BTreeMap::from([(start, start)]);
        let mut queue = VecDeque::from([(start, 1)]);
        while let Some((x, n)) = queue.pop_front() {
            if n >= (if perimeter { 78 } else { 54 }) {
                continue;
            }
            for d in DIR {
                let y = add(x, d);
                if band.contains(&y) && !prev.contains_key(&y) {
                    prev.insert(y, x);
                    queue.push_back((y, n + 1));
                }
            }
        }
        for &(q, s) in &ports {
            let end = add(q, DIR[s]);
            if p == q || !prev.contains_key(&end) {
                continue;
            }
            let mut path = vec![end];
            while *path.last().unwrap() != start {
                path.push(prev[path.last().unwrap()]);
            }
            // An outlying single room can still have its own hull inspection
            // route. Prefer connecting two different departments whenever possible.
            let same = g[&sub(p, DIR[r])].1 == g[&sub(q, DIR[s])].1;
            if path.len() < 6 || (same && (path.len() < 9 || r == s)) {
                continue;
            }
            if perimeter && path.len() < 24 {
                continue;
            }
            let bends = path
                .windows(3)
                .filter(|triple| sub(triple[1], triple[0]) != sub(triple[2], triple[1]))
                .count();
            let value = path.len().min(if perimeter { 66 } else { 44 }) * 2
                + bends.min(10) * 3
                + usize::from(r != s) * 10
                + if same { 0 } else { 60 + rng.roll(6) };
            if value > score {
                score = value;
                best = Some((p, r, q, s, path));
            }
        }
    }
    let Some((p, r, q, s, path)) = best else {
        return 0;
    };
    let mut walls = BTreeSet::new();
    for &x in &path {
        for i in -1..=1 {
            for j in -1..=1 {
                walls.insert(add(x, (i, j)));
            }
        }
    }
    let ((l, b), (u, t)) = bounds(g);
    if walls.iter().any(|&(x, y)| {
        let (dx, dy) = rot((u.max(x) - l.min(x), t.max(y) - b.min(y)), turn);
        dx.abs() + 5 > w || dy.abs() + 5 > h
    }) {
        return 0;
    }
    for x in walls {
        g.entry(x).or_insert(Cell("wall", "", "", 2));
    }
    for &x in &path {
        g.insert(x, Cell("techmaint", "Maintenance", "", 2));
    }
    g.insert(p, Cell::door(DIR[r]));
    g.insert(q, Cell::door(DIR[s]));
    path.len()
}
const SERVICE_PLANS: [[&str; 8]; 8] = [
    [
        "#D#####D#",
        "#...#...#",
        "###.#.###",
        "#A#...#B#",
        "#..#.#..#",
        "#.......#",
        "#T#####S#",
        "#########",
    ],
    [
        "#D#####D#",
        "#..#A#..#",
        "#T.#.#.B#",
        "##.....##",
        "###.#####",
        "  #...S# ",
        "  #.T..# ",
        "  ###### ",
    ],
    [
        "#D#####D#",
        "#.#AT.#.#",
        "#.#...#.#",
        "#...#...#",
        "###.#.###",
        " #.....# ",
        " #BS#T.# ",
        " ####### ",
    ],
    [
        "#D#####D#",
        "#..###..#",
        "##.....##",
        "#B.#.#.S#",
        "#..#.#..#",
        "####.####",
        "  #T..A# ",
        "  ###### ",
    ],
    [
        "#D#####D#",
        "#.#T#S#.#",
        "#...#...#",
        "#.#...#.#",
        "#A##.##B#",
        "###...###",
        "  #.T.#  ",
        "  #####  ",
    ],
    [
        "#D#####D#",
        "#.AT#...#",
        "#...#.#B#",
        "###...###",
        "  #.#..S#",
        "  #...###",
        "  #####  ",
        "         ",
    ],
    [
        "#D#####D#",
        "#...B#..#",
        "###.##.##",
        "#A.....S#",
        "##.###.##",
        " #..#..# ",
        " #T...T# ",
        " ####### ",
    ],
    [
        "#D#####D#",
        "#..#A#..#",
        "##.#.#.##",
        " #.....# ",
        " #.#.#.# ",
        " #T#.#S# ",
        " ##B..## ",
        "  #####  ",
    ],
];

// Fit double-ended service galleries onto straight portions of the outer
// walk. Both hatches open to the same secured side of the original route.
// Templates read from the existing corridor outwards. Only the first wall
// can be shared with the hull. No window, hatch or dock clearance is replaced.
fn service_galleries(
    g: &mut Grid,
    keep: &BTreeSet<P>,
    rng: &mut Dice,
    size: (i32, i32),
    turn: usize,
    limit: usize,
) -> Vec<&'static str> {
    let mut sockets = Vec::new();
    for (&p, c) in g.iter() {
        if c.1 != "Maintenance" || !c.clear() {
            continue;
        }
        for n in DIR {
            let d = rot(n, 1);
            if (0..=6).all(|i| {
                let q = add(p, (d.0 * i, d.1 * i));
                g.get(&q).is_some_and(|c| c.1 == "Maintenance" && c.clear())
                    && g.get(&add(q, n)).is_some_and(|c| c.0 == "wall")
            }) {
                sockets.push((p, n, d));
            }
        }
    }
    rng.shuffle(&mut sockets);
    let mut themes = [
        (
            "Relay repair",
            "power_monitor",
            "equipment_recharger",
            "shelf",
        ),
        ("Pressure shop", "air_canister", "sink", "reinforced_table"),
        ("Salvage sorting", "pallet", "supply_crate", "table"),
        ("Night mess", "coffee_vendor", "fridge", "table"),
        ("Spare infirmary", "medical_locker", "sink", "shelf"),
        (
            "Cable stores",
            "equipment_recharger",
            "filing_cabinet",
            "reinforced_table",
        ),
        ("Watch post", "crew_monitor", "filing_cabinet", "table"),
        (
            "Assay bench",
            "reagent_grinder",
            "chem_master",
            "reinforced_table",
        ),
        (
            "Parts reclamation",
            "autolathe",
            "equipment_recharger",
            "reinforced_table",
        ),
        ("Weather station", "air_sensor", "atmos_control", "shelf"),
        ("Crew refuge", "guest_bed", "sink", "table"),
        ("Motor pool", "engineering_vendor", "pallet", "shelf"),
    ];
    rng.shuffle(&mut themes);
    let mut plans = SERVICE_PLANS;
    rng.shuffle(&mut plans);
    let mut built = vec![];
    for (p, n, d) in sockets {
        if built.len() == limit || built.len() == themes.len() {
            break;
        }
        let (room, a, b, bench) = themes[built.len()];
        let template = plans[built.len()];
        let flooring = match room {
            "Night mess" => "wood",
            "Relay repair" => "bluegrid",
            "Watch post" => "carpet/blue",
            "Motor pool" => "steel_dirty",
            "Spare infirmary" => "white",
            "Salvage sorting" => "tiled/yellow",
            "Pressure shop" => "steel_grid",
            _ => "steel_ridged",
        };
        let mut patch = Grid::new();
        let ((mut l, mut bottom), (mut r, mut top)) = bounds(g);
        let mut fits = true;
        'row: for (row, line) in template.into_iter().enumerate() {
            for (col, token) in line.bytes().enumerate() {
                if token == b' ' {
                    continue;
                }
                let (i, j) = (col as i32 - 1, row as i32 + 1);
                let q = add(p, (d.0 * i + n.0 * j, d.1 * i + n.1 * j));
                if keep.contains(&q)
                    || g.get(&q)
                        .is_some_and(|c| c.0 != "wall" || (row != 0 && token != b'#'))
                {
                    fits = false;
                    break 'row;
                }
                l = l.min(q.0);
                r = r.max(q.0);
                bottom = bottom.min(q.1);
                top = top.max(q.1);
                let tile = match token {
                    b'#' => Cell("wall", "", "", 2),
                    b'D' => Cell::door(n),
                    b'.' => Cell(
                        if j < 3 { "techmaint" } else { flooring },
                        "Maintenance",
                        "",
                        2,
                    ),
                    _ => Cell(
                        flooring,
                        room,
                        match token {
                            b'A' => a,
                            b'B' => b,
                            b'T' => bench,
                            _ => "shelf",
                        },
                        dir(rot(n, 2)),
                    ),
                };
                patch.insert(q, tile);
            }
        }
        let extent = rot((r - l, top - bottom), turn);
        if fits && extent.0.abs() + 5 <= size.0 && extent.1.abs() + 5 <= size.1 {
            g.extend(patch);
            built.push(room);
        }
    }
    built
}
// Worktops are part of the physical layout. Portable objects ride on top
// and therefore never consume a second pathfinding tile.
fn supplies(
    room: &str,
    rng: &mut Dice,
    used: &mut BTreeMap<&'static str, usize>,
) -> Vec<&'static str> {
    let theme = match room {
        "Assay bench" | "Assay office" => {
            "ore_silver ore_gold ore_titanium ore_osmium graphite copper lead plasteel crystal"
        }
        "Parts reclamation" | "Workshop" => {
            "parts_tool scanner_part manipulator capacitor laser_part glass_reinforced durasteel"
        }
        "Weather station" => "gas_meter longhaul oxygen radio gps insulated",
        "Crew refuge" | "Inn" | "Guest cabin" => "pillow blanket sandwich muffin cookie donut cup",
        "Relay repair" | "Cable stores" => {
            "tester cell driver cutters scanner insulated capacitor scanner_part copper"
        }
        "Pressure shop" => "gasmask gas_meter oxygen extinguisher welding",
        "Salvage sorting" | "Motor pool" => {
            "wrench industrial_welder steel pry pickaxe meson plasteel titanium_glass manipulator"
        }
        "Spare infirmary" => "gauze aid bonegel penlight analyzer surgicaldrill",
        "Watch post" => "radio camera gps binoculars sunglasses",
        "Night mess" | "Canteen" => "donut sandwich chips muffin lunchbox cookie candy",
        "Transfer bay" => "mask survival gasmask extinguisher magboots oxygen flare lantern",
        "Fuel exchange" => "helmet gas_meter torch welding extinguisher",
        "Power exchange" => "cell scanner tester driver cutters",
        "Mess" | "Diner" | "Galley" | "Family room" | "Pantry" | "Concourse" => {
            "cup donut sandwich cookie candy cheeseburger chips chocolatebar cracker fries muffin popcorn lunchbox"
        }
        "Surgery" | "Cleanroom" | "Pathology" | "Dispensary" | "Pharmacy" | "Isolation" => {
            "beaker scalpel gauze ointment hemostat retractor cautery bonegel penlight analyzer bonesetter surgicaldrill circular_saw antitoxin bicaridine"
        }
        "Triage" | "Ward" | "Recovery" | "Aftercare" | "Ambulance" | "Hospice" | "Nurses" => {
            "gauze ointment analyzer penlight aid bouquet paper beaker bonegel diagnostic burnkit clotting oxygenkit toxkit bonekit"
        }
        "Intake" | "Office" | "Auction" | "Archive" | "Evidence" => {
            "pen paper hand_labeler fountain multi camera tape megaphone book coin sunglasses"
        }
        "Barracks" | "Bunks" | "Cabins" => {
            "chess eight_ball snowglobe baseball book chips sunglasses partypopper candy radio cup"
        }
        "Garden" | "Orchard" => "hydro gnome beaker bouquet lamp hand_labeler gas_meter camera",
        "Listening" | "Signals" | "Switchboard" | "Intercept" | "Recorders" | "Vault" => {
            "tape tester driver cutters radio binoculars camera gps cell scanner"
        }
        "Fabrication" | "Repair" | "Casting" | "Hot cell" | "Repairs" | "Strip bench" | "Parts" => {
            "steel wrench driver cutters welder helmet welding meson pickaxe material pry roll industrial_welder torch weldpack mechanical insulated"
        }
        _ => {
            "wrench driver helmet pry lamp cutters scanner tester gas_meter lantern cell glowstick flare maglight brick carp roll"
        }
    };
    // Always give the work surface one specialty. Fill spare space from
    // personal effects, emergency kit and the department, favouring unused types.
    let mut result = Vec::new();
    for i in 0..=usize::from(rng.roll(5) != 0) {
        let extra = if i == 0 {
            ""
        } else {
            "radio gas_meter mask survival lamp roll flare slimelight multi mechanical glowstick"
        };
        let item = theme
            .split_whitespace()
            .chain(extra.split_whitespace())
            .filter(|id| !result.contains(id))
            .min_by_key(|id| (used.get(id).copied().unwrap_or(0), rng.roll(65536)))
            .unwrap();
        *used.entry(item).or_default() += 1;
        result.push(item);
    }
    result
}

// A work island consumes only the interior of an empty rectangle. Its
// one-tile apron stays free all the way around for carts and operators.
fn island(g: &mut Grid, room: &str, cells: &[P], protected: &BTreeSet<P>, rng: &mut Dice) {
    if cells.len() < 12 {
        return;
    }
    let sets: &[&[&str]] = match room {
        "Concourse" | "Arrival" | "Berth" | "Ambulance" | "Transfer bay" | "Transfer"
        | "Fuel exchange" | "Power exchange" | "Canteen" => return,
        "Garden" | "Orchard" => &[
            &["hydroponics_tray", "hydroponics_tray"],
            &["plant", "table"],
        ],
        "Auction" => &[
            &["display_case", "display_case"],
            &["table", "visitor_bench"],
        ],
        "Staging" => &[&["freight_cart", "pallet"]],
        "Visitor lounge" | "Barracks" | "Diner" | "Mess" | "Family room" | "Intake" | "Office"
        | "Bunks" => &[
            &["visitor_bench", "table", "visitor_bench"],
            &["table", "visitor_bench"],
        ],
        "Ward" | "Hospice" | "Triage" | "Isolation" | "Aftercare" | "Recovery" => &[
            &["anesthetic", "iv_stand"],
            &["table", "chair"],
            &["anesthetic", "iv_stand", "medical_cabinet"],
        ],
        "Pathology" | "Cleanroom" | "Pharmacy" | "Dispensary" | "Surgery" | "Nurses" => &[
            &["table", "chair"],
            &["table", "chem_master"],
            &["table", "table"],
        ],
        "Archive" | "Evidence" | "Switchboard" | "Signals" | "Recorders" | "Listening"
        | "Vault" | "Intercept" => &[
            &["server_rack", "server_rack"],
            &["table", "chair"],
            &["filing_cabinet", "filing_cabinet"],
        ],
        "Repair" | "Repairs" | "Casting" | "Fabrication" | "Strip bench" | "Hot cell"
        | "Breakers" => &[
            &["reinforced_table", "reinforced_table"],
            &["shelf", "reinforced_table", "equipment_recharger"],
        ],
        "Dock floor" => return,
        _ => &[
            &["supply_crate", "pallet"],
            &["shelf", "shelf"],
            &["shelf", "freight_cart"],
        ],
    };
    let group = sets[rng.roll(sets.len())];
    let mut axes = DIR;
    rng.shuffle(&mut axes);
    for &p in cells {
        for axis in axes {
            let at = |i: i32, j: i32| add(p, (axis.0 * i - axis.1 * j, axis.1 * i + axis.0 * j));
            if !(-1..=group.len() as i32).all(|i| {
                (-1..=1).all(|j| {
                    let q = at(i, j);
                    g.get(&q)
                        .is_some_and(|c| c.1 == room && c.clear() && c.2.is_empty())
                        && (j != 0 || i < 0 || i == group.len() as i32 || !protected.contains(&q))
                })
            }) {
                continue;
            }
            for (i, &item) in group.iter().enumerate() {
                let c = g.get_mut(&at(i as i32, 0)).unwrap();
                c.2 = item;
                c.3 = if matches!(item, "chair" | "visitor_bench") {
                    dir(if i == 0 { axis } else { rot(axis, 2) })
                } else {
                    dir(rot(axis, 1))
                };
            }
            return;
        }
    }
}
fn outfit(g: &mut Grid, marks: &BTreeMap<String, P>, rng: &mut Dice) {
    let mut rooms = BTreeMap::<_, Vec<P>>::new();
    let mut protected = BTreeSet::new();
    protected.extend(marks.values().copied());
    for (&p, c) in g.iter() {
        if c.2 == "door" {
            for d in DIR {
                protected.insert(add(p, d));
            }
        }
        if matches!(c.2, "chair" | "stool" | "visitor_bench" | "executive_chair") {
            protected.insert(add(p, DIR.into_iter().find(|&d| dir(d) == c.3).unwrap()));
        }
        if !c.wall() && c.0 != "grate" {
            rooms.entry(c.1).or_default().push(p)
        }
    }
    // Claim each dense department controller before benches compete for
    // suitable wall positions. Treat the real controller as solid in both floods.
    let mut positions = BTreeMap::<_, Vec<_>>::new();
    for (&p, c) in g.iter() {
        if c.wall()
            || c.0 == "grate"
            || !c.2.is_empty()
            || protected.contains(&p)
            || matches!(
                c.1,
                "Maintenance"
                    | "Transfer bay"
                    | "Transfer"
                    | "Power exchange"
                    | "Fuel exchange"
                    | "Canteen"
            )
        {
            continue;
        }
        let sides = DIR
            .iter()
            .filter(|&&d| g.get(&add(p, d)).is_some_and(Cell::wall))
            .count();
        if sides > 0 {
            positions.entry(owner(c)).or_default().push((sides, p))
        }
    }
    for (_, mut choices) in positions {
        choices.sort_by_key(|&(walls, _)| std::cmp::Reverse(walls));
        for (_, p) in choices {
            g.get_mut(&p).unwrap().2 = "control";
            if reach(g, marks["entry"], marks["shutter"]) {
                break;
            }
            g.get_mut(&p).unwrap().2 = "";
        }
    }
    for (room, mut cells) in rooms {
        if matches!(
            room,
            "Transfer bay" | "Power exchange" | "Fuel exchange" | "Canteen"
        ) {
            continue;
        }
        if let Some(&clerk) = marks.get("clerk") {
            cells.retain(|p| g[p].1 != g[&clerk].1);
            if cells.is_empty() {
                continue;
            }
        }
        let kit: &[&str] = match room {
            "Plant" | "Link" | "Bypass" | "Threshold" | "Maintenance" | "Airlock" | "Service"
            | "Pressure gate" | "Glazed walk" | "Transfer" | "Tool return" | "Tow lock"
            | "Lift" | "Pressurization" => continue,
            "Guest cabin" | "Inn" | "Assay office" | "Workshop" | "Outfitter" => continue,
            "Visitor lounge" => &["snack_vendor", "coffee_vendor", "plant", "water_cooler"],
            "Concourse" => &["coffee_vendor", "snack_vendor"],
            "Mess" | "Galley" | "Pantry" | "Diner" | "Family room" => &[
                "microwave",
                "coffee_vendor",
                "table",
                "fridge",
                "sink",
                "snack_vendor",
                "plant",
            ],
            "Barracks" | "Bunks" => &["table", "snack_vendor", "water_cooler", "plant", "shelf"],
            "Cleanroom" | "Pathology" | "Dispensary" | "Pharmacy" => &[
                "chem_dispenser",
                "table",
                "reagent_grinder",
                "chem_master",
                "sink",
                "fridge",
            ],
            "Surgery" => &[
                "operating_table",
                "table",
                "medical_vendor",
                "iv_stand",
                "sink",
            ],
            "Triage" | "Ward" | "Nurses" | "Isolation" | "Recovery" | "Hospice" | "Aftercare"
            | "Ambulance" | "Clean change" => &[
                "medical_vendor",
                "table",
                "sleeper",
                "sink",
                "iv_stand",
                "medical_locker",
                "plant",
            ],
            "Orchard" | "Garden" => &[
                "hydroponics_tray",
                "table",
                "seed_extractor",
                "hydroponics_tray",
                "reagent_grinder",
                "sink",
            ],
            "Vault" | "Signals" | "Recorders" | "Listening" | "Intercept" | "Switchboard" => &[
                "server_rack",
                "table",
                "equipment_recharger",
                "server_rack",
                "shelf",
                "filing_cabinet",
            ],
            "Intake" | "Evidence" | "Auction" | "Archive" | "Office" => &[
                "table",
                "water_cooler",
                "filing_cabinet",
                "display_case",
                "plant",
                "coffee_vendor",
            ],
            "Breakers" | "Repair" | "Repairs" | "Casting" | "Hot cell" | "Strip bench"
            | "Fabrication" | "Utilities" => &[
                "equipment_recharger",
                "reinforced_table",
                "tool_vendor",
                "autolathe",
                "electrical_locker",
                "shelf",
            ],
            "Staging" | "DryStores" | "Bonded" | "Salvage" | "Freight" | "Parts store"
            | "Parts" | "Loading" | "Outbound" | "Sorting" => &[
                "shelf",
                "equipment_recharger",
                "shelf",
                "tool_vendor",
                "internals_crate",
                "shelf",
            ],
            _ => &[
                "tool_vendor",
                "table",
                "equipment_recharger",
                "shelf",
                "air_canister",
                "reinforced_table",
            ],
        };
        rng.shuffle(&mut cells);
        cells.sort_by_key(|p| {
            DIR.iter()
                .filter(|&&d| !g.get(&add(*p, d)).is_some_and(|c| c.1 == room))
                .count()
        });
        for _ in 0..(cells.len() / 22).clamp(1, 4) {
            island(g, room, &cells, &protected, rng);
        }
        let mut existing = BTreeSet::new();
        for p in &cells {
            existing.insert(g[p].2);
        }
        let desired = if room == "Concourse" {
            2
        } else {
            (cells.len() / 8).clamp(2, 7)
        };
        rng.shuffle(&mut cells);
        let mut count = 0;
        let mut last = None;
        // Preserve the main workstation and counter. Vary the secondary
        // equipment, so two wards need not have the same bedside service.
        let mut options = kit.to_vec();
        if options.len() > 3 {
            rng.shuffle(&mut options[2..]);
        }
        for &item in &options {
            if count == desired {
                break;
            }
            if existing.contains(item)
                && !matches!(
                    item,
                    "table" | "shelf" | "reinforced_table" | "hydroponics_tray"
                )
            {
                continue;
            }
            let mut best = None;
            let mut best_score = 0;
            for &p in &cells {
                if !g[&p].2.is_empty() || protected.contains(&p) {
                    continue;
                }
                for d in DIR {
                    if !g.get(&sub(p, d)).is_some_and(Cell::wall) {
                        continue;
                    }
                    let facing = add(p, d);
                    let open = |t: P| {
                        g.get(&t)
                            .is_some_and(|x| x.1 == room && x.clear() && x.2.is_empty())
                    };
                    if !open(facing) {
                        continue;
                    }
                    let side = rot(d, 1);
                    // Sideways traffic must still have a path around the worktop.
                    if [add(p, side), sub(p, side)]
                        .iter()
                        .any(|&x| g.get(&x).is_some_and(|c| !c.wall() && !open(add(x, d))))
                    {
                        continue;
                    }
                    if room == "Concourse"
                        && !(g.get(&add(p, side)).is_some_and(Cell::wall)
                            || g.get(&sub(p, side)).is_some_and(Cell::wall))
                    {
                        continue;
                    }
                    let score = 1
                        + rng.roll(6)
                        + if last.is_some_and(|q| q == add(p, side) || q == sub(p, side)) {
                            9
                        } else {
                            0
                        };
                    if score > best_score {
                        best_score = score;
                        best = Some((p, d));
                    }
                }
            }
            if let Some((p, d)) = best {
                let c = g.get_mut(&p).unwrap();
                c.2 = item;
                c.3 = dir(d);
                protected.insert(add(p, d));
                last = Some(p);
                count += 1;
            }
        }
        // Each additional crew bench needs a circulation apron of its own.
        for _ in 0..(cells.len() / 30).clamp(1, 4) {
            island(g, room, &cells, &protected, rng);
        }
    }
}
fn wire(
    g: Grid,
    points: &BTreeMap<String, P>,
    meta: Value,
    w: i32,
    h: i32,
    turn: usize,
    stock: &mut Dice,
) -> Result<Value, String> {
    let ((l, b), (r, t)) = bounds(&g);
    if r - l + 5 > w || t - b + 5 > h {
        return Err("Site exceeds field".into());
    }
    // The substrate is a ceiling. Materialize only this mask and its pressure margin.
    let (w, h) = ((r - l + 5).max(16), (t - b + 5).max(16));
    let at = |p: P| add(p, ((w - r - l + 1) / 2, (h - t - b + 1) / 2));
    let mut rows = BTreeMap::<i32, Vec<Value>>::new();
    let mut used = BTreeMap::new();
    let mut fixtures = vec![];
    let mut marks = BTreeMap::new();
    for (p, c) in &g {
        let (x, y) = at(*p);
        let zone = owner(c);
        rows.entry(y).or_default().push(json!([
            x,
            c.0,
            c.1,
            zone,
            if c.2 == "door" { c.3 } else { 0 }
        ]));
        if c.2 == "control" {
            marks.insert(format!("control-{zone}"), (x, y));
        } else if !c.2.is_empty() && c.2 != "door" {
            if matches!(c.2, "table" | "reinforced_table" | "shelf") {
                fixtures.push(json!([x, y, c.2, c.3, supplies(c.1, stock, &mut used)]))
            } else {
                fixtures.push(json!([x, y, c.2, c.3]))
            }
        }
    }
    for (k, p) in points {
        marks.insert(k.clone(), at(rot(*p, turn)));
    }
    Ok(
        json!({"schema":"station.plan","major":2,"minor":0,"width":w,"height":h,
 "metadata":meta,"anchors":marks,"departments":[],"nodes":[],"rooms":[],"edges":[],"doors":[],
 "tile_rows":rows.into_iter().map(|(y,cells)|json!([y,cells])).collect::<Vec<_>>(),
 "fixtures":fixtures,"networks":[],"content_rooms":[]}),
    )
}
/// Assemble a version-two expedition. Only the field limit and the stable
/// catalog hash cross the native boundary along with the optional brief.
pub fn plan(req: &Value, step: impl Fn(f32) -> Result<(), String>) -> Result<Value, String> {
    let seed = req["seed"]
        .as_str()
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|s| *s > 0)
        .ok_or("Invalid seed")?;
    let dim = |k: &str| {
        req[k]
            .as_i64()
            .filter(|x| (48..=256).contains(x))
            .map(|n| n as i32)
            .ok_or("Invalid field size")
    };
    let (w, h) = (dim("width")?, dim("height")?);
    let settings = &req["settings"];
    let mut rng = Dice(seed.into());
    let kind = settings["purpose"]
        .as_str()
        .unwrap_or(["yard", "clinic", "listening"][rng.roll(3)]);
    let funds = settings["credits"]
        .as_u64()
        .unwrap_or([70, 100, 100, 135, 190, 260][rng.roll(6)]);
    if !(70..=300).contains(&funds) {
        return Err("Invalid planning credits".into());
    }
    let (default_name, default_cost, mut offers) = match kind {
        "yard" => {
            let (n, c) = if funds < 90 {
                ("tow", 48)
            } else if funds >= 120 {
                ("dock", 85)
            } else {
                ("shears", 70)
            };
            (
                n,
                c,
                vec![
                    ("Repair", 12),
                    ("Bonded", 9),
                    ("Mess", 6),
                    ("Auction", 15),
                    ("Barracks", 10),
                ],
            )
        }
        "clinic" => {
            let (n, c) = if funds < 90 || rng.roll(3) == 0 {
                ("triage", 49)
            } else {
                ("garden", 67)
            };
            (
                n,
                c,
                vec![
                    ("Orchard", 14),
                    ("Aftercare", 13),
                    ("Cleanroom", 16),
                    ("Mess", 6),
                    ("Barracks", 10),
                ],
            )
        }
        "listening" => {
            let (n, c) = if funds < 90 || rng.roll(2) == 0 {
                ("relay", 50)
            } else {
                ("orders", 65)
            };
            (
                n,
                c,
                vec![
                    ("Signals", 18),
                    ("Bonded", 9),
                    ("Repair", 12),
                    ("Mess", 6),
                    ("Barracks", 10),
                ],
            )
        }
        _ => return Err("Unknown expedition purpose".into()),
    };
    let decks = settings["decks"].as_u64().unwrap_or(1);
    let deck = settings["deck"].as_u64().unwrap_or(1);
    if !(1..=3).contains(&decks) || !(1..=decks).contains(&deck) {
        return Err("Invalid expedition deck".into());
    }
    let designs: &[(&str, u64)] = match kind {
        "yard" => &[
            ("dock", 85),
            ("exchange", 74),
            ("shears", 70),
            ("rolling", 82),
            ("tow", 48),
        ],
        "clinic" => &[
            ("theatre", 78),
            ("garden", 67),
            ("atrium", 81),
            ("triage", 49),
        ],
        _ => &[
            ("customs", 76),
            ("relay", 50),
            ("array", 80),
            ("orders", 65),
        ],
    };
    let (name, core) = if decks > 1 {
        let start = settings["profile"]
            .as_u64()
            .ok_or("Missing station profile")? as usize
            % designs.len();
        designs[(start + deck as usize - 1) % designs.len()]
    } else if funds >= 100 && seed % 2 == 0 {
        designs[(seed as usize / 2) % designs.len()]
    } else {
        (default_name, default_cost)
    };
    if core + 12 > funds {
        return Err("Insufficient principal budget".into());
    }
    // A funded site can afford both a public counter and a second working wing.
    if funds >= 100 {
        offers.extend([("Intake", 10), ("DryStores", 9)]);
        offers.extend(match kind {
            "yard" => [("Casting", 19), ("Salvage", 16), ("Inspection", 12)],
            "clinic" => [("Pathology", 18), ("Hospice", 14), ("Isolation", 17)],
            _ => [("Switchboard", 18), ("Intercept", 17), ("Evidence", 14)],
        });
    }
    if funds >= 160 {
        offers.push(("Breakers", 15));
        if kind != "yard" {
            offers.push(("Inspection", 12));
        }
        if kind == "clinic" {
            offers.push(("Repair", 12));
        }
        if kind == "yard" {
            offers.push(("Evidence", 14));
        }
    }
    let scene = &SCENES[name];
    let mut marks = scene.points.clone();
    let mut base: Grid = scene.cells.iter().cloned().collect();
    let profile = settings["profile"].as_u64().unwrap_or(seed.into());
    let visit = settings["service"].as_str().unwrap_or("");
    let service = if deck == 1 && !visit.is_empty() {
        visit
    } else {
        match (kind, deck) {
            (_, 2) if profile % 3 == 0 && visit != "fuel" => "inn",
            (_, 2) => "canteen",
            ("yard", 3) if visit != "fuel" => "foundry",
            ("listening", 1) if profile % 2 == 0 => "workshop",
            ("clinic", 1) => "clinic",
            ("yard", 1) | ("listening", 3) => "fuel",
            _ => "power",
        }
    };
    let mut orientation = None;
    let normal = if decks > 1 || !visit.is_empty() || funds >= 100 {
        orientation = Some(terminal(
            &mut base, &mut marks, profile, deck, kind, service,
        ));
        sub(marks["outer"], marks["entry"])
    } else {
        arrival(&mut base, &mut marks, seed, kind)
    };
    let pts = &marks;
    let (a, b, gate, via, outer) = (
        pts["entry"],
        pts["objective"],
        pts["shutter"],
        pts["via"],
        pts["outer"],
    );
    let mut exclusion = BTreeSet::new();
    for i in 1..10 {
        for j in -2..=2 {
            let s = rot(normal, 1);
            exclusion.insert(add(outer, (normal.0 * i + s.0 * j, normal.1 * i + s.1 * j)));
        }
    }
    if pts.contains_key("inner") {
        // Keep the visitor hull free of new bridges to the secure side.
        let start = pts["bulkhead"];
        for &p in base.keys() {
            let d = sub(p, start);
            if d.0 * normal.0 + d.1 * normal.1 >= -7 {
                for n in DIR {
                    exclusion.insert(add(p, n));
                }
            }
        }
    }
    // Enforce the crane sightline and the two exposed walkways, even for later additions.
    for (&p, c) in &base {
        if c.0 == "grate" {
            for d in DIR {
                exclusion.insert(add(p, d));
            }
        }
    }
    if name == "shears" {
        for x in 16..=256 {
            for y in 9..=12 {
                exclusion.insert((x, y));
            }
        }
    }
    let incident = if Dice(u64::from(seed) ^ 0x53ec09).roll(2) == 0 {
        "welded"
    } else {
        "bolted"
    };

    let turn = orientation.unwrap_or_else(|| rng.roll(4));
    let mut best = None;
    let mut score = 0;
    let mut rejected = 0;
    for i in 0..12 {
        step((i as f32 + 1.0) / 14.0)?;
        let mut g = base.clone();
        let mut choices = vec![];
        let mut cost = core;
        let mut span = 0;
        let mut skipped = vec![];
        rng.shuffle(&mut offers);
        let mut crew = 0;
        let mut draw = 0;
        let hall = if funds >= 130 {
            Some((
                if rng.roll(2) == 0 {
                    "Arcade"
                } else {
                    "Gallery"
                },
                8,
            ))
        } else {
            None
        };
        for (key, price) in hall
            .into_iter()
            .chain(std::iter::once(("Plant", 0)))
            .chain(offers.iter().copied())
        {
            let workers = match key {
                "Plant" | "Arcade" | "Gallery" => 0,
                "Mess" | "Bonded" | "Barracks" => 1,
                _ => 2,
            };
            let demand = match key {
                "Plant" | "Arcade" | "Gallery" => 0,
                "Signals" | "Cleanroom" | "Repair" => 3,
                _ => 1,
            };
            if price + cost > funds || crew + workers > funds / 13 || draw + demand > funds / 12 {
                continue;
            }
            let variant = match key {
                "Plant" => ["Plant", "Dynamos", "Watch"][rng.roll(3)],
                "Mess" if rng.roll(2) == 0 => "Bistro",
                "Barracks" if rng.roll(2) == 0 => "Cabins",
                _ => key,
            };
            if let Some(gap) = extend(&mut g, &SCENES[variant], key, &mut rng, &exclusion) {
                choices.push(json!([variant, price]));
                cost += price;
                crew += workers;
                draw += demand;
                span += gap;
            } else {
                skipped.push(key)
            }
        }
        if !g.values().any(|c| c.1 == "Plant") {
            rejected += 1;
            continue;
        }
        let ((x, y), (xx, yy)) = bounds(&g);
        let (dx, dy) = rot((xx - x, yy - y), turn);
        let link = bypass(&mut g, &exclusion, &mut rng);
        // Additional loops on campus-size sites keep the far wings from becoming a chain.
        if funds >= 160 && link > 0 {
            for _ in 0..(funds / 100) {
                if bypass(&mut g, &exclusion, &mut rng) == 0 {
                    break;
                }
            }
        }
        let merit = 100
            + if link > 0 { 35 - link as u64 } else { 0 }
            + cost * 3
            + choices.len() as u64 * 5
            + rng.roll(20) as u64
            - span as u64;
        if merit <= score {
            continue;
        }
        if dx.abs() + 5 > w
            || dy.abs() + 5 > h
            || !approaches_open(&g, outer)
            || !reach(&g, a, gate)
        {
            rejected += 1;
            continue;
        }
        best = Some((g, cost, choices, skipped, crew, draw, link));
        score = merit;
    }
    // If normal placements exceed the playfield, fall back to the intact
    // authored operation and a single plant. No old department layout here.
    let fallback = best.is_none();
    if fallback {
        let mut safe = Dice(0);
        for _ in 0..24 {
            step(0.93)?;
            let mut g = base.clone();
            if extend(&mut g, &SCENES["Plant"], "Plant", &mut safe, &exclusion).is_none() {
                continue;
            }
            let ((x, y), (xx, yy)) = bounds(&g);
            let (dx, dy) = rot((xx - x, yy - y), turn);
            if dx.abs() + 5 <= w
                && dy.abs() + 5 <= h
                && approaches_open(&g, outer)
                && reach(&g, a, gate)
            {
                best = Some((
                    g,
                    core,
                    vec![json!(["Plant", 0])],
                    offers.iter().map(|x| x.0).collect(),
                    0,
                    0,
                    0,
                ));
                break;
            }
        }
    }
    let (mut g, cost, choices, skipped, crew, draw, link) =
        best.ok_or_else(|| format!("No usable {name} assembly for {seed}, {rejected} rejected"))?;
    step(0.94)?;
    let mut furnishing = Dice(u64::from(seed) ^ 0xa8100);
    let mut walks = 0;
    for _ in 0..if funds >= 190 {
        7
    } else if funds >= 100 {
        4
    } else {
        2
    } {
        if service_walk(&mut g, &exclusion, &mut furnishing, w, h, turn, false) == 0 {
            break;
        }
        walks += 1;
    }
    let mut perimeter_links = 0;
    for _ in 0..(funds / 55).clamp(1, 4) {
        if service_walk(&mut g, &exclusion, &mut furnishing, w, h, turn, true) == 0 {
            break;
        }
        perimeter_links += 1;
    }
    let galleries = service_galleries(
        &mut g,
        &exclusion,
        &mut furnishing,
        (w, h),
        turn,
        (funds as usize / 31).clamp(2, 8),
    );
    let maintenance = g.values().filter(|c| c.1 == "Maintenance").count();
    if !reach(&g, a, gate) {
        return Err(format!("Invalid maintenance gallery at {name} {seed}"));
    }
    step(0.96)?;
    let fixtures_before = g.values().filter(|c| !c.2.is_empty()).count();
    outfit(&mut g, pts, &mut furnishing);
    if !reach(&g, a, gate) || !approaches_open(&g, outer) {
        return Err(format!("Obstructed fit-out at {name} {seed}"));
    }
    // Orient after all dense furniture and department controls have claimed
    // their positions. Match a chair looking at us before using a free aisle.
    for p in g.keys().copied().collect::<Vec<_>>() {
        let c = &g[&p];
        if !c.2.ends_with("_console") && !matches!(c.2, "crew_monitor" | "power_monitor") {
            continue;
        }
        let facing = DIR
            .into_iter()
            .filter_map(|d| {
                let neighbor = g.get(&add(p, d))?;
                let seat = matches!(
                    neighbor.2,
                    "visitor_bench" | "chair" | "stool" | "executive_chair"
                );
                if !seat && !neighbor.clear() {
                    return None;
                }
                let rank = if seat && neighbor.3 == dir(rot(d, 2)) {
                    3
                } else if neighbor.2.is_empty() {
                    2
                } else {
                    1
                };
                Some((rank, dir(d) == c.3, dir(d)))
            })
            .max()
            .ok_or_else(|| format!("No operator position for {} at {p:?}", c.2))?;
        g.get_mut(&p).unwrap().3 = facing.2;
    }
    let added = g.values().filter(|c| !c.2.is_empty()).count() - fixtures_before;
    step(0.98)?;
    // Independently choose the builder's finish. Preserve every authored working surface.
    let mut finishes = Dice(u64::from(seed) ^ 0xd0c0);
    let lounge = ["wood", "carpet/blue", "carpet"][finishes.roll(3)];
    let shop = ["steel_dirty", "steel_ridged", "dark"][finishes.roll(3)];
    for c in g.values_mut() {
        match (c.0, c.1) {
            ("wood", "Mess" | "Family room" | "Office") => c.0 = lounge,
            ("steel_dirty", "Repair" | "Repairs" | "Strip bench" | "Parts") => c.0 = shop,
            _ => {}
        }
    }
    let dist = |s, t, k, p| {
        walk(&g, s, t, k, p)
            .map(|path| path.len() - 1)
            .ok_or_else(|| format!("Blocked {name} route {s:?} to {t:?}"))
    };
    let normal = dist(a, gate, None, false)? + dist(gate, b, None, false)?;
    let alternate = dist(a, via, Some(gate), false)? + dist(via, b, Some(gate), false)?;
    let pull = dist(a, b, Some(gate), true)?;
    dist(b, a, Some(gate), true)?;
    let points = pts;
    let meta = json!({"service":service,"profile":profile,"deck":deck,"decks":decks,"purpose":kind,"site":name,"cost":cost,"credits":funds,"core":core,"packages":choices,
 "maintenance":maintenance,"service_loops":walks+perimeter_links,"perimeter_links":perimeter_links,"service_rooms":galleries,"outfitted":added,"unspent":funds-cost,"substituted":skipped,"additional_crew":crew,"additional_load":draw,
 "fallback":fallback,"link":link,"incident":incident,"ordinary":normal,"detour":alternate,"pull":pull,"rejected":rejected,"rotation":turn});
    let rotated = g
        .into_iter()
        .map(|(p, c)| (rot(p, turn), Cell(c.0, c.1, c.2, rotate_dir(c.3, turn))))
        .collect();
    let mut result = wire(rotated, points, meta, w, h, turn, &mut furnishing)?;
    result["seed"] = req["seed"].clone();
    result["catalog_hash"] = req["catalog_hash"].clone();
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn service_rooms_are_sealed_and_connected() {
        for rows in SERVICE_PLANS {
            let mut cells = BTreeMap::new();
            for (y, row) in rows.iter().enumerate() {
                assert_eq!(row.len(), 9);
                for (x, c) in row.chars().enumerate() {
                    if c != ' ' {
                        cells.insert((x as i32, y as i32), c);
                    }
                }
            }
            let mut reached = BTreeSet::new();
            let mut frontier = vec![(1, 0)];
            while let Some(p) = frontier.pop() {
                if reached.insert(p) {
                    for d in DIR {
                        let q = add(p, d);
                        if matches!(cells.get(&q), Some('.' | 'D')) {
                            frontier.push(q);
                        }
                    }
                }
            }
            assert_eq!(cells.get(&(1, 0)), Some(&'D'));
            assert_eq!(cells.get(&(7, 0)), Some(&'D'));
            for (&p, &c) in &cells {
                if c == '#' {
                    continue;
                }
                if c != 'D' {
                    assert!(
                        DIR.iter().all(|&d| cells.contains_key(&add(p, d))),
                        "leak {rows:?} {p:?}"
                    );
                }
                if matches!(c, '.' | 'D') {
                    assert!(reached.contains(&p), "isolated {rows:?} {p:?}");
                } else {
                    assert!(
                        DIR.iter().any(|&d| reached.contains(&add(p, d))),
                        "blocked fixture {rows:?} {p:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn authored_approaches_and_seating() {
        for (name, scene) in SCENES.iter() {
            let grid: Grid = scene.cells.iter().cloned().collect();
            assert!(approaches_open(&grid, scene.points["outer"]), "{name} door");
            let closed = scene.points.get("shutter").copied().unwrap_or((-1, -1));
            assert!(reach(&grid, scene.points["entry"], closed), "{name} access");
            for (&p, c) in &grid {
                if !matches!(c.2, "chair" | "visitor_bench" | "executive_chair" | "stool") {
                    continue;
                }
                let facing = DIR.into_iter().find(|&d| dir(d) == c.3).unwrap();
                let target = &grid[&add(p, facing)];
                assert!(
                    target.2 == "table"
                        || target.2.ends_with("_console")
                        || (c.2 == "visitor_bench"
                            && target.clear()
                            && target.2.is_empty()
                            && target.0 != "grate"),
                    "{name} seat at {p:?}"
                );
            }
        }
    }

    #[test]
    fn expedition_decks_and_manifest() {
        let mut assortment = BTreeSet::new();
        for purpose in ["yard", "clinic", "listening"] {
            let mut designs = BTreeSet::new();
            for (index, credits) in [135, 110, 160].into_iter().enumerate() {
                let seed = 3 + index * 7919;
                let request = json!({"width":160,"height":160,"seed":seed.to_string(),
                    "settings":{"purpose":purpose,"deck":index+1,"decks":3,"profile":3,"credits":credits}});
                let level = plan(&request, |_| Ok(())).unwrap();
                assert!(designs.insert(level["metadata"]["site"].as_str().unwrap().to_owned()));
                let marks = &level["anchors"];
                assert_ne!(marks["freight"], marks["ladder"]);
                for key in ["freight", "ladder"] {
                    let pad = &marks[key];
                    assert!(pad.is_array());
                    assert!(
                        level["fixtures"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .all(|row| row[0] != pad[0] || row[1] != pad[1])
                    );
                }
                for fixture in level["fixtures"].as_array().unwrap() {
                    if let Some(items) = fixture[4].as_array() {
                        if items.len() == 2 {
                            assert_ne!(items[0], items[1]);
                        }
                        for item in items {
                            assortment.insert(item.as_str().unwrap().to_owned());
                        }
                    }
                }
            }
        }
        assert!(assortment.len() >= 50);
        let bad = json!({"width":160,"height":160,"seed":"1","settings":{"deck":3,"decks":2}});
        assert!(plan(&bad, |_| Ok(())).is_err());
    }

    #[test]
    fn pressure_routes_and_credits() {
        for purpose in ["yard", "clinic", "listening"] {
            for credits in [70, 100, 135, 190, 260, 300] {
                let request = json!({"width":160,"height":160,"seed":"17","settings":{"purpose":purpose,"credits":credits}});
                let site = plan(&request, |_| Ok(())).unwrap();
                assert_eq!(plan(&request, |_| Ok(())).unwrap(), site);
                assert!(site["metadata"]["cost"].as_u64().unwrap() <= credits);
                assert!(site["metadata"]["pull"].as_u64().unwrap() > 0);
                assert!(
                    site["fixtures"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|v| v[4].is_array())
                );
                assert!(site["metadata"]["outfitted"].as_u64().unwrap() > 0);
                let mut cells = BTreeMap::new();
                for row in site["tile_rows"].as_array().unwrap() {
                    for c in row[1].as_array().unwrap() {
                        let p = (
                            c[0].as_i64().unwrap() as i32,
                            row[0].as_i64().unwrap() as i32,
                        );
                        assert!(cells.insert(p, c).is_none());
                    }
                }
                assert!(cells.values().any(|c| c[2] == "Maintenance"));
                if credits >= 135 {
                    assert!(cells.values().any(|c| c[2] == "Concourse"));
                }
                for (&p, c) in &cells {
                    if c[1] != "wall" && c[1] != "glass" && c[1] != "grate" {
                        let key = format!("control-{}", c[3].as_str().unwrap());
                        assert!(site["anchors"][key].is_array());
                    }
                    if c[1] == "grate" || c[1] == "wall" || c[1] == "glass" || c[4] != 0 {
                        continue;
                    }
                    for d in DIR {
                        assert!(
                            cells.get(&add(p, d)).is_some_and(|k| k[1] != "grate"),
                            "unsealed {purpose} {p:?}"
                        );
                    }
                }
                assert!(plan(&request, |_| Err("cancelled".into())).is_err());
            }
        }
    }
}
