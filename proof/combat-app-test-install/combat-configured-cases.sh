#!/usr/bin/env bash
set -euo pipefail

cases=(
  combat_depth_tests::retail_combat_art_respects_foreground_bodies_and_reconstructs_saved_flights
  death_tests::retail_infantry_death_composition_proof
  missile_tests::retail_animated_projectile_cycles_and_rebuilds_after_load
  missile_tests::retail_line_trails_follow_actual_flight_and_restart_after_load
  missile_tests::retail_missiles_draw_from_saved_motion_after_shooter_loss
  missile_tests::retail_projectile_trailers_follow_flight_and_rebuild_after_load
  render_tests::retail_native_detail_and_event_effect_proof
  smoke_tests::retail_damage_smoke_follows_health_movement_and_shared_composition
)
cargo test -p yr-app --bin openyr --locked -- --exact "${cases[@]}" --nocapture
