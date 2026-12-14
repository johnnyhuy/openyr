//! Surface changes use the four original neighbours. Never feed an edge
//! chosen for one cell back into the decision for another.
use super::*;
use std::collections::BTreeMap;

type Position = (u16, u16);
type Changes = BTreeMap<(u32, u32), Vec<Position>>;

pub(super) fn changes(
    index: &TileSetIndex,
    cells: &[IsoTile],
    cancelled: &dyn Fn() -> bool,
) -> Result<Changes, String> {
    let mut changes = Changes::new();
    if index.transitions.is_empty() {
        return Ok(changes);
    }
    let mut grid = HashMap::new();
    for (i, cell) in cells.iter().enumerate() {
        if i.is_multiple_of(256) {
            check_render_cancel(cancelled)?;
        }
        // Duplicate coordinates make both the centre and its border ambiguous.
        grid.entry((cell.x, cell.y))
            .and_modify(|v| *v = None)
            .or_insert(Some(cell));
    }
    'cell: for (i, &cell) in cells.iter().enumerate() {
        if i.is_multiple_of(256) {
            check_render_cancel(cancelled)?;
        }
        let at = (cell.x, cell.y);
        if cell.subtile != 0 || grid[&at].is_none() {
            continue;
        }
        let from = cell.tile.unwrap_or(0);
        let Some(group) = index
            .transitions
            .iter()
            .find(|g| from == g.fill || g.edges.contains(&from))
        else {
            continue;
        };
        let mut mask = 0;
        for (bit, (dx, dy)) in [(0, -1), (1, 0), (0, 1), (-1, 0)].into_iter().enumerate() {
            let x = cell.x.checked_add_signed(dx);
            let y = cell.y.checked_add_signed(dy);
            let Some(Some(neighbour)) = x.zip(y).and_then(|pos| grid.get(&pos)) else {
                continue 'cell;
            };
            if neighbour.level != cell.level {
                continue 'cell;
            }
            let id = neighbour.tile.unwrap_or(0);
            if id != group.fill && !group.edges.contains(&id) && !group.joins.contains(&id) {
                mask |= 1 << bit;
            }
        }
        let to = if mask == 0 {
            group.fill
        } else if let Some(id) = group.edges.clone().nth(mask) {
            id
        } else {
            continue;
        };
        if from != to {
            changes.entry((from, to)).or_default().push(at);
        }
    }
    Ok(changes)
}

// Check each file pair once. The movement class can differ between a fill
// and its border. Gameplay still reads the original numbered file.
pub(super) fn resolve(
    templates: &HashMap<u32, Vec<TmpFile>>,
    changes: Changes,
    cancelled: &dyn Fn() -> bool,
) -> Result<HashMap<Position, u32>, String> {
    let mut resolved = HashMap::new();
    for ((from, to), cells) in changes {
        check_render_cancel(cancelled)?;
        let get = |id| templates.get(&id)?.first();
        let (Some(a), Some(b)) = (get(from), get(to)) else {
            continue;
        };
        if a.cells_x != 1 || a.cells_y != 1 || !flat_ground(a) || !same_layout(a, b) {
            continue;
        }
        for chunk in cells.chunks(256) {
            check_render_cancel(cancelled)?;
            resolved.extend(chunk.iter().map(|&pos| (pos, to)));
        }
    }
    Ok(resolved)
}
