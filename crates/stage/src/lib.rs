//! Scenes of the game on their way to the renderer: the ground, props, plants, lights, sky and
//! people. The command line and the window both draw with it.

mod account;
pub mod air;
mod army;
mod crowd;
pub mod day;
pub mod detail;
mod flames;
mod garment;
mod grass;
pub mod ground;
mod icon;
mod looks;
pub mod map;
mod map_ground;
pub mod map_light;
mod map_trees;
pub mod place;
pub mod remade;
pub mod resources;
pub mod scene;
mod shades;
pub mod shelf;
mod sky;
pub mod solid;
pub mod stage;
pub mod tableau;
pub mod techniques;
pub mod things;
pub mod visuals;

pub use flames::{Added, Fire, Flow, Source, Sprites, corner, eye};
pub use looks::{Look, Looks, seen_at};
