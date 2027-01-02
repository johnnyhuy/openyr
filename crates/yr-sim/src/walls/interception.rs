use super::WallHit;
use crate::{Fix, Projectile, Sim};
use std::cmp::Ordering;
use yr_rules::Rules;

impl Sim {
    /// Resolve the new flight policy after wall and warhead setup.
    pub fn configure_wall_interception(&mut self, rules: &Rules) {
        self.walls.intercepting = rules
            .weapons
            .iter()
            .filter(|weapon| {
                weapon.missile.is_none()
                    && weapon
                        .projectile
                        .as_deref()
                        .and_then(|id| rules.projectiles.get(id))
                        .is_some_and(|p| p.subject_to_walls == Some(true) && p.inviso != Some(true))
            })
            .map(yr_rules::WeaponType::source_id)
            .filter(|&id| {
                matches!(
                    self.walls.weapon_hit(Some(id)),
                    Some(WallHit::Wall | WallHit::Absolute)
                )
            })
            .collect();
    }

    pub fn has_wall_interception(&self) -> bool {
        !self.walls.intercepting.is_empty()
    }

    pub(crate) fn projectile_wall_contact(
        &self,
        shot: &Projectile,
        from: (Fix, Fix),
    ) -> Option<(Fix, Fix)> {
        let source = shot.origin?.weapon?;
        if !self.walls.intercepting.contains(&source)
            || self.walls.cells.is_empty()
            || shot.launch.is_some()
            || self.is_leap(shot)
        {
            return None;
        }
        first_contact(from, (shot.x, shot.y), |x, y| {
            let cell = u16::try_from(x).ok().zip(u16::try_from(y).ok());
            cell.is_some_and(|cell| self.walls.cells.contains_key(&cell))
        })
    }
}

// Walk the cells entered by the fixed-point segment in flight order. A
// crossing at an exact corner enters the diagonal cell, with no time
// spent in the adjacent cells that only touch the corner.
fn first_contact(
    from: (Fix, Fix),
    to: (Fix, Fix),
    blocked: impl Fn(i32, i32) -> bool,
) -> Option<(Fix, Fix)> {
    let width = i64::from(Fix::ONE.raw());
    let (x, y) = (i64::from(from.0.raw()), i64::from(from.1.raw()));
    let (dx, dy) = (i64::from(to.0.raw()) - x, i64::from(to.1.raw()) - y);
    let mut cell = (from.0.to_int_floor(), from.1.to_int_floor());
    let end = (to.0.to_int_floor(), to.1.to_int_floor());
    let step = (dx.signum() as i32, dy.signum() as i32);
    let mut next_x = ((i64::from(cell.0) + i64::from(dx > 0)) * width - x).abs();
    let mut next_y = ((i64::from(cell.1) + i64::from(dy > 0)) * width - y).abs();
    while cell != end {
        let crossing = if cell.0 == end.0 {
            Ordering::Greater
        } else if cell.1 == end.1 {
            Ordering::Less
        } else {
            (i128::from(next_x) * i128::from(dy.abs()))
                .cmp(&(i128::from(next_y) * i128::from(dx.abs())))
        };
        let (distance, axis_delta) = if crossing == Ordering::Greater {
            (next_y, dy.abs())
        } else {
            (next_x, dx.abs())
        };
        if crossing != Ordering::Greater {
            cell.0 += step.0;
            next_x += width;
        }
        if crossing != Ordering::Less {
            cell.1 += step.1;
            next_y += width;
        }
        if blocked(cell.0, cell.1) {
            let at = |start: i64, delta: i64, cell: i32| {
                let offset = i128::from(delta) * i128::from(distance) / i128::from(axis_delta);
                let edge = i64::from(cell) * width;
                // A negative-going crossing lies on the outside edge of
                // this cell. Place the impact one lepton inside for damage.
                Fix::from_raw((start + offset as i64).clamp(edge, edge + width - 1) as i32)
            };
            return Some((at(x, dx, cell.0), at(y, dy, cell.1)));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wall_contact_handles_corner_and_reverse_crossings() {
        let point = |x, y| (Fix::from_raw(x), Fix::from_raw(y));
        let from = point(128, 128);
        let to = point(640, 640);
        // The first boundary is a corner. Touching a side cell does not
        // stop the shot, but entering the diagonal cell does.
        let blocked = |x, y| matches!((x, y), (1, 0) | (1, 1));
        assert_eq!(first_contact(from, to, blocked), Some(point(256, 256)));
        assert_eq!(first_contact(to, from, blocked), Some(point(511, 511)));
        assert_eq!(first_contact(from, to, |x, y| (x, y) == (1, 0)), None);
    }
}
