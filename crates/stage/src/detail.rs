//! Which level of detail everything is drawn with.
//!
//! What counts is how far away its place is, and not how large it is. Everything on somebody has the level that his own
//! place gives him.

use glam::Vec3;
use openwarband_render::Camera;

/// Below each of these values one more level is left out, from level 1 on.
const LIMITS: [f32; 4] = [0.01, 0.0025, 0.000_625, 0.000_156_25];
/// Half of the width and the height of a picture that changes nothing, in pixels.
const USUAL_SIZE: f32 = 1150.0;
/// Degrees from the lower to the upper edge of the picture as long as nobody zooms.
const USUAL_ANGLE: f32 = 75.0;
/// What counts as the zoom while somebody talks.
const TALKING: f32 = 2.0;
/// Shows everything in full for three kilometres. The windows for people and things have it, and tableaus.
const IN_FULL: f32 = 100_000.0;

/// What a picture shows, as far as levels of detail depend on it.
#[derive(Clone, Copy, Debug)]
pub struct Sight {
    /// Width and height in pixels.
    pub size: [u32; 2],
    /// `character_detail` of the original, from 0 to 1.
    pub detail: f32,
    /// It shows somebody who talks.
    pub talks: bool,
}

/// The eye, and how far it sees things in full.
#[derive(Clone, Copy, Debug)]
pub struct Eye {
    pub(crate) position: Vec3,
    scale: f32,
}

impl Eye {
    pub fn new(camera: &Camera, sight: &Sight) -> Self {
        let [top, bottom] =
            [camera.top_edge, -camera.bottom_edge].map(|edge| (edge / camera.near).atan());
        let zoom =
            if sight.talks { TALKING } else { USUAL_ANGLE / (top + bottom).to_degrees().max(1e-3) };
        let [width, height] = sight.size.map(|edge| edge as f32);
        let scale = (0.75 + 0.5 * sight.detail) * (width + height) / 2.0 / USUAL_SIZE * zoom;
        Self { position: camera.position.into(), scale }
    }

    /// One that sees everything in full.
    pub fn in_full(camera: &Camera) -> Self {
        Self { position: camera.position.into(), scale: IN_FULL }
    }

    /// The level of something that is at this place. Whatever has fewer of them is drawn with its last one.
    pub fn level(&self, place: Vec3) -> usize {
        let value = self.scale / self.position.distance_squared(place).max(1.0);
        LIMITS.iter().filter(|limit| value < **limit).count()
    }
}

/// The one of these levels that is drawn when somebody asks for a number: the next finer one if it is not there.
pub(crate) fn pick<T>(levels: &[(usize, T)], wanted: usize) -> Option<&T> {
    let found = levels.iter().rfind(|(number, _)| *number <= wanted).or(levels.first());
    found.map(|(_, level)| level)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE: [u32; 2] = [1920, 1080];

    fn camera(degrees: f32) -> Camera {
        Camera::look_at(Vec3::ZERO, Vec3::Y, degrees.to_radians(), 16.0 / 9.0, 0.1, 1250.0)
    }

    /// Where levels 1 to 4 begin, in tenths of a metre.
    fn begin(eye: &Eye) -> [u32; 4] {
        [1, 2, 3, 4].map(|level| {
            let is_there = |at: &u32| eye.level(Vec3::Y * *at as f32 / 10.0) >= level;
            (0..40_000).find(is_there).unwrap()
        })
    }

    fn at(size: [u32; 2], detail: f32, degrees: f32) -> [u32; 4] {
        begin(&Eye::new(&camera(degrees), &Sight { size, detail, talks: false }))
    }

    /// The distances are `sqrt(scale / limit)`, with `scale` as in the description of the original, rounded up.
    #[test]
    fn coarser_levels_begin_where_the_original_has_them() {
        // 11.42, 22.84, 45.68 and 91.37 metres, as in the table there.
        assert_eq!(at(WIDE, 0.5, 75.0), [115, 229, 457, 914]);
        // With 0 for `character_detail` and with 1.
        assert_eq!(at(WIDE, 0.0, 75.0), [99, 198, 396, 792]);
        assert_eq!(at(WIDE, 1.0, 75.0), [128, 256, 511, 1022]);
        // Smaller and larger pictures.
        assert_eq!(at([1280, 720], 0.5, 75.0), [94, 187, 374, 747]);
        assert_eq!(at([3840, 2160], 0.5, 75.0), [162, 324, 647, 1293]);
        // With all of the zoom it is 2.03 times as much.
        assert_eq!(at(WIDE, 0.5, 37.0), [163, 326, 651, 1301]);
        let talk = Sight { size: WIDE, detail: 0.5, talks: true };
        assert_eq!(begin(&Eye::new(&camera(50.0), &talk)), [162, 324, 647, 1293]);
    }

    #[test]
    fn windows_for_people_and_things_show_them_in_full() {
        let eye = Eye::in_full(&camera(75.0));
        assert_eq!([0.0, 100.0, 3162.0, 3163.0].map(|at| eye.level(Vec3::X * at)), [0, 0, 0, 1]);
    }

    #[test]
    fn whatever_has_fewer_levels_is_drawn_with_its_last_one() {
        let all = [(0, 'a'), (1, 'b'), (3, 'd')];
        assert_eq!(
            [0, 1, 2, 3, 4].map(|wanted| *pick(&all, wanted).unwrap()),
            ['a', 'b', 'b', 'd', 'd']
        );
        assert_eq!(pick(&[(0, 'a')], 4), Some(&'a'));
        assert_eq!(pick::<char>(&[], 0), None);
    }
}
