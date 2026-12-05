use crate::math::Vec2;
use crate::rng::{mix64, Rng};

pub const TILE: f32 = 32.0;
pub const MAP_W: usize = 44;
pub const MAP_H: usize = 27;
pub const WORLD_W: f32 = MAP_W as f32 * TILE;
pub const WORLD_H: f32 = MAP_H as f32 * TILE;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tile {
    Empty,
    Steel,
    Brick(f32),
}

impl Tile {
    #[inline]
    pub fn solid(self) -> bool {
        !matches!(self, Tile::Empty)
    }
}

#[derive(Clone, Debug)]
pub struct Arena {
    pub tiles: Vec<Tile>,
    pub seed: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileHit {
    None,
    Steel,
    Brick,
    BrickBroken,
}

pub fn spawn_tiles() -> [(f32, f32); 10] {
    let w = MAP_W as f32;
    let h = MAP_H as f32;
    [
        (3.5, 3.5),
        (w - 4.5, 3.5),
        (3.5, h - 4.5),
        (w - 4.5, h - 4.5),
        (w * 0.5, 3.5),
        (w * 0.5, h - 4.5),
        (3.5, h * 0.5),
        (w - 4.5, h * 0.5),
        (10.5, h * 0.5),
        (w - 10.5, h * 0.5),
    ]
}

pub fn spawn_points() -> [Vec2; 10] {
    let t = spawn_tiles();
    let mut out = [Vec2::ZERO; 10];
    for (i, (x, y)) in t.iter().enumerate() {
        out[i] = Vec2::new((*x) * TILE, (*y) * TILE);
    }
    out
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

    /// Distance from `from` along `dir` until a solid tile is hit.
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
            t += 3.0;
        }
        max_dist
    }

    /// Resolve a moving circle against solid tiles. Returns true on contact.
    pub fn resolve_circle(&self, pos: &mut Vec2, vel: &mut Vec2, radius: f32) -> bool {
        let mut touched = false;
        let min_x = ((pos.x - radius) / TILE).floor() as i32;
        let max_x = ((pos.x + radius) / TILE).floor() as i32;
        let min_y = ((pos.y - radius) / TILE).floor() as i32;
        let max_y = ((pos.y + radius) / TILE).floor() as i32;
        for ty in min_y..=max_y {
            for tx in min_x..=max_x {
                if !self.get(tx, ty).solid() {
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
                        (0.0, 1.0, top + radius)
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

    pub fn damage_at(&mut self, px: f32, py: f32, dmg: f32) -> TileHit {
        let x = (px / TILE).floor() as i32;
        let y = (py / TILE).floor() as i32;
        match self.get(x, y) {
            Tile::Empty => TileHit::None,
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
        // Mirror the whole rect with 180-degree rotational symmetry.
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                let (mx, my) = Self::mirror(x, y);
                self.set(mx as i32, my as i32, tile);
            }
        }
    }

    pub fn generate(map_seed: u64) -> Arena {
        let spawns = spawn_points();
        for attempt in 0..48u64 {
            let seed = mix64(map_seed.wrapping_add(attempt.wrapping_mul(0x9E37_79B9)));
            let mut rng = Rng::new(seed);
            let mut a = Arena {
                tiles: vec![Tile::Empty; MAP_W * MAP_H],
                seed,
            };
            for x in 0..MAP_W {
                a.set(x as i32, 0, Tile::Steel);
                a.set(x as i32, MAP_H as i32 - 1, Tile::Steel);
            }
            for y in 0..MAP_H {
                a.set(0, y as i32, Tile::Steel);
                a.set(MAP_W as i32 - 1, y as i32, Tile::Steel);
            }

            // Brick clusters, placed in the top-left quadrant then mirrored 180°.
            let quad_w = MAP_W / 2 - 2;
            let quad_h = MAP_H / 2 - 2;
            for _ in 0..22 {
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

            // Steel cover pillars.
            for _ in 0..12 {
                let w = rng.range_usize(1, 3);
                let h = rng.range_usize(1, 3);
                let x0 = rng.range_usize(2, quad_w - w);
                let y0 = rng.range_usize(2, quad_h - h);
                if a.is_clear(x0, y0, w, h) {
                    a.fill(x0, y0, w, h, Tile::Steel);
                }
            }

            // Open cross lanes through the center for reliable connectivity.
            for y in 0..MAP_H {
                for dx in 0..2 {
                    let x = MAP_W / 2 - 1 + dx;
                    if x > 0 && x < MAP_W - 1 {
                        a.set(x as i32, y as i32, Tile::Empty);
                    }
                }
            }
            for x in 0..MAP_W {
                for dy in 0..2 {
                    let y = MAP_H / 2 - 1 + dy;
                    if y > 0 && y < MAP_H - 1 {
                        a.set(x as i32, y as i32, Tile::Empty);
                    }
                }
            }

            // Keep every spawn pocket open.
            for s in spawns.iter() {
                a.clear_area(s.x, s.y, TILE * 3.2, TILE * 3.2);
            }

            if !a.connected(&spawns) {
                continue;
            }
            let solid = a
                .tiles
                .iter()
                .filter(|t| t.solid())
                .count();
            if solid > (MAP_W * MAP_H) * 32 / 100 {
                continue;
            }
            return a;
        }

        // Guaranteed fallback: border + cross + a few cover blocks.
        let mut a = Arena {
            tiles: vec![Tile::Empty; MAP_W * MAP_H],
            seed: map_seed,
        };
        for x in 0..MAP_W {
            a.set(x as i32, 0, Tile::Steel);
            a.set(x as i32, MAP_H as i32 - 1, Tile::Steel);
        }
        for y in 0..MAP_H {
            a.set(0, y as i32, Tile::Steel);
            a.set(MAP_W as i32 - 1, y as i32, Tile::Steel);
        }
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
        a.fill(8, 6, 3, 2, Tile::Brick(52.0));
        a.fill(30, 6, 3, 2, Tile::Brick(52.0));
        a.fill(8, 20, 3, 2, Tile::Brick(52.0));
        a.fill(30, 20, 3, 2, Tile::Brick(52.0));
        for s in spawns.iter() {
            a.clear_area(s.x, s.y, TILE * 3.2, TILE * 3.2);
        }
        a
    }

    fn connected(&self, spawns: &[Vec2; 10]) -> bool {
        let mut seen = vec![false; MAP_W * MAP_H];
        let start_x = (spawns[0].x / TILE) as usize;
        let start_y = (spawns[0].y / TILE) as usize;
        if self.get(start_x as i32, start_y as i32).solid() {
            return false;
        }
        let mut stack = vec![(start_x, start_y)];
        seen[Self::idx(start_x, start_y)] = true;
        let mut count = 0usize;
        while let Some((x, y)) = stack.pop() {
            count += 1;
            for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                let nx = x as i32 + dx;
                let ny = y as i32 + dy;
                if nx <= 0 || ny <= 0 || nx >= MAP_W as i32 - 1 || ny >= MAP_H as i32 - 1 {
                    continue;
                }
                let i = Self::idx(nx as usize, ny as usize);
                if !seen[i] && !self.tiles[i].solid() {
                    seen[i] = true;
                    stack.push((nx as usize, ny as usize));
                }
            }
        }
        if count < (MAP_W * MAP_H) / 2 {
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
}
