use crate::math::Vec2;
use crate::rng::{mix64, Rng};

pub const TILE: f32 = 32.0;
pub const MAP_W: usize = 64;
pub const MAP_H: usize = 40;
pub const WORLD_W: f32 = MAP_W as f32 * TILE;
pub const WORLD_H: f32 = MAP_H as f32 * TILE;

/// Line of sight through grass is cut once the sight line gets deeper than
/// this from either end: two tanks closer than GRASS_SIGHT still spot each
/// other through the same patch, everything beyond is an ambush zone.
pub const GRASS_SIGHT: f32 = 150.0;
/// Rubble absorbs this many hit points before it collapses into open ground.
pub const RUBBLE_HP: f32 = 60.0;

/// Terrain archetype, hashed out of the map seed. Each kind has a distinct
/// macro layout so policies cannot memorise one static map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapKind {
    /// Open pitch with a central keep and ring cover.
    Arena,
    /// Four corner bastions around a tall central fortress.
    Fortress,
    /// Grid of streets and destructible housing blocks.
    Streets,
    /// Open field: big grass ambush meadows, scattered hard cover, ponds.
    Wildfield,
    /// River splitting the field with two contested bridges.
    River,
}

pub const MAP_KIND_COUNT: usize = 5;

impl MapKind {
    pub fn from_seed(seed: u64) -> Self {
        match mix64(seed ^ 0x5EED_1A7D_9A75) % MAP_KIND_COUNT as u64 {
            0 => Self::Arena,
            1 => Self::Fortress,
            2 => Self::Streets,
            3 => Self::Wildfield,
            _ => Self::River,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Arena => "CENTRAL KEEP",
            Self::Fortress => "BASTION CROSS",
            Self::Streets => "RUINED STREETS",
            Self::Wildfield => "TALL MEADOW",
            Self::River => "RIVER CROSSING",
        }
    }

    pub fn index(self) -> u8 {
        match self {
            Self::Arena => 0,
            Self::Fortress => 1,
            Self::Streets => 2,
            Self::Wildfield => 3,
            Self::River => 4,
        }
    }
}

/// One terrain cell. Movement, ballistics and vision all read it differently:
///
/// | tile      | tanks        | shells      | sight       |
/// |-----------|--------------|-------------|-------------|
/// | Steel     | blocked      | blocked     | blocked     |
/// | Brick     | blocked      | blocked     | blocked     |
/// | Water     | blocked      | flies over  | passes      |
/// | Grass     | slow (0.8x)  | flies over  | cut >150px  |
/// | Rubble    | slow (0.6x)  | absorbed    | passes      |
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tile {
    Empty,
    /// Indestructible wall.
    Steel,
    /// Destructible wall with remaining hit points.
    Brick(f32),
    /// Open water: impassable for tanks, shells and sight pass over it.
    Water,
    /// Tall grass: passable but slow, shells fly through, sight is cut at
    /// range beyond GRASS_SIGHT - the ambush terrain.
    Grass,
    /// Rubble field: passable but slow, absorbs shells until worn down.
    Rubble(f32),
}

impl Tile {
    /// Hard walls only (the classic "solid").
    #[inline]
    pub fn solid(self) -> bool {
        matches!(self, Tile::Steel | Tile::Brick(_))
    }

    /// Whether a tank hull collides with this tile.
    #[inline]
    pub fn blocks_tank(self) -> bool {
        matches!(self, Tile::Steel | Tile::Brick(_) | Tile::Water)
    }

    /// Whether a shell impacts on this tile.
    #[inline]
    pub fn blocks_bullet(self) -> bool {
        matches!(self, Tile::Steel | Tile::Brick(_) | Tile::Rubble(_))
    }

    /// Whether static terrain blocks a sight line at long range.
    #[inline]
    pub fn blocks_sight(self) -> bool {
        matches!(self, Tile::Steel | Tile::Brick(_) | Tile::Grass)
    }

    /// Terrain speed multiplier for tank hulls crossing it.
    #[inline]
    pub fn speed_factor(self) -> f32 {
        match self {
            Tile::Grass => 0.80,
            Tile::Rubble(_) => 0.60,
            _ => 1.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Arena {
    pub tiles: Vec<Tile>,
    pub seed: u64,
    pub kind: MapKind,
    /// Ten far-apart, tank-safe deployment points derived from this layout.
    pub spawns: [Vec2; 10],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileHit {
    None,
    Steel,
    Brick,
    BrickBroken,
    Rubble,
    RubbleBroken,
    /// Shell splashed into open water.
    Water,
}

impl Arena {
    #[inline]
    pub fn idx(x: usize, y: usize) -> usize {
        y * MAP_W + x
    }

    #[inline]
    pub fn get(&self, x: i32, y: i32) -> Tile {
        if x < 0 || y < 0 || x >= MAP_W as i32 || y >= MAP_H as i32 {
            Tile::Steel
        } else {
            self.tiles[Self::idx(x as usize, y as usize)]
        }
    }

    #[inline]
    pub fn set(&mut self, x: i32, y: i32, t: Tile) {
        if x >= 0 && y >= 0 && x < MAP_W as i32 && y < MAP_H as i32 {
            self.tiles[Self::idx(x as usize, y as usize)] = t;
        }
    }

    #[inline]
    pub fn solid_at(&self, px: f32, py: f32) -> bool {
        let x = (px / TILE).floor() as i32;
        let y = (py / TILE).floor() as i32;
        self.get(x, y).solid()
    }

    /// True if a tank hull collides with terrain at this world position.
    #[inline]
    pub fn blocks_tank_at(&self, px: f32, py: f32) -> bool {
        let x = (px / TILE).floor() as i32;
        let y = (py / TILE).floor() as i32;
        self.get(x, y).blocks_tank()
    }

    /// Terrain speed multiplier at a world position (grass/rubble drag).
    #[inline]
    pub fn speed_factor_at(&self, px: f32, py: f32) -> f32 {
        let x = (px / TILE).floor() as i32;
        let y = (py / TILE).floor() as i32;
        self.get(x, y).speed_factor()
    }

    /// Sight-line raycast: distance to the first terrain that blocks vision
    /// (hard walls, plus grass which is handled as a block here; the
    /// near-contact exemption is applied by the caller).
    pub fn ray_sight(&self, from: Vec2, dir: Vec2, max_dist: f32) -> f32 {
        let d = dir.normalized();
        let mut t = 2.0;
        while t < max_dist {
            let p = from + d * t;
            if p.x < 0.0 || p.y < 0.0 || p.x >= WORLD_W || p.y >= WORLD_H {
                return t;
            }
            if self.get((p.x / TILE) as i32, (p.y / TILE) as i32).blocks_sight() {
                return t;
            }
            t += 4.0;
        }
        max_dist
    }

    /// Distance from `from` along `dir` until terrain that blocks tanks.
    /// Used by the scripted teacher to steer clear of water and walls.
    pub fn ray_tank(&self, from: Vec2, dir: Vec2, max_dist: f32) -> f32 {
        let d = dir.normalized();
        let mut t = 2.0;
        while t < max_dist {
            let p = from + d * t;
            if p.x < 0.0 || p.y < 0.0 || p.x >= WORLD_W || p.y >= WORLD_H {
                return t;
            }
            if self.get((p.x / TILE) as i32, (p.y / TILE) as i32).blocks_tank() {
                return t;
            }
            t += 4.0;
        }
        max_dist
    }

    /// Legacy hull raycast (hard walls only), kept for the wall-proximity
    /// sensor rays: grass and rubble still count as open ground there.
    pub fn ray(&self, from: Vec2, dir: Vec2, max_dist: f32) -> f32 {
        let d = dir.normalized();
        let mut t = 2.0;
        while t < max_dist {
            let p = from + d * t;
            if p.x < 0.0 || p.y < 0.0 || p.x >= WORLD_W || p.y >= WORLD_H {
                return t;
            }
            if self.solid_at(p.x, p.y) {
                return t;
            }
            t += 4.0;
        }
        max_dist
    }

    /// Ballistic raycast: distance to the first terrain that stops a shell
    /// (walls and rubble, water and grass are transparent to shells).
    pub fn ray_bullet(&self, from: Vec2, dir: Vec2, max_dist: f32) -> f32 {
        let d = dir.normalized();
        let mut t = 2.0;
        while t < max_dist {
            let p = from + d * t;
            if p.x < 0.0 || p.y < 0.0 || p.x >= WORLD_W || p.y >= WORLD_H {
                return t;
            }
            if self
                .get((p.x / TILE) as i32, (p.y / TILE) as i32)
                .blocks_bullet()
            {
                return t;
            }
            t += 4.0;
        }
        max_dist
    }

    /// Resolve a moving circle against tank-blocking terrain. Returns true on
    /// contact. (Water blocks hulls like a wall.)
    pub fn resolve_circle(&self, pos: &mut Vec2, vel: &mut Vec2, radius: f32) -> bool {
        let mut touched = false;
        let min_x = ((pos.x - radius) / TILE).floor() as i32;
        let max_x = ((pos.x + radius) / TILE).floor() as i32;
        let min_y = ((pos.y - radius) / TILE).floor() as i32;
        let max_y = ((pos.y + radius) / TILE).floor() as i32;
        for ty in min_y..=max_y {
            for tx in min_x..=max_x {
                if !self.get(tx, ty).blocks_tank() {
                    continue;
                }
                let rx = tx as f32 * TILE;
                let ry = ty as f32 * TILE;
                let cx = pos.x.clamp(rx, rx + TILE);
                let cy = pos.y.clamp(ry, ry + TILE);
                let dx = pos.x - cx;
                let dy = pos.y - cy;
                let d2 = dx * dx + dy * dy;
                if d2 >= radius * radius {
                    continue;
                }
                touched = true;
                let (nx, ny, push) = if d2 > 1e-6 {
                    let d = d2.sqrt();
                    (dx / d, dy / d, radius - d)
                } else {
                    // Center is inside the tile: escape through the nearest edge.
                    let left = pos.x - rx;
                    let right = rx + TILE - pos.x;
                    let top = pos.y - ry;
                    let bottom = ry + TILE - pos.y;
                    let m = left.min(right).min(top).min(bottom);
                    if m == left {
                        (-1.0, 0.0, left + radius)
                    } else if m == right {
                        (1.0, 0.0, left + radius)
                    } else if m == top {
                        (0.0, -1.0, top + radius)
                    } else {
                        (0.0, 1.0, bottom + radius)
                    }
                };
                pos.x += nx * push;
                pos.y += ny * push;
                let into = vel.x * nx + vel.y * ny;
                if into < 0.0 {
                    vel.x -= nx * into;
                    vel.y -= ny * into;
                }
            }
        }
        touched
    }

    /// Apply shell damage to destructible terrain (brick and rubble).
    pub fn damage_at(&mut self, px: f32, py: f32, dmg: f32) -> TileHit {
        let x = (px / TILE).floor() as i32;
        let y = (py / TILE).floor() as i32;
        match self.get(x, y) {
            Tile::Empty | Tile::Water | Tile::Grass => TileHit::None,
            Tile::Steel => TileHit::Steel,
            Tile::Brick(hp) => {
                let left = hp - dmg;
                if left <= 0.0 {
                    self.set(x, y, Tile::Empty);
                    TileHit::BrickBroken
                } else {
                    self.set(x, y, Tile::Brick(left));
                    TileHit::Brick
                }
            }
            Tile::Rubble(hp) => {
                let left = hp - dmg;
                if left <= 0.0 {
                    self.set(x, y, Tile::Empty);
                    TileHit::RubbleBroken
                } else {
                    self.set(x, y, Tile::Rubble(left));
                    TileHit::Rubble
                }
            }
        }
    }

    pub fn clear_area(&mut self, cx: f32, cy: f32, rx: f32, ry: f32) {
        let x0 = ((cx - rx) / TILE).floor() as i32;
        let x1 = ((cx + rx) / TILE).ceil() as i32;
        let y0 = ((cy - ry) / TILE).floor() as i32;
        let y1 = ((cy + ry) / TILE).ceil() as i32;
        for y in y0..=y1 {
            for x in x0..=x1 {
                if x > 0 && y > 0 && x < MAP_W as i32 - 1 && y < MAP_H as i32 - 1 {
                    self.set(x, y, Tile::Empty);
                }
            }
        }
    }

    fn mirror(x: usize, y: usize) -> (usize, usize) {
        (MAP_W - 1 - x, MAP_H - 1 - y)
    }

    fn is_clear(&self, x0: usize, y0: usize, w: usize, h: usize) -> bool {
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                if self.get(x as i32, y as i32) != Tile::Empty {
                    return false;
                }
            }
        }
        true
    }

    fn fill(&mut self, x0: usize, y0: usize, w: usize, h: usize, tile: Tile) {
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                self.set(x as i32, y as i32, tile);
            }
        }
        // Mirror the whole rect with 180-degree rotational symmetry so no
        // spawn direction is structurally favoured.
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                let (mx, my) = Self::mirror(x, y);
                self.set(mx as i32, my as i32, tile);
            }
        }
    }

    fn fill_one(&mut self, x0: usize, y0: usize, w: usize, h: usize, tile: Tile) {
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                self.set(x as i32, y as i32, tile);
            }
        }
    }

    /// Ten deployment points: farthest-point sampling over tank-safe cells so
    /// every archetype gets sensible, well-spread spawns.
    fn compute_spawns(&self) -> [Vec2; 10] {
        let mut candidates: Vec<(usize, usize)> = Vec::new();
        for y in 2..MAP_H - 2 {
            for x in 2..MAP_W - 2 {
                if x % 2 != 0 || y % 2 != 0 {
                    continue;
                }
                let mut ok = true;
                for dy in -1..=1i32 {
                    for dx in -1..=1i32 {
                        if self.get(x as i32 + dx, y as i32 + dy).blocks_tank() {
                            ok = false;
                        }
                    }
                }
                if ok {
                    candidates.push((x, y));
                }
            }
        }
        let center = Vec2::new(WORLD_W * 0.5, WORLD_H * 0.5);
        let mut picked: [Vec2; 10] = [Vec2::ZERO; 10];
        if candidates.is_empty() {
            // Guaranteed fallback ring.
            for (i, p) in picked.iter_mut().enumerate() {
                let a = i as f32 * std::f32::consts::TAU / 10.0;
                *p = center
                    + Vec2::from_angle(a)
                        * (WORLD_W.min(WORLD_H) * 0.35);
            }
            return picked;
        }
        // Seed with the candidate closest to the arena centre.
        let mut best_i = 0usize;
        let mut best_d = f32::MAX;
        for (i, &(x, y)) in candidates.iter().enumerate() {
            let p = Vec2::new((x as f32 + 0.5) * TILE, (y as f32 + 0.5) * TILE);
            let d = p.dist(center);
            if d < best_d {
                best_d = d;
                best_i = i;
            }
        }
        let (x, y) = candidates.swap_remove(best_i);
        picked[0] = Vec2::new((x as f32 + 0.5) * TILE, (y as f32 + 0.5) * TILE);
        // Farthest-point sampling for the remaining nine.
        for slot in 1..10 {
            let mut best_i = 0usize;
            let mut best_score = -1.0f32;
            for (i, &(cx, cy)) in candidates.iter().enumerate() {
                let p = Vec2::new((cx as f32 + 0.5) * TILE, (cy as f32 + 0.5) * TILE);
                let mut nearest = f32::MAX;
                for q in picked[..slot].iter() {
                    nearest = nearest.min(p.dist(*q));
                }
                if nearest > best_score {
                    best_score = nearest;
                    best_i = i;
                }
            }
            if candidates.is_empty() {
                break;
            }
            let (x, y) = candidates.swap_remove(best_i);
            picked[slot] = Vec2::new((x as f32 + 0.5) * TILE, (y as f32 + 0.5) * TILE);
        }
        picked
    }

    fn connected(&self, spawns: &[Vec2; 10]) -> bool {
        let mut seen = vec![false; MAP_W * MAP_H];
        let start_x = (spawns[0].x / TILE) as usize;
        let start_y = (spawns[0].y / TILE) as usize;
        if self.get(start_x as i32, start_y as i32).blocks_tank() {
            return false;
        }
        let mut stack = vec![(start_x, start_y)];
        seen[Self::idx(start_x, start_y)] = true;
        let mut count = 0usize;
        let mut total_open = 0usize;
        for t in self.tiles.iter() {
            if !t.blocks_tank() {
                total_open += 1;
            }
        }
        while let Some((x, y)) = stack.pop() {
            count += 1;
            for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                let nx = x as i32 + dx;
                let ny = y as i32 + dy;
                if nx <= 0 || ny <= 0 || nx >= MAP_W as i32 - 1 || ny >= MAP_H as i32 - 1 {
                    continue;
                }
                let i = Self::idx(nx as usize, ny as usize);
                if !seen[i] && !self.tiles[i].blocks_tank() {
                    seen[i] = true;
                    stack.push((nx as usize, ny as usize));
                }
            }
        }
        // At least 70% of all tank-open terrain must be one connected mass.
        if count < total_open * 7 / 10 {
            return false;
        }
        for s in spawns.iter() {
            let x = ((s.x / TILE) as usize).min(MAP_W - 1);
            let y = ((s.y / TILE) as usize).min(MAP_H - 1);
            if !seen[Self::idx(x, y)] {
                return false;
            }
        }
        true
    }

    fn border(seed: u64, kind: MapKind) -> Arena {
        let mut a = Arena {
            tiles: vec![Tile::Empty; MAP_W * MAP_H],
            seed,
            kind,
            spawns: [Vec2::ZERO; 10],
        };
        for x in 0..MAP_W {
            a.set(x as i32, 0, Tile::Steel);
            a.set(x as i32, MAP_H as i32 - 1, Tile::Steel);
        }
        for y in 0..MAP_H {
            a.set(0, y as i32, Tile::Steel);
            a.set(MAP_W as i32 - 1, y as i32, Tile::Steel);
        }
        a
    }

    pub fn generate(map_seed: u64) -> Arena {
        let kind = MapKind::from_seed(map_seed);
        for attempt in 0..48u64 {
            let seed = mix64(map_seed.wrapping_add(attempt.wrapping_mul(0x9E37_79B9_7F4A_7C15)));
            let mut rng = Rng::new(seed);
            let mut a = Arena::border(seed, kind);
            match kind {
                MapKind::Arena => layout_arena(&mut a, &mut rng),
                MapKind::Fortress => layout_fortress(&mut a, &mut rng),
                MapKind::Streets => layout_streets(&mut a, &mut rng),
                MapKind::Wildfield => layout_wildfield(&mut a, &mut rng),
                MapKind::River => layout_river(&mut a, &mut rng),
            }
            scatter_cover(&mut a, &mut rng);
            keep_spawn_pockets_open(&mut a);
            let spawns = a.compute_spawns();
            if !a.connected(&spawns) {
                continue;
            }
            // Density gates: hard cover must not smother the field, soft
            // terrain (grass + rubble) must not turn it into a swamp.
            let mut hard = 0usize;
            let mut soft = 0usize;
            for t in a.tiles.iter() {
                if t.solid() {
                    hard += 1;
                }
                if matches!(t, Tile::Grass | Tile::Rubble(_)) {
                    soft += 1;
                }
            }
            let cells = MAP_W * MAP_H;
            if hard > cells * 26 / 100 || soft > cells * 24 / 100 {
                continue;
            }
            a.spawns = spawns;
            return a;
        }
        fallback_arena(map_seed, kind)
    }
}

fn keep_spawn_pockets_open(a: &mut Arena) {
    // Carve breathing room around whatever the sampler will pick: clear a
    // 2-tile halo around every current tank-open cell on the border ring of
    // the map plus a general thinning is too aggressive; instead just ensure
    // the whole outer deployment ring stays drivable.
    let ring = 3usize;
    for y in ring..MAP_H - ring {
        for side in [ring, MAP_W - 1 - ring] {
            let x = side;
            if a.get(x as i32, y as i32).blocks_tank()
                && !matches!(a.get(x as i32, y as i32), Tile::Steel)
            {
                a.set(x as i32, y as i32, Tile::Empty);
            }
        }
    }
    for x in ring..MAP_W - ring {
        for side in [ring, MAP_H - 1 - ring] {
            let y = side;
            if a.get(x as i32, y as i32).blocks_tank()
                && !matches!(a.get(x as i32, y as i32), Tile::Steel)
            {
                a.set(x as i32, y as i32, Tile::Empty);
            }
        }
    }
}

fn fallback_arena(map_seed: u64, kind: MapKind) -> Arena {
    let mut a = Arena::border(map_seed, kind);
    for y in 0..MAP_H {
        for dx in 0..2 {
            let x = MAP_W / 2 - 1 + dx;
            a.set(x as i32, y as i32, Tile::Empty);
        }
    }
    for x in 0..MAP_W {
        for dy in 0..2 {
            let y = MAP_H / 2 - 1 + dy;
            a.set(x as i32, y as i32, Tile::Empty);
        }
    }
    a.fill_one(12, 8, 4, 3, Tile::Brick(52.0));
    a.fill_one(48, 8, 4, 3, Tile::Brick(52.0));
    a.fill_one(12, 29, 4, 3, Tile::Brick(52.0));
    a.fill_one(48, 29, 4, 3, Tile::Brick(52.0));
    a.fill_one(30, 15, 4, 3, Tile::Brick(52.0));
    a.fill_one(30, 22, 4, 3, Tile::Rubble(RUBBLE_HP));
    a.spawns = a.compute_spawns();
    a
}

// ---------------------------------------------------------------------------
// Macro layouts for each archetype. All coordinates are tile indices on the
// 64x40 grid; hard cover keeps 180-degree rotational fairness where the
// layout itself is not already symmetric.
// ---------------------------------------------------------------------------

fn layout_arena(a: &mut Arena, rng: &mut Rng) {
    // Central steel keep (rotational cross shape).
    let c = (MAP_W / 2, MAP_H / 2);
    for (dx, dy) in [
        (-4i32, -3i32),
        (4, -3),
        (-4, 3),
        (4, 3),
    ] {
        for y in -1..=1i32 {
            for x in -1..=1i32 {
                a.set(c.0 as i32 + dx * 2 + x, c.1 as i32 + dy + y, Tile::Steel);
                a.set(c.0 as i32 + dx + x, c.1 as i32 + dy * 2 + y, Tile::Steel);
            }
        }
    }
    a.fill_one(c.0 - 2, c.1 - 2, 5, 5, Tile::Steel);
    a.set(c.0 as i32, c.1 as i32 - 3, Tile::Empty);
    a.set(c.0 as i32, c.1 as i32 + 3, Tile::Empty);
    a.set(c.0 as i32 - 3, c.1 as i32, Tile::Empty);
    a.set(c.0 as i32 + 3, c.1 as i32, Tile::Empty);
    // Ring of brick cover at mid radius, mirrored for fairness.
    for k in 0..10 {
        let ang = k as f32 * std::f32::consts::TAU / 10.0 + rng.range(0.0, 0.3);
        let r = 14.0 + rng.range(0.0, 4.0);
        let x = (c.0 as f32 + ang.cos() * r) as i32;
        let y = (c.1 as f32 + ang.sin() * r * 0.62) as i32;
        let w = rng.range_usize(2, 4);
        let h = rng.range_usize(1, 3);
        if a.is_clear(x.max(2) as usize, y.max(2) as usize, w, h) {
            let ux = x.max(2) as usize;
            let uy = y.max(2) as usize;
            a.fill(ux, uy, w, h, Tile::Brick(52.0));
        }
    }
    // Grassy approaches to the keep for ambush play.
    for _ in 0..6 {
        let x = rng.range_usize(8, MAP_W - 12);
        let y = rng.range_usize(6, MAP_H - 10);
        let w = rng.range_usize(2, 4);
        let h = rng.range_usize(2, 3);
        if a.is_clear(x, y, w, h) {
            a.fill(x, y, w, h, Tile::Grass);
        }
    }
}

fn layout_fortress(a: &mut Arena, rng: &mut Rng) {
    // Four bastions in the corners (L-shaped steel walls with an open gate).
    let bw = 7usize;
    let bh = 6usize;
    for (fx, fy, mx, my) in [
        (6usize, 5usize, 0i32, 0i32),
        (MAP_W - 6 - bw, 5, 0, 0),
        (6, MAP_H - 5 - bh, 0, 0),
        (MAP_W - 6 - bw, MAP_H - 5 - bh, 0, 0),
    ] {
        let _ = (mx, my);
        a.fill_one(fx, fy, bw, 1, Tile::Steel);
        a.fill_one(fx, fy + bh - 1, bw, 1, Tile::Steel);
        a.fill_one(fx, fy, 1, bh, Tile::Steel);
        a.fill_one(fx + bw - 1, fy, 1, bh, Tile::Steel);
        // Gate on the inner-facing side.
        a.set(fx as i32 + (bw / 2) as i32, fy as i32, Tile::Empty);
        a.set(fx as i32 + (bw / 2) as i32, (fy + bh - 1) as i32, Tile::Empty);
    }
    // Central fortress: 9x7 keep with four entrances.
    let cx = MAP_W / 2 - 4;
    let cy = MAP_H / 2 - 3;
    a.fill_one(cx, cy, 9, 1, Tile::Steel);
    a.fill_one(cx, cy + 6, 9, 1, Tile::Steel);
    a.fill_one(cx, cy, 1, 7, Tile::Steel);
    a.fill_one(cx + 8, cy, 1, 7, Tile::Steel);
    a.set(cx as i32 + 4, cy as i32, Tile::Empty);
    a.set(cx as i32 + 4, (cy + 6) as i32, Tile::Empty);
    a.set(cx as i32, (cy + 3) as i32, Tile::Empty);
    a.set((cx + 8) as i32, (cy + 3) as i32, Tile::Empty);
    // Rubble aprons around the keep: shells get absorbed, hulls crawl.
    for (dx, dy) in [(-3i32, -3i32), (6, -3), (-3, 5), (6, 5)] {
        a.fill_one((cx as i32 + dx).max(2) as usize, (cy as i32 + dy).max(2) as usize, 3, 2, Tile::Rubble(RUBBLE_HP));
    }
    // Scattered brick in the open quadrants (mirrored).
    for _ in 0..10 {
        let x = rng.range_usize(16, MAP_W - 20);
        let y = rng.range_usize(12, MAP_H - 16);
        let w = rng.range_usize(2, 4);
        let h = rng.range_usize(1, 3);
        if a.is_clear(x, y, w, h) {
            a.fill(x, y, w, h, Tile::Brick(52.0));
        }
    }
}

fn layout_streets(a: &mut Arena, rng: &mut Rng) {
    // Vertical avenues every 8 columns, two horizontal boulevards.
    for x in (8..MAP_W - 4).step_by(8) {
        for y in 1..MAP_H - 1 {
            a.set(x as i32, y as i32, Tile::Empty);
        }
    }
    for y in [MAP_H / 3, 2 * MAP_H / 3] {
        for x in 1..MAP_W - 1 {
            a.set(x as i32, y as i32, Tile::Empty);
        }
    }
    // Housing blocks between avenues: destructible brick shells with random
    // collapsed gaps, mirrored 180 degrees.
    let mut bx = 3usize;
    while bx + 5 < MAP_W - 3 {
        for by in [3usize, MAP_H / 3 + 3, 2 * MAP_H / 3 + 3] {
            if by + 4 >= MAP_H - 3 || bx + 8 >= MAP_W - 4 {
                continue;
            }
            if rng.next_f32() < 0.42 {
                continue; // vacant lot
            }
            let w = 4usize;
            let h = 4usize;
            if !a.is_clear(bx, by, w, h) {
                continue;
            }
            a.fill_one(bx, by, w, h, Tile::Brick(52.0));
            // Punch doorway gaps.
            for _ in 0..3 {
                let gx = bx + rng.range_usize(0, w);
                let gy = by + rng.range_usize(0, h);
                a.set(gx as i32, gy as i32, Tile::Empty);
            }
            // Mirror block for fairness.
            let (mx0, my0) = Arena::mirror(bx + w - 1, by + h - 1);
            a.fill_one(mx0 - (w - 1), my0 - (h - 1), w, h, Tile::Brick(52.0));
            for _ in 0..3 {
                let gx = mx0 - (w - 1) + rng.range_usize(0, w);
                let gy = my0 - (h - 1) + rng.range_usize(0, h);
                a.set(gx as i32, gy as i32, Tile::Empty);
            }
        }
        bx += 8;
    }
    // Grass overgrowth in the ruined lots and along boulevards.
    for _ in 0..12 {
        let x = rng.range_usize(4, MAP_W - 8);
        let y = rng.range_usize(3, MAP_H - 6);
        let w = rng.range_usize(2, 5);
        let h = rng.range_usize(1, 3);
        if a.is_clear(x, y, w, h) {
            a.fill_one(x, y, w, h, Tile::Grass);
        }
    }
    // Rubble piles where buildings collapsed into the street.
    for _ in 0..8 {
        let x = rng.range_usize(4, MAP_W - 8);
        let y = rng.range_usize(3, MAP_H - 6);
        let w = rng.range_usize(1, 3);
        let h = rng.range_usize(1, 3);
        if a.is_clear(x, y, w, h) {
            a.fill_one(x, y, w, h, Tile::Rubble(RUBBLE_HP));
        }
    }
}

fn layout_wildfield(a: &mut Arena, rng: &mut Rng) {
    // Two large meadow belts (grass ambush country), mirrored.
    for (gy, gh) in [(8usize, 7usize), (MAP_H - 8 - 7, 7)] {
        for x in 6..MAP_W - 6 {
            if rng.next_f32() < 0.72 {
                let jitter = rng.range_usize(0, 3);
                let h = (gh - jitter).max(3);
                for y in gy..gy + h {
                    if a.get(x as i32, y as i32) == Tile::Empty {
                        a.set(x as i32, y as i32, Tile::Grass);
                    }
                }
            }
        }
    }
    // Ponds: water pockets (impassable, shells fly over), mirrored.
    for (px, py) in [(14usize, MAP_H / 2 - 2), (MAP_W - 14 - 6, MAP_H / 2 - 2)] {
        for (dx, dy) in [
            (0i32, 0i32),
            (1, 0),
            (2, 0),
            (3, 0),
            (0, 1),
            (1, 1),
            (2, 1),
            (3, 1),
            (1, 2),
            (2, 2),
            (1, -1),
            (2, -1),
        ] {
            a.set(px as i32 + dx, py as i32 + dy, Tile::Water);
        }
    }
    // Scattered hard cover: lone steel boulders and brick stumps.
    for _ in 0..10 {
        let x = rng.range_usize(5, MAP_W - 8);
        let y = rng.range_usize(5, MAP_H - 8);
        let w = rng.range_usize(1, 2);
        let h = rng.range_usize(1, 2);
        if a.is_clear(x, y, w, h) {
            a.fill(x, y, w, h, Tile::Steel);
        }
    }
    for _ in 0..10 {
        let x = rng.range_usize(5, MAP_W - 8);
        let y = rng.range_usize(5, MAP_H - 8);
        let w = rng.range_usize(1, 3);
        let h = rng.range_usize(1, 2);
        if a.is_clear(x, y, w, h) {
            a.fill(x, y, w, h, Tile::Brick(52.0));
        }
    }
    // Rubble spines to break sightlines on the open field.
    for _ in 0..6 {
        let x = rng.range_usize(8, MAP_W - 12);
        let y = rng.range_usize(6, MAP_H - 10);
        let w = rng.range_usize(3, 6);
        if a.is_clear(x, y, w, 1) {
            a.fill_one(x, y, w, 1, Tile::Rubble(RUBBLE_HP));
        }
    }
}

fn layout_river(a: &mut Arena, rng: &mut Rng) {
    // Horizontal river band across the middle, four tiles deep.
    let top = MAP_H / 2 - 2;
    for x in 1..MAP_W - 1 {
        for dy in 0..4 {
            a.set(x as i32, (top + dy) as i32, Tile::Water);
        }
    }
    // Two bridges (3 wide) with steel abutments.
    let b1 = MAP_W / 4;
    let b2 = 3 * MAP_W / 4;
    for bx in [b1, b2] {
        for dx in -1i32..=1 {
            for dy in 0..4 {
                a.set(bx as i32 + dx, (top + dy) as i32, Tile::Empty);
            }
        }
        // Abutment posts protect each bridgehead.
        for (dx, dy) in [(-3i32, -2i32), (3, -2), (-3, 5), (3, 5)] {
            a.set(bx as i32 + dx, top as i32 + dy, Tile::Steel);
        }
        // Rubble barricades on the near shore.
        a.fill_one((bx as i32 - 5).max(2) as usize, top - 2, 3, 2, Tile::Rubble(RUBBLE_HP));
        a.fill_one((bx as i32 + 2).max(2) as usize, top + 4, 3, 2, Tile::Rubble(RUBBLE_HP));
    }
    // Reedy banks: grass lining both shores for crossing ambushes.
    for x in 2..MAP_W - 2 {
        if rng.next_f32() < 0.5 {
            a.set(x as i32, top as i32 - 2, Tile::Grass);
            a.set(x as i32, top as i32 - 1, Tile::Grass);
        }
        if rng.next_f32() < 0.5 {
            a.set(x as i32, (top + 5) as i32, Tile::Grass);
            a.set(x as i32, (top + 6) as i32, Tile::Grass);
        }
    }
    // Cover on the flanks (mirrored).
    for _ in 0..10 {
        let x = rng.range_usize(4, MAP_W - 8);
        let y = rng.range_usize(4, top - 4);
        let w = rng.range_usize(2, 4);
        let h = rng.range_usize(1, 3);
        if a.is_clear(x, y, w, h) {
            a.fill(x, y, w, h, Tile::Brick(52.0));
        }
    }
    for _ in 0..6 {
        let x = rng.range_usize(4, MAP_W - 8);
        let y = rng.range_usize(top + 8, MAP_H - 6);
        let w = rng.range_usize(2, 4);
        let h = rng.range_usize(1, 3);
        if a.is_clear(x, y, w, h) {
            a.fill(x, y, w, h, Tile::Brick(52.0));
        }
    }
}

fn scatter_cover(a: &mut Arena, rng: &mut Rng) {
    // Shared dusting of small brick clusters (mirrored) so even the most
    // structured archetypes keep some organic cover.
    let quad_w = MAP_W / 2 - 2;
    let quad_h = MAP_H / 2 - 2;
    for _ in 0..16 {
        let w = rng.range_usize(2, 5);
        let h = rng.range_usize(1, 3);
        if w + 4 >= quad_w || h + 4 >= quad_h {
            continue;
        }
        let x0 = rng.range_usize(2, quad_w - w);
        let y0 = rng.range_usize(2, quad_h - h);
        if a.is_clear(x0, y0, w, h) {
            a.fill(x0, y0, w, h, Tile::Brick(52.0));
        }
    }
}

pub fn spawn_points() -> [Vec2; 10] {
    // Legacy helper used by external tooling: spawns of a canonical map.
    Arena::generate(0x51EE_D2025).spawns
}
