//! A new skirmish reserves a clear yard for each side before placing escorts.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Layout {
    Grouped,
    Separate,
    LegacyYard,
}

// Offsets from the centre in 1/256 cell units. The isometric projection
// puts a pair side by side and a third member above the other two.
fn slots(size: usize) -> &'static [(i32, i32)] {
    match size {
        3 => &[(-64, -64), (-32, 96), (96, -32)],
        2 => &[(-64, 64), (64, -64)],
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

fn nearby((x, y): StartCell) -> impl Iterator<Item = StartCell> {
    (0..16i32).flat_map(move |r| {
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
        for centre in nearby(start) {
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

    fn place(
        self,
        ctx: &mut PlaceCtx<'_>,
        count: usize,
        layout: Layout,
        commands: &mut Vec<Command>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Opening, String> {
        let vehicle_id = *ctx.next_id;
        let [mcv, _, vehicle, infantry] = self.side.force();
        let (vehicles, foot) = escorts(self.side, count);
        let roster = std::iter::once((mcv, Loco::Track, 1))
            .chain(std::iter::repeat_n((vehicle, Loco::Track, 1), vehicles))
            .chain(
                (0..foot)
                    .step_by(3)
                    .map(|i| (infantry, Loco::Foot, (foot - i).min(3))),
            );
        let offsets = [
            (-4, -4),
            (0, -4),
            (4, -4),
            (4, 0),
            (4, 4),
            (0, 4),
            (-4, 4),
            (-4, 0),
        ];
        let mut taken: HashSet<_> = ctx.taken_cells.iter().copied().collect();
        for (i, (kind, loco, size)) in roster.enumerate() {
            let mut cell = self.centre;
            for member in 0..size {
                if cancelled() {
                    return Err("Initial match placement cancelled".into());
                }
                // Old saves reserved one cell per person around the same anchor.
                if i > 0 && (member == 0 || layout != Layout::Grouped) {
                    let (dx, dy) = offsets[(i - 1) % offsets.len()];
                    let anchor = (
                        self.centre.0.saturating_add_signed(dx),
                        self.centre.1.saturating_add_signed(dy),
                    );
                    cell = nearby(anchor)
                        .find(|&(x, y)| ctx.grid.passable(loco, x, y) && taken.insert((x, y)))
                        .ok_or_else(|| format!("No room for {kind} near {:?}", self.centre))?;
                    ctx.taken_cells.push(cell);
                }
                let (x, y) = cell_centre(cell);
                let (dx, dy) = if layout == Layout::Grouped {
                    slots(size)[member]
                } else {
                    (0, 0)
                };
                place_unit(
                    ctx.kinds,
                    ctx.next_id,
                    ctx.rules,
                    kind,
                    (x + Fix::from_raw(dx), y + Fix::from_raw(dy)),
                    self.owner,
                    commands,
                )
                .ok_or_else(|| format!("Missing starting unit {kind}"))?;
            }
        }
        Ok(Opening {
            owner: self.owner,
            yard: self.yard,
            vehicle_id,
        })
    }
}

pub(super) fn place_forces(
    ctx: &mut PlaceCtx<'_>,
    starts: impl Iterator<Item = (u8, Side, StartCell)>,
    layout: Layout,
    count: usize,
    commands: &mut Vec<Command>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<Opening>, String> {
    let bases = starts
        .map(|(owner, side, cell)| {
            Start::reserve(ctx, side, owner, cell, layout == Layout::LegacyYard)
        })
        .collect::<Result<Vec<_>, _>>()?;
    bases
        .into_iter()
        .map(|base| base.place(ctx, count, layout, commands, cancelled))
        .collect()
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
