//! A new skirmish reserves a clear yard for each side before placing escorts.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Layout {
    Varied { scatter: bool },
    Field,
    Grouped,
    Separate,
    LegacyYard,
}

// At 1x the trio projects to (0,5), (-15,-2) and (15,-2). Its
// offsets sum to zero on each axis. A pair uses any two slots.
const TRIO: [(i32, i32); 3] = [(40, 40), (-84, 44), (44, -84)];

fn slots(layout: Layout, size: usize, rng: &mut yr_sim::Rng) -> &'static [(i32, i32)] {
    match (layout, size) {
        (Layout::Varied { .. } | Layout::Field, 3) => &TRIO,
        (Layout::Varied { .. } | Layout::Field, 1) => {
            std::slice::from_ref(&TRIO[rng.below(3) as usize])
        }
        (Layout::Varied { .. }, 2) => match rng.below(3) {
            0 => &TRIO[..2],
            1 => &[TRIO[0], TRIO[2]],
            _ => &TRIO[1..],
        },
        (Layout::Field, 2) if rng.below(2) == 0 => &TRIO[..2],
        (Layout::Field, 2) => &[TRIO[0], TRIO[2]],
        // The first shared-tile saves put one member above the other two.
        (Layout::Grouped, 3) => &[(-64, -64), (-32, 96), (96, -32)],
        (Layout::Grouped, 2) => &[(-64, 64), (64, -64)],
        _ => &[(0, 0)],
    }
}

pub(super) struct Opening {
    pub owner: u8,
    pub yard: Deployment,
    pub vehicle_id: u32,
}

struct Start {
    owner: u8,
    yard: Deployment,
    side: Side,
    centre: StartCell,
}

fn nearby((x, y): StartCell, radius: i32) -> impl Iterator<Item = StartCell> {
    (0..=radius).flat_map(move |r| {
        (-r..=r).flat_map(move |dy| {
            (-r..=r).filter_map(move |dx| {
                if dx.abs().max(dy.abs()) != r {
                    return None;
                }
                Some((
                    u16::try_from(i32::from(x) + dx).ok()?,
                    u16::try_from(i32::from(y) + dy).ok()?,
                ))
            })
        })
    })
}

fn mobile_footprint(
    grid: &TerrainGrid,
    taken: &[StartCell],
    (x, y): StartCell,
    (w, h): (u16, u16),
) -> bool {
    grid.supports_mobile_start(x, y, w, h)
        && (y..y + h).all(|cy| (x..x + w).all(|cx| !taken.contains(&(cx, cy))))
}

impl Start {
    fn reserve(
        ctx: &mut PlaceCtx<'_>,
        side: Side,
        owner: u8,
        start: StartCell,
        legacy_mobile_start: bool,
    ) -> Result<Self, String> {
        let vehicle = side.force()[0];
        let building = side.buildings()[0];
        intern(ctx.kinds, vehicle);
        let yard = Deployment::load_pair(
            ctx.rules,
            ctx.kinds,
            vehicle,
            building,
            Role::ConstructionYard,
        )
        .ok_or_else(|| format!("Cannot deploy {vehicle} into {building} for this skirmish"))?;
        let (w, h) = (yard.building.w, yard.building.h);
        for centre in nearby(start, 15) {
            let Some((x, y)) = yard.building.deployment_origin(centre) else {
                continue;
            };
            if !ctx.grid.supports_foundation(x, y, w, h) {
                continue;
            }
            let cells = (y..y + h).flat_map(|cy| (x..x + w).map(move |cx| (cx, cy)));
            if cells.clone().any(|p| ctx.taken_cells.contains(&p)) {
                continue;
            }
            // Keep the clear yard reserved for the move after spawning. A
            // human can start on another cell within it when terrain blocks
            // deployment at the waypoint. Computers deploy on their first tick.
            let keep_start = owner == PLAYER
                && !legacy_mobile_start
                && centre != start
                && cells.clone().any(|p| p == start)
                && yard
                    .building
                    .deployment_origin(start)
                    .is_some_and(|origin| {
                        mobile_footprint(ctx.grid, ctx.taken_cells, origin, (w, h))
                    });
            ctx.taken_cells.extend(cells);
            return Ok(Self {
                owner,
                yard,
                side,
                centre: if keep_start { start } else { centre },
            });
        }
        Err(format!(
            "No clear space for {building} near start {start:?}"
        ))
    }

    fn groups(
        &self,
        grid: &TerrainGrid,
        taken: &mut HashSet<StartCell>,
        count: usize,
        layout: Layout,
        rng: &mut yr_sim::Rng,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<Group>, String> {
        let [mcv, _, vehicle, infantry] = self.side.force();
        let (vehicles, foot) = escorts(self.side, count);
        let roster = std::iter::repeat_n((vehicle, Loco::Track, 1), vehicles).chain(
            (0..foot)
                .step_by(3)
                .map(|i| (infantry, Loco::Foot, (foot - i).min(3))),
        );
        let mut groups = vec![Group {
            kind: mcv,
            loco: Loco::Track,
            cell: self.centre,
            anchor: self.centre,
            size: 1,
        }];
        let separate = matches!(layout, Layout::Separate | Layout::LegacyYard);
        let mut order = escort_order(self.centre, count, layout, rng, |(x, y)| {
            grid.passable(Loco::Track, x, y) && !taken.contains(&(x, y))
        });
        for (i, (kind, loco, size)) in roster.enumerate() {
            // Use a clear point before displacing anyone beside an obstruction.
            if matches!(layout, Layout::Varied { .. }) && i < order.len() {
                if let Some(offset) = order[i..]
                    .iter()
                    .position(|&(x, y)| grid.passable(loco, x, y) && !taken.contains(&(x, y)))
                {
                    order.swap(i, i + offset);
                }
            }
            let anchor = order[i % order.len()];
            let groups_at_anchor = if separate { size } else { 1 };
            for _ in 0..groups_at_anchor {
                if cancelled() {
                    return Err("Initial match placement cancelled".into());
                }
                let cell = nearby(anchor, 15)
                    .find(|&(x, y)| grid.passable(loco, x, y) && taken.insert((x, y)))
                    .ok_or_else(|| format!("No room for {kind} near {:?}", self.centre))?;
                groups.push(Group {
                    kind,
                    loco,
                    cell,
                    anchor,
                    size: if separate { 1 } else { size },
                });
            }
        }
        Ok(groups)
    }
}

const RING: [(i16, i16); 8] = [
    (-4, -4),
    (0, -4),
    (4, -4),
    (4, 0),
    (4, 4),
    (0, 4),
    (-4, 4),
    (-4, 0),
];

fn ring((x, y): StartCell, index: usize) -> StartCell {
    let (dx, dy) = RING[index % RING.len()];
    (x.saturating_add_signed(dx), y.saturating_add_signed(dy))
}

fn escort_order(
    centre: StartCell,
    count: usize,
    layout: Layout,
    rng: &mut yr_sim::Rng,
    clear: impl Fn(StartCell) -> bool,
) -> [StartCell; RING.len()] {
    let mut order = std::array::from_fn(|i| ring(centre, i));
    if !matches!(layout, Layout::Varied { .. }) || !order.iter().copied().any(&clear) {
        return order;
    }
    // In the six-unit samples the vehicles took consecutive clear points.
    // Shuffle the remaining points so the infantry can be on either flank.
    let free = if count == 6 && order.iter().copied().all(clear) {
        order.rotate_left(rng.below(RING.len() as u64) as usize);
        &mut order[3..]
    } else {
        &mut order[..]
    };
    for i in (1..free.len()).rev() {
        free.swap(i, rng.below((i + 1) as u64) as usize);
    }
    order
}

struct Group {
    kind: &'static str,
    loco: Loco,
    cell: StartCell,
    anchor: StartCell,
    size: usize,
}

impl Group {
    fn displaced_infantry(&self) -> bool {
        self.loco == Loco::Foot && self.cell != self.anchor
    }

    fn positions(
        &self,
        grid: &TerrainGrid,
        taken: &mut HashSet<StartCell>,
        rng: &mut yr_sim::Rng,
        spare_ring: Option<StartCell>,
        layout: Layout,
    ) -> [(Fix, Fix); 3] {
        let mut cells = [self.cell; 3];
        let mut together = self.size;
        if matches!(layout, Layout::Varied { .. } | Layout::Field) && self.size > 1 {
            let free =
                |&(x, y): &StartCell| grid.passable(Loco::Foot, x, y) && taken.insert((x, y));
            let mut separate = |cell| {
                together -= 1;
                cells[together] = cell;
            };
            if self.cell != self.anchor {
                // Prefer the eight neighbours of the obstruction. If the
                // entire ring is blocked, gather around the fallback tile.
                let (x, y) = self.cell;
                let origin = if x.abs_diff(self.anchor.0).max(y.abs_diff(self.anchor.1)) <= 1 {
                    self.anchor
                } else {
                    self.cell
                };
                nearby(origin, 1)
                    .filter(free)
                    .take(self.size - 1)
                    .for_each(&mut separate);
            } else if let Some(centre) = spare_ring {
                // A light opening can use spare points on the same ring.
                let start = if matches!(layout, Layout::Varied { .. }) {
                    rng.below(RING.len() as u64) as usize
                } else {
                    0
                };
                (0..RING.len())
                    .map(|i| ring(centre, start + i))
                    .filter(free)
                    .take(rng.below(self.size as u64) as usize)
                    .for_each(&mut separate);
            }
        }
        let mut places = cells.map(cell_centre);
        if self.loco == Loco::Foot {
            let group = slots(layout, together, rng);
            for (i, (x, y)) in places[..self.size].iter_mut().enumerate() {
                let (dx, dy) = if i < together {
                    group[i]
                } else {
                    slots(layout, 1, rng)[0]
                };
                *x += Fix::from_raw(dx);
                *y += Fix::from_raw(dy);
            }
        }
        places
    }
}

// On a partly occupied ring, displaced infantry can stand beside any of
// the eight points. Keep the local fallback for a completely blocked ring.
fn scatter_infantry(
    centre: StartCell,
    groups: &mut Vec<Group>,
    grid: &TerrainGrid,
    taken: &mut HashSet<StartCell>,
    rng: &mut yr_sim::Rng,
) {
    let Some(first) = groups.iter().find(|g| g.displaced_infantry()) else {
        return;
    };
    if !groups.iter().skip(1).any(|g| g.cell == g.anchor) {
        return;
    }
    let kind = first.kind;
    let mut count = 0;
    for group in groups.iter().filter(|g| g.displaced_infantry()) {
        // Release only this side's provisional infantry tiles. Other sides
        // already hold their construction sites and one tile per group.
        taken.remove(&group.cell);
        count += group.size;
    }
    let mut cells = std::collections::BTreeSet::new();
    for i in 0..RING.len() {
        for (x, y) in nearby(ring(centre, i), 1).skip(1) {
            if !taken.contains(&(x, y)) && grid.passable(Loco::Foot, x, y) {
                cells.insert((x, y));
            }
        }
    }
    // Draw distinct places, allowing up to three people to share a tile.
    // Keep the original reservations if the whole force cannot fit nearby.
    let mut pool: Vec<_> = cells.into_iter().flat_map(|c| [c; TRIO.len()]).collect();
    if pool.len() < count {
        taken.extend(
            groups
                .iter()
                .filter(|g| g.displaced_infantry())
                .map(|g| g.cell),
        );
        return;
    }
    let mut assignments = std::collections::BTreeMap::new();
    for _ in 0..count {
        let cell = pool.swap_remove(rng.below(pool.len() as u64) as usize);
        *assignments.entry(cell).or_insert(0) += 1;
    }
    groups.retain(|g| !g.displaced_infantry());
    for (cell, size) in assignments {
        taken.insert(cell);
        groups.push(Group {
            kind,
            loco: Loco::Foot,
            cell,
            anchor: cell,
            size,
        });
    }
}

pub(super) fn place_forces(
    ctx: &mut PlaceCtx<'_>,
    starts: impl Iterator<Item = (u8, Side, StartCell)>,
    layout: Layout,
    seed: u64,
    count: usize,
    commands: &mut Vec<Command>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<Opening>, String> {
    let bases = starts
        .map(|(owner, side, cell)| {
            Start::reserve(ctx, side, owner, cell, layout == Layout::LegacyYard)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut taken: HashSet<_> = ctx.taken_cells.iter().copied().collect();
    // Placement never consumes a draw from the match simulation.
    let mut rng = yr_sim::Rng::new(seed);
    // Reserve a place for every group on every side before using spare ground.
    let formations = bases
        .iter()
        .map(|base| base.groups(ctx.grid, &mut taken, count, layout, &mut rng, cancelled))
        .collect::<Result<Vec<_>, _>>()?;
    let mut openings = Vec::new();
    for (base, mut groups) in bases.into_iter().zip(formations) {
        if let Layout::Varied { scatter: true } = layout {
            scatter_infantry(base.centre, &mut groups, ctx.grid, &mut taken, &mut rng);
        }
        openings.push(Opening {
            owner: base.owner,
            yard: base.yard,
            vehicle_id: *ctx.next_id,
        });
        let last = groups.len() - 1;
        for (i, group) in groups.into_iter().enumerate() {
            let spare_ring = (i == last && last < RING.len()).then_some(base.centre);
            let places = group.positions(ctx.grid, &mut taken, &mut rng, spare_ring, layout);
            for &point in &places[..group.size] {
                if cancelled() {
                    return Err("Initial match placement cancelled".into());
                }
                place_unit(
                    ctx.kinds,
                    ctx.next_id,
                    ctx.rules,
                    group.kind,
                    point,
                    base.owner,
                    commands,
                )
                .ok_or_else(|| format!("Missing starting unit {}", group.kind))?;
            }
        }
    }
    Ok(openings)
}

// Observed escort counts on The Alamo. See docs/formats/skirmish-setup.md
// for the sampled slider values and the fallback for unmeasured settings.
fn escorts(side: Side, count: usize) -> (usize, usize) {
    match (side, count) {
        (Side::Soviet, 6) => (3, 2),
        (Side::Soviet, 10) => (4, 12),
        _ => (count / 2, count - count / 2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yr_sim::terrain::{Ground, Overlay};

    #[test]
    fn six_unit_starts_rotate_the_vehicles_and_use_all_three_pairs() {
        let fixed: [StartCell; RING.len()] = std::array::from_fn(|i| ring((8, 8), i));
        let mut starts = HashSet::new();
        let mut pairs = HashSet::new();
        for seed in 0..64 {
            let mut rng = yr_sim::Rng::new(seed);
            let old = escort_order((8, 8), 6, Layout::Field, &mut rng, |_| true);
            assert_eq!(old, fixed);
            assert_eq!(rng.state(), seed);
            let order = escort_order(
                (8, 8),
                6,
                Layout::Varied { scatter: true },
                &mut rng,
                |_| true,
            );
            let first = fixed.iter().position(|&p| p == order[0]).unwrap();
            starts.insert(first);
            for (i, p) in order[..3].iter().enumerate() {
                assert_eq!(*p, fixed[(first + i) % fixed.len()]);
            }
            assert_eq!(
                order.into_iter().collect::<HashSet<_>>(),
                HashSet::from(fixed)
            );
            pairs.insert(slots(Layout::Varied { scatter: true }, 2, &mut rng));
        }
        assert_eq!(starts.len(), fixed.len());
        assert_eq!(pairs.len(), 3);
        assert!(pairs.contains(&TRIO[1..]));
    }

    #[test]
    fn overflow_preserves_reservations_when_the_ring_is_cramped() {
        let grid = TerrainGrid::new(0, 0, 20, 20);
        let centre = (9, 9);
        let track = |p| Group {
            kind: "MTNK",
            loco: Loco::Track,
            cell: p,
            anchor: p,
            size: 1,
        };
        let foot = |cell| Group {
            kind: "E1",
            loco: Loco::Foot,
            cell,
            anchor: ring(centre, 0),
            size: 3,
        };
        let mut groups = vec![track(centre), track(ring(centre, 2)), foot((2, 2))];
        let mut taken: HashSet<_> = nearby(centre, 7).collect();
        let only = (13, 6);
        taken.remove(&only);
        let mut rng = yr_sim::Rng::new(1);
        scatter_infantry(centre, &mut groups, &grid, &mut taken, &mut rng);
        assert_eq!((groups[2].cell, groups[2].size), (only, 3));
        assert!(taken.contains(&only));
        assert!(!taken.contains(&(2, 2)));

        // A second side cannot take that tile. Its original fallback is
        // outside the ring and must stay reserved when no nearby place fits.
        let mut second = vec![track(centre), track(ring(centre, 4)), foot((3, 3))];
        let reserved = taken.clone();
        let before = rng.state();
        scatter_infantry(centre, &mut second, &grid, &mut taken, &mut rng);
        assert_eq!(second[2].cell, (3, 3));
        assert_eq!(taken, reserved);
        assert_eq!(rng.state(), before);
    }

    #[test]
    fn formation_protects_other_reservations_and_shares_the_last_available_tile() {
        let grid = TerrainGrid::new(0, 0, 8, 8);
        let group = Group {
            kind: "E1",
            loco: Loco::Foot,
            cell: (2, 2),
            anchor: (3, 3),
            size: 3,
        };
        let mut taken: HashSet<_> = nearby(group.anchor, 1).collect();
        let mut rng = yr_sim::Rng::new(42);
        let tile = |(x, y): (Fix, Fix)| (x.to_int_floor(), y.to_int_floor());
        let full = group.positions(&grid, &mut taken, &mut rng, None, Layout::Field);
        assert_eq!(full.map(tile), [(2, 2); 3]);
        assert_ne!(full[0], full[1]);
        assert_ne!(full[1], full[2]);
        assert_ne!(full[2], full[0]);

        taken.remove(&(4, 4));
        let partial = group.positions(&grid, &mut taken, &mut rng, None, Layout::Field);
        assert_eq!(partial.map(tile), [(2, 2), (2, 2), (4, 4)]);
        assert_ne!(partial[0], partial[1]);
        assert!(taken.contains(&(4, 4)));
    }

    #[test]
    fn formation_uses_both_pair_orientations_and_can_split_across_the_ring() {
        let grid = TerrainGrid::new(0, 0, 16, 16);
        let group = Group {
            kind: "E1",
            loco: Loco::Foot,
            cell: (12, 8),
            anchor: (12, 8),
            size: 2,
        };
        let mut seen = [false; 3];
        for seed in 0..16 {
            let mut taken = HashSet::from([group.cell]);
            let [a, b, _] = group.positions(
                &grid,
                &mut taken,
                &mut yr_sim::Rng::new(seed),
                Some((8, 8)),
                Layout::Field,
            );
            assert_ne!(a, b);
            if taken.len() == 2 {
                assert!(taken.contains(&(4, 4)));
                seen[2] = true;
            } else {
                assert_eq!((a.0 - b.0 + a.1 - b.1).raw(), 120);
                let dx = (b.0 - a.0 - b.1 + a.1).raw();
                assert_eq!(dx.abs(), 128);
                seen[usize::from(dx > 0)] = true;
            }
        }
        assert_eq!(seen, [true; 3]);
    }

    #[test]
    fn mobile_start_allows_deposits_and_blocked_dry_edges_but_checks_obstructions() {
        let mut grid = TerrainGrid::new(0, 0, 10, 10);
        let clear = |g: &TerrainGrid| mobile_footprint(g, &[], (3, 3), (4, 4));
        assert!(clear(&grid));
        for overlay in [Overlay::Ore, Overlay::Gem] {
            grid.set_resource(4, 6, overlay, 3);
            assert!(clear(&grid));
            assert!(!grid.supports_foundation(3, 3, 4, 4));
            assert!(!mobile_footprint(&grid, &[(6, 6)], (3, 3), (4, 4)));
        }
        assert!(!mobile_footprint(&grid, &[], (u16::MAX, 0), (4, 4)));
        grid.set_overlay(6, 5, Overlay::Wall);
        assert!(!clear(&grid));
        grid.set_overlay(6, 5, Overlay::None);
        grid.cell_mut(3, 6).unwrap().ramp = 1;
        assert!(!clear(&grid));
        grid.cell_mut(3, 6).unwrap().ramp = 0;
        let mut rules = yr_rules::LandRules::default();
        rules.rough.track = Some(yr_rules::Decimal::ZERO);
        grid.configure_land(&rules);
        grid.set_overlay(4, 6, Overlay::None);
        assert!(grid.supports_foundation(3, 3, 4, 4));
        grid.cell_mut(5, 6).unwrap().ground = Ground::Rough;
        assert!(clear(&grid));
        assert!(!grid.supports_foundation(3, 3, 4, 4));
        grid.cell_mut(5, 6).unwrap().ground = Ground::Beach;
        assert!(!clear(&grid));
        grid.cell_mut(5, 6).unwrap().ground = Ground::Water;
        assert!(!clear(&grid));
    }
}
