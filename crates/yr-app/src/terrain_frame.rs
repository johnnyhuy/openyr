//! Keep the static background separate from moving objects and UI.
//! Each live map owns one viewport. Headless frames use the same draw path.
use super::{App, CellKnowledge, PreparedBoundary, OWNER_PLAYER};

#[derive(Default)]
pub(super) struct TerrainFrame {
    key: Option<Viewport>,
    pixels: Vec<u8>,
    shroud: Option<Vec<u8>>,
}

#[derive(PartialEq)]
struct Viewport {
    size: (u32, u32),
    camera: (f32, f32, f32),
    shades: Option<Vec<CellKnowledge>>,
    edges: Vec<Option<PreparedBoundary>>,
}

impl TerrainFrame {
    pub(super) fn draw(
        &mut self,
        app: &App,
        map: &yr_render::RenderedMap,
        frame: &mut [u8],
        size: (u32, u32),
    ) -> Option<&[u8]> {
        let fw = size.0;
        let (mw, mh) = (map.width as i32, map.height as i32);
        let explored_terrain_fog = app.session.as_ref().is_some_and(|s| s.explored_terrain_fog);
        let mut shades = app
            .session
            .as_ref()
            .zip(map.terrain_coverage.as_ref())
            .filter(|(s, _)| s.sim.exploration_sight().is_some())
            .map(|(session, coverage)| {
                std::iter::once(CellKnowledge::Unexplored)
                    .chain(coverage.cells().iter().map(|&(x, y)| {
                        let shade = session
                            .sim
                            .cell_knowledge(OWNER_PLAYER, x, y)
                            .unwrap_or(CellKnowledge::Unexplored);
                        if !explored_terrain_fog && shade == CellKnowledge::Explored {
                            CellKnowledge::Visible
                        } else {
                            shade
                        }
                    }))
                    .collect()
            });
        // The resource owns a separate scenery slot. Hiding that slot
        // selects the underlying terrain and invalidates a stationary view.
        if let Some((coverage, grid)) = map
            .terrain_coverage
            .as_ref()
            .zip(app.session.as_ref().and_then(|s| s.sim.terrain()))
        {
            for slot in coverage.depleted_slots(grid) {
                let view = shades.get_or_insert_with(|| {
                    vec![CellKnowledge::Visible; coverage.cells().len() + 1]
                });
                view[slot] = CellKnowledge::Unexplored;
            }
        }
        let key = Viewport {
            size,
            camera: (app.view.cam_x, app.view.cam_y, app.view.zoom),
            shades,
            edges: app.prepared_boundaries(map, explored_terrain_fog),
        };
        if self.key.as_ref() == Some(&key) {
            frame.copy_from_slice(&self.pixels);
            return self.shroud.as_deref();
        }
        let terrain_shading =
            map.terrain_coverage
                .as_ref()
                .zip(key.shades.as_ref())
                .map(|(coverage, shades)| {
                    (
                        coverage.owners(),
                        shades,
                        coverage.scenery(),
                        coverage.ground(),
                    )
                });
        let boundary_edges = &key.edges;
        // The same edge covers the ground and overhanging sprites. Apply it
        // after drawing the world, before selection feedback and the sidebar.
        let mut shroud = terrain_shading
            .as_ref()
            .map(|_| vec![127u8; frame.len() / 4]);
        let columns: Vec<_> = (0..fw)
            .map(|x| {
                let mx = app.view.cam_x + x as f32 / app.view.zoom;
                if mx >= 0.0 {
                    mx as i32
                } else {
                    -1
                }
            })
            .collect();
        let colours = map.rgba.as_chunks::<4>().0;
        for (sy, row) in frame
            .as_chunks_mut::<4>()
            .0
            .chunks_exact_mut(fw.max(1) as usize)
            .enumerate()
        {
            let my = app.view.cam_y + sy as f32 / app.view.zoom;
            if my < 0.0 || my as i32 >= mh {
                row.fill([16, 16, 20, 255]);
                continue;
            }
            let offset = my as usize * mw as usize;
            for (sx, (out, &mx)) in row.iter_mut().zip(&columns).enumerate() {
                let dst = sy * fw as usize + sx;
                if (0..mw).contains(&mx) {
                    let pixel = offset + mx as usize;
                    let mut source = colours;
                    let mut geometric = 0u32;
                    let knowledge =
                        if let Some((owners, shades, scenery, ground)) = terrain_shading.as_ref() {
                            geometric = owners[pixel];
                            let mut knowledge = shades
                                .get(geometric as usize)
                                .copied()
                                .unwrap_or(CellKnowledge::Unexplored);
                            let scene = scenery[pixel];
                            // A known tree may colour scouted terrain, but its
                            // crown cannot open a hole in the shroud.
                            if scene != 0 && knowledge != CellKnowledge::Unexplored {
                                let object_knowledge = shades
                                    .get(scene as usize)
                                    .copied()
                                    .unwrap_or(CellKnowledge::Unexplored);
                                if object_knowledge == CellKnowledge::Unexplored {
                                    source = ground.as_chunks::<4>().0;
                                } else {
                                    knowledge = object_knowledge;
                                }
                            }
                            knowledge
                        } else {
                            CellKnowledge::Visible
                        };
                    *out = match knowledge {
                        CellKnowledge::Explored if explored_terrain_fog => {
                            let sample = source[pixel];
                            [sample[0] / 2, sample[1] / 2, sample[2] / 2, 255]
                        }
                        CellKnowledge::Visible | CellKnowledge::Explored => source[pixel],
                        CellKnowledge::Unexplored => [0, 0, 0, 255],
                    };
                    if knowledge == CellKnowledge::Unexplored {
                        if let Some(mask) = &mut shroud {
                            mask[dst] = 0;
                        }
                    } else if let (Some(prepared), Some(masks)) = (
                        boundary_edges
                            .get(geometric as usize)
                            .and_then(|edge| edge.as_ref()),
                        &app.boundary_masks,
                    ) {
                        let (lx, ly) = yr_render::boundary_mask_pixel(
                            (map.origin_x, map.origin_y),
                            map.scale,
                            prepared.cell,
                            prepared.level,
                            (mx, my as i32),
                        );
                        if let (Some(mask), Some(index)) =
                            (&mut shroud, masks.sample(prepared.edge, lx, ly))
                        {
                            mask[dst] = index;
                        }
                    }
                } else {
                    *out = [16, 16, 20, 255];
                }
            }
        }
        self.pixels.clear();
        self.pixels.extend_from_slice(frame);
        self.key = Some(key);
        self.shroud = shroud;
        self.shroud.as_deref()
    }
}
