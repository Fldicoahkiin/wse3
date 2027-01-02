//! What a picture shows, apart from the game and from the renderer.

use crate::surfaces::Painted;
use glam::{Mat3, Quat, Vec3};
use openwarband_render::{
    Camera, EffectValues, Frame, Light, Over, Previous, Renderer, Report, Result, SheetId,
    TargetId, Visuals,
};
use openwarband_stage::{
    Sprites,
    stage::{Between, Moment},
};

/// A picture before it is drawn. Nothing changes it while the game goes on.
pub(crate) struct Sketch {
    /// How it is lit and what is done to it. What belongs to that in lists stands below.
    frame: Frame<'static>,
    lights: Vec<Light>,
    visuals: Option<(Visuals<'static>, Vec<EffectValues>)>,
    /// Some lights only shine on one thing each, see [`Frame::only_light`].
    has_own_lights: bool,
    has_previous: bool,
    /// The camera and the time of the picture before, unless this one has nothing to do with that.
    pub before: Option<(Camera, f32)>,
    /// Something that is done to the picture needs to know where everything was in the one before.
    pub looks_back: bool,
    pub moment: Moment,
    pub painted: Painted,
    pub sprites: Vec<Sprites>,
    pub sheets: Vec<SheetId>,
}

/// Metres that the eye moves, and the cosine of the angle that it turns by, from one picture to the next at most if it goes
/// there. Beyond that it is put there.
const LEAPS: (f32, f32) = (6.0, 0.5);

/// Between two cameras.
fn between(from: &Camera, to: &Camera, share: f32) -> Camera {
    let [a, b] = [from, to].map(|own| {
        let axes = [own.right, own.forward, own.up].map(Vec3::from);
        Quat::from_mat3(&Mat3::from_cols(axes[0], axes[1], axes[2]))
    });
    let axes = Mat3::from_quat(a.slerp(b, share));
    let mix = |a: f32, b: f32| a + (b - a) * share;
    Camera {
        position: Vec3::from(from.position).lerp(to.position.into(), share).into(),
        right: axes.x_axis.into(),
        forward: axes.y_axis.into(),
        up: axes.z_axis.into(),
        left_edge: mix(from.left_edge, to.left_edge),
        right_edge: mix(from.right_edge, to.right_edge),
        bottom_edge: mix(from.bottom_edge, to.bottom_edge),
        top_edge: mix(from.top_edge, to.top_edge),
        near: mix(from.near, to.near),
        far: mix(from.far, to.far),
    }
}

impl Sketch {
    /// Of a frame that shows a moment.
    pub fn new(frame: &Frame) -> Self {
        let Frame { lights, only_light, previous, visuals, .. } = *frame;
        let visuals = visuals.map(|Visuals { steps, effects, lamps, brightest, still, room }| {
            (Visuals { steps, effects: &[], lamps, brightest, still, room }, effects.to_vec())
        });
        Self {
            frame: frame.bare(),
            lights: lights.to_vec(),
            visuals,
            has_own_lights: !only_light.is_empty(),
            has_previous: previous.is_some(),
            before: None,
            looks_back: false,
            moment: Moment::default(),
            painted: Painted::default(),
            sprites: vec![],
            sheets: vec![],
        }
    }

    /// Whether the picture before leads to this one.
    pub fn goes_on(&self) -> bool {
        self.has_previous
    }

    /// Draws the moment itself.
    pub fn draw(&self, renderer: &mut Renderer, target: TargetId) -> Result<Report> {
        let moment = &self.moment;
        let previous =
            Previous { transforms: &moment.transforms_before, joints: &moment.joints_before };
        let values = self.painted.values();
        let frame = Frame {
            joints: &moment.joints,
            draws: &moment.draws,
            crowd: moment.crowd(),
            shades: moment.shades(),
            values: &values,
            previous: self.has_previous.then_some(previous),
            ..self.lit(self.frame)
        };
        self.render(renderer, target, &frame)
    }

    /// Works out the `index`-th picture so much of the way from the one before to this one, if the last one that was drawn
    /// was at the second share.
    pub fn between(&self, shares: [f32; 2], index: u32, out: &mut Between) -> Frame<'static> {
        self.moment.between(shares, out);
        let frame = Frame { index, ..self.frame };
        let Some((camera, time)) = self.before else { return frame };
        let to = frame.camera;
        let far = Vec3::from(camera.position).distance(to.position.into());
        let turned = Vec3::from(camera.forward).dot(to.forward.into());
        let [share, _] = shares;
        let goes = share < 1.0 && far < LEAPS.0 && turned > LEAPS.1;
        let camera = if goes { between(&camera, &to, share) } else { to };
        Frame { camera, time: time * (1.0 - share) + frame.time * share, ..frame }
    }

    /// Draws what [`Self::between`] has worked out.
    pub fn draw_between(
        &self,
        renderer: &mut Renderer,
        target: TargetId,
        (frame, shares): (&Frame<'static>, [f32; 2]),
        between: &Between,
    ) -> Result<Report> {
        let previous =
            Previous { transforms: &between.transforms_before, joints: &between.joints_before };
        let painted = self.painted.between(shares);
        let values = painted.values();
        let frame = Frame {
            joints: &between.joints,
            draws: &between.draws,
            crowd: self.moment.crowd_between(between),
            shades: self.moment.shades_between(between),
            values: &values,
            previous: (self.looks_back && frame.index > 0).then_some(previous),
            ..self.lit(*frame)
        };
        self.render(renderer, target, &frame)
    }

    /// A frame with the lights and the visuals of this picture.
    fn lit<'s>(&'s self, frame: Frame<'s>) -> Frame<'s> {
        let visuals = self.visuals.as_ref();
        Frame {
            lights: &self.lights,
            only_light: if self.has_own_lights { &self.moment.only_light } else { &[] },
            visuals: visuals.map(|(own, effects)| Visuals { effects, ..*own }),
            ..frame
        }
    }

    fn render(&self, renderer: &mut Renderer, target: TargetId, frame: &Frame) -> Result<Report> {
        let strokes: Vec<_> = self.sprites.iter().map(Sprites::stroke).collect();
        renderer.render_over(target, frame, Over { strokes: &strokes, sheets: &self.sheets })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_camera_between_two_others_looks_between_them() {
        let at = |x: f32, angle: f32, fov: f32| {
            let eye = Vec3::X * x;
            let way = Vec3::new(angle.sin(), angle.cos(), 0.2);
            Camera::look_at(eye, eye + way, fov, 1.5, 0.1, 100.0)
        };
        let middle = between(&at(1.0, 0.1, 0.8), &at(2.0, 0.3, 0.8), 0.5);
        let wanted = at(1.5, 0.2, 0.8);
        let apart = |a: [f32; 3], b: [f32; 3]| Vec3::from(a).distance(b.into());
        assert!(apart(middle.position, wanted.position) < 1e-5);
        assert!(apart(middle.forward, wanted.forward) < 1e-3);
        assert!(apart(middle.up, wanted.up) < 1e-3 && apart(middle.right, wanted.right) < 1e-3);
        assert!((middle.top_edge - wanted.top_edge).abs() < 1e-6);
    }

    #[test]
    fn what_is_painted_goes_to_another_thread() {
        fn goes<T: Send>() {}
        goes::<Sketch>();
        goes::<Renderer>();
    }
}
