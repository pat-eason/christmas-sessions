//! Places in the cabin you can walk up to and use with E.

use crate::{
    scene::{catalog::ITEMS, room, tree::{self, TREE_POS}},
    world::{self, Decor, Library, Ray},
};
use glam::vec3;

/// How far an arm, or a step, reaches.
pub const REACH: f32 = 2.4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Station {
    Tree,
    Fire,
    Window(usize),
    Door,
    Switch,
    Item(usize),
}

impl Station {
    /// What holding E opens.
    pub fn menu_label(self, decor: &Decor) -> String {
        match self {
            Station::Tree => "Decorate the tree".into(),
            Station::Fire => "Fireplace".into(),
            Station::Window(_) => "Time and weather".into(),
            Station::Door => "Bring something in".into(),
            Station::Switch => "Lights".into(),
            Station::Item(i) => match decor.placed.get(i).and_then(|p| p.index()) {
                Some(k) => ITEMS[k].name.into(),
                None => "Item".into(),
            },
        }
    }

    /// What a quick tap of E does, if anything.
    pub fn tap_label(self, decor: &Decor, fire_lit: bool) -> Option<&'static str> {
        match self {
            Station::Fire => Some(if fire_lit { "Put out the fire" } else { "Light the fire" }),
            Station::Switch => Some(if any_lit(decor) { "Lamps off" } else { "Lamps on" }),
            Station::Item(i) => {
                let p = decor.placed.get(i)?;
                (!ITEMS[p.index()?].glow.is_empty()).then_some(if p.lit { "Switch off" } else { "Switch on" })
            }
            Station::Tree => Some(if decor.tree_lit { "Tree lights off" } else { "Tree lights on" }),
            _ => None,
        }
    }
}

/// Lamps and candles in the room, by index into `decor.placed`.
pub fn lamps(decor: &Decor) -> impl Iterator<Item = usize> + '_ {
    decor.placed.iter().enumerate().filter(|(_, p)| p.index().is_some_and(|k| !ITEMS[k].glow.is_empty() || has_sparks(ITEMS[k].key))).map(|(i, _)| i)
}

fn has_sparks(key: &str) -> bool {
    matches!(key, "pine-garland")
}

pub fn any_lit(decor: &Decor) -> bool {
    lamps(decor).any(|i| decor.placed[i].lit)
}

/// What the player is facing, if it is near enough to use.
pub fn look(lib: &Library, decor: &Decor, ray: Ray) -> Option<Station> {
    let hit = world::pick_surface(lib, decor, ray, None);
    let wall = hit.map_or(REACH, |h| h.distance.min(REACH));

    // Windows have no glass to hit; find where the ray crosses each pane.
    for (i, w) in room::WINDOWS.iter().enumerate() {
        let n = w.inward;
        let d = ray.dir.dot(n);
        if d > -1e-4 {
            continue;
        }
        let t = (w.center + n * room::glass_offset() - ray.origin).dot(n) / d;
        let q = ray.origin + ray.dir * t - w.center;
        if t > 0.0 && t < wall + 0.05 && q.dot(w.right).abs() < w.half.x + 0.08 && q.y.abs() < w.half.y + 0.08 {
            return Some(Station::Window(i));
        }
    }
    // Step along the ray looking for the tree's silhouette.
    let mut t = 0.1;
    while t < wall {
        let p = ray.origin + ray.dir * t;
        let flat = vec3(p.x - TREE_POS.x, 0.0, p.z - TREE_POS.z).length();
        if p.y < tree::CROWN_Y + 0.25 && p.y > 0.2 && flat < tree::radius_at(p.y) * 0.9 + 0.03 {
            return Some(Station::Tree);
        }
        t += 0.04;
    }
    let h = hit.filter(|h| h.distance < REACH)?;
    if let Some(i) = h.placed {
        return Some(Station::Item(i));
    }
    let p = h.pos;
    if p.distance(room::SWITCH_POS) < 0.22 {
        return Some(Station::Switch);
    }
    if p.z > room::HALF_Z - 0.2 && p.x.abs() < 0.66 && p.y < 2.25 {
        return Some(Station::Door);
    }
    if (p.x - room::FIRE_X).abs() < room::HEARTH_HALF + 0.1 && p.z < room::HEARTH_FRONT + 0.1 && p.y < 2.4 {
        return Some(Station::Fire);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    fn aim(lib: &Library, from: Vec3, at: Vec3) -> Option<Station> {
        look(lib, &Decor::default(), Ray { origin: from, dir: (at - from).normalize() })
    }

    #[test]
    fn each_station_answers_when_faced() {
        let lib = Library::build();
        let eye = |x: f32, z: f32| vec3(x, 1.62, z);
        assert_eq!(aim(&lib, eye(-1.5, -1.0), vec3(-1.5, 0.75, -2.8)), Some(Station::Fire));
        assert_eq!(aim(&lib, eye(0.8, 0.0), TREE_POS + vec3(0.0, 1.2, 0.0)), Some(Station::Tree));
        assert_eq!(aim(&lib, eye(2.4, -1.4), room::WINDOWS[0].center), Some(Station::Window(0)));
        assert_eq!(aim(&lib, eye(0.0, 1.6), vec3(0.0, 1.1, 3.0)), Some(Station::Door));
        assert_eq!(aim(&lib, eye(0.8, 1.6), room::SWITCH_POS), Some(Station::Switch));
        // A lamp is an item, and too far away is nothing.
        let lamp = Decor::default().placed.iter().position(|p| p.item == "floor-lamp").unwrap();
        assert_eq!(aim(&lib, eye(-2.4, 1.6), vec3(-3.22, 1.45, 1.95)), Some(Station::Item(lamp)));
        assert_eq!(aim(&lib, eye(2.6, 2.4), vec3(-1.5, 0.75, -2.8)), None);
    }

    #[test]
    fn taps_offer_only_what_makes_sense() {
        let d = Decor::default();
        let rug = d.placed.iter().position(|p| p.item == "jute").unwrap();
        assert_eq!(Station::Item(rug).tap_label(&d, true), None);
        assert_eq!(Station::Fire.tap_label(&d, true), Some("Put out the fire"));
        assert!(lamps(&d).count() >= 5);
    }
}
