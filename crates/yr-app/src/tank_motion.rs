#[cfg(test)]
mod tests {
    use yr_render::png;
    use yr_render::sprites::{InfantryAnimation, SpriteBank, TurretPose};
    use yr_sim::terrain::Loco;
    use yr_sim::{Command, Fix, Role, Sim, WeaponSpec, OWNER_ENEMY, OWNER_PLAYER};

    #[test]
    fn grizzly_drive_and_shot_frames() {
        let Some(dir) = std::env::var_os("OPENYR_TANK_DUMP") else {
            return;
        };
        let install = super::super::retail_directory();
        if !install.is_dir() {
            return;
        }
        let mut sim = Sim::new(1);
        let verses = [yr_rules::Decimal::ONE; yr_sim::combat::ARMOR_COUNT];
        let weapon = WeaponSpec {
            source: None,
            damage: 40,
            rof_ticks: 20,
            range: Fix::from_int(3),
            projectile_speed: Fix::ZERO,
            verses,
        };
        sim.step(&[
            Command::Spawn {
                kind: 1,
                x: Fix::from_raw(128),
                y: Fix::from_raw(128 + 256),
                loco: Loco::Track,
                speed: Fix::from_raw(48),
                hp: 300,
                armor: 0,
                weapon: Some(weapon),
            },
            Command::SetDrive {
                id: 1,
                rot: 5,
                turret: true,
            },
            Command::SetMapUnitFacing { id: 1, facing: 0 },
            Command::AssignOwner {
                id: 1,
                owner: OWNER_PLAYER,
            },
            Command::PlaceBuilding {
                kind: 2,
                x: 8,
                y: 0,
                w: 2,
                h: 2,
                hp: 200,
                armor: 0,
                power: 0,
                owner: OWNER_ENEMY,
                role: Role::Combat,
            },
        ]);
        let building = sim.buildings()[0].id;
        let mut samples = Vec::new();
        sim.step(&[Command::Attack {
            id: 1,
            target: building,
        }]);
        samples.push(sample(&sim));
        for _ in 0..90 {
            if sim.buildings()[0].hp < 200 && samples.len() > 8 {
                samples.push(sample(&sim));
                break;
            }
            sim.step(&[]);
            samples.push(sample(&sim));
        }
        assert!(
            samples.iter().any(|s| s.shots > 0),
            "the drive should end in a shot"
        );
        let root = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&root).unwrap();
        let mut bank = SpriteBank::open(install.to_str().unwrap(), "EB1.MMX").unwrap();
        let remap = [40, 90, 220];
        let (cw, ch) = (720u32, 420u32);
        let plant = bank
            .get_building(
                "GAPOWR",
                remap,
                yr_render::sprites::BuildingAnimation {
                    powered: true,
                    ..yr_render::sprites::BuildingAnimation::default()
                },
            )
            .expect("power plant")
            .layers
            .into_iter()
            .map(CloneParts::clone_parts)
            .collect::<Vec<_>>();
        let (bx, by) = ground(8 * 256 + 128, 128);
        for (i, sample) in samples.iter().enumerate() {
            let sprite = bank
                .get_aimed_at(
                    "MTNK",
                    sample.facing,
                    TurretPose {
                        aim: sample.aim,
                        recoil: sample.recoil,
                    },
                    remap,
                    InfantryAnimation::default(),
                    0,
                )
                .expect("grizzly")
                .clone_parts();
            let mut canvas = vec![24u8; (cw * ch * 4) as usize];
            for px in canvas.chunks_mut(4) {
                px.copy_from_slice(&[28, 32, 28, 255]);
            }
            for layer in &plant {
                stamp(&mut canvas, cw, ch, layer, bx, by);
            }
            let (ax, ay) = ground(sample.x, sample.y);
            stamp(&mut canvas, cw, ch, &sprite, ax, ay);
            let path = root.join(format!("drive-{i:02}.png"));
            std::fs::write(&path, png::encode_rgba(cw, ch, &canvas)).unwrap();
        }
        println!("wrote {} drive frames to {}", samples.len(), root.display());
    }

    struct Sample {
        x: i32,
        y: i32,
        facing: u8,
        aim: u8,
        shots: u32,
        recoil: bool,
    }

    fn sample(sim: &Sim) -> Sample {
        let u = &sim.units()[0];
        let since = u
            .weapon
            .map(|w| w.rof_ticks.saturating_sub(u.cooldown))
            .unwrap_or(99);
        Sample {
            x: u.x.raw(),
            y: u.y.raw(),
            facing: u.facing,
            aim: u.aim_heading(),
            shots: u.shots,
            recoil: u.shots > 0 && since < yr_render::BARREL_RECOIL_TICKS,
        }
    }

    struct Parts {
        w: u32,
        h: u32,
        ax: i32,
        ay: i32,
        rgba: Vec<u8>,
    }

    trait CloneParts {
        fn clone_parts(&self) -> Parts;
    }

    impl CloneParts for yr_render::sprites::Sprite {
        fn clone_parts(&self) -> Parts {
            Parts {
                w: self.w,
                h: self.h,
                ax: self.ax,
                ay: self.ay,
                rgba: self.rgba.clone(),
            }
        }
    }

    fn ground(x: i32, y: i32) -> (i32, i32) {
        let cx = x as f32 / 256.0;
        let cy = y as f32 / 256.0;
        let sx = (cx - cy) * 28.0;
        let sy = (cx + cy) * 14.0;
        (90 + sx as i32, 250 + sy as i32)
    }

    fn stamp(canvas: &mut [u8], cw: u32, ch: u32, sprite: &Parts, ax: i32, ay: i32) {
        for y in 0..sprite.h {
            for x in 0..sprite.w {
                let s = ((y * sprite.w + x) * 4) as usize;
                let a = sprite.rgba[s + 3];
                if a == 0 {
                    continue;
                }
                let dx = ax - sprite.ax + x as i32;
                let dy = ay - sprite.ay + y as i32;
                if dx < 0 || dy < 0 || dx >= cw as i32 || dy >= ch as i32 {
                    continue;
                }
                let d = ((dy as u32 * cw) + dx as u32) as usize * 4;
                let t = u32::from(a);
                for c in 0..3 {
                    let dst = u32::from(canvas[d + c]);
                    let src = u32::from(sprite.rgba[s + c]);
                    canvas[d + c] = ((src * t + dst * (255 - t)) / 255) as u8;
                }
                canvas[d + 3] = 255;
            }
        }
    }
}
