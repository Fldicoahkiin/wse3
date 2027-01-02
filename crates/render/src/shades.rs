//! Shadows of people on what stands still: a small picture of each of them as the sun sees him.
//!
//! A picture stays until somebody asks for another one, and goes with him until then. From afar a sheet with the outline of
//! somebody takes its place. Surfaces look up in a grid of cells which of them reach there, so the others cost nothing.

use crate::{
    Affine, Draw, Error, Result, TextureId,
    gpu::{
        Bindings, Blend, Buffer, BufferKind, Depth, Device, DrawCall, Format, Pipeline,
        PipelineDesc, Resource, Texture, TextureDesc,
    },
    picture::Groups,
    shader::Shader,
};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec2, Vec3, Vec4};

/// People who can have a shade in the same frame.
pub const MOST_SHADES: usize = 128;
/// All of their pictures lie in one image, so many across and down.
const ACROSS: usize = 16;
const DOWN: usize = MOST_SHADES / ACROSS;
/// Cells along each edge of the grid.
const CELLS: usize = 32;
/// Texels around the edge of a picture that stay empty, for its blurred edge.
const MARGIN: f32 = 2.0;

/// The shadow of somebody on everything that stands still and lies behind him.
#[derive(Clone, Debug, PartialEq)]
pub struct Shade {
    /// Which of the [`MOST_SHADES`] pictures is his. Nobody else has it in the same frame.
    pub slot: u32,
    /// The name of what the picture shows. With a new one it is drawn anew, and no two pictures ever have the same one.
    pub name: u64,
    /// Where he is in this frame, and where he is for the draws. The picture goes with him.
    pub place: Vec3,
    pub taken: Vec3,
    /// The share of the light that the picture and the sheet take away, from 0 to 1.
    pub strength: [f32; 2],
    /// What he is made of, in [`Shades::draws`]: the first one of his body, the first one of what he holds and carries, and
    /// the one behind the last. The sheet covers his body alone.
    pub draws: [u32; 3],
}

/// The shades of a frame. They need a directional light that casts shadows.
#[derive(Clone, Copy, Debug)]
pub struct Shades<'a> {
    pub list: &'a [Shade],
    /// What the pictures show. These draws are in no other pass. Their joints stand in the list beside them.
    pub draws: &'a [Draw],
    pub joints: &'a [Affine],
    /// Its alpha is the outline. Red of the same point is mixed with it.
    pub sheet: Option<TextureId>,
    /// Where the outline lies on it: from the left to the right and from the top to the bottom, as shares of its width and
    /// height. It is put onto the body of each of them, as the light sees it.
    pub outline: [[f32; 2]; 2],
    /// Texels along the edge of a picture.
    pub edge: u32,
    /// Five points of a picture are mixed: the one that is asked for, and four others that lie beside it by these shares of
    /// its side at its upper edge. They come nearer by the square of the way down to its lower edge.
    pub taps: [[f32; 2]; 4],
    /// Of [`Frame::draws`](crate::Frame::draws) the first one that belongs to people, and the one behind the last. No shade
    /// falls on them, and neither on a [crowd](crate::Frame::crowd) or on anything with joints.
    pub people: [u32; 2],
}

/// To the right, up and towards the light, for a picture that looks along it. Up is as near to the sky as can be.
pub fn light_axes(towards: Vec3) -> [Vec3; 3] {
    let towards = towards.normalize_or(Vec3::Z);
    let pole = if towards.z.abs() < 0.9999 { Vec3::Z } else { Vec3::Y };
    let across = pole.cross(towards).normalize();
    [across, towards.cross(across), towards]
}

/// A box: its middle, and how far it goes to each side.
pub(crate) type Room = [Vec3; 2];

/// What a picture shows, and where it lies.
#[derive(Clone, Copy)]
struct Kept {
    name: u64,
    /// From the place of somebody to the middle of his picture.
    middle: Vec3,
    /// Half of its side and half of how deep it is, in metres.
    half: f32,
    deep: f32,
    /// From its middle to that of the sheet, to the right and up across the light, and half of the width and height of the
    /// sheet.
    sheet: [f32; 4],
}

impl Kept {
    /// A picture of somebody who takes up so much room with all that he has, and so much without what he holds.
    fn new(
        name: u64,
        place: Vec3,
        [all, body]: [Room; 2],
        shades: &Shades,
        axes: &[Vec3; 3],
    ) -> Self {
        let reach = |[_, extent]: Room| axes.map(|axis| axis.abs().dot(extent));
        let ([wide, high, deep], [body_wide, body_high, _]) = (reach(all), reach(body));
        let [across, down] = shades.outline;
        let half = [body_wide / (across[1] - across[0]), body_high / (down[1] - down[0])];
        // The outline does not have to be in the middle of the sheet.
        let way = body[0] - all[0];
        let aside = axes[0].dot(way) + (1.0 - across[0] - across[1]) * half[0];
        let above = axes[1].dot(way) + (down[0] + down[1] - 1.0) * half[1];
        let edge = shades.edge as f32;
        Self {
            name,
            middle: all[0] - place,
            half: (wide.max(high) * edge / (edge - 2.0 * MARGIN)).max(1e-2),
            deep: deep.max(1e-2),
            sheet: [aside, above, half[0], half[1]],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ShadeConstants {
    picture: [f32; 4],
    sheet: [f32; 4],
    strength: [f32; 4],
}

/// `Shades` of `scene.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Constants {
    axes: [[f32; 4]; 3],
    cells: [f32; 4],
    tiles: [f32; 4],
    taps: [[f32; 4]; 2],
    list: [ShadeConstants; MOST_SHADES],
    reach: [[[u32; 4]; CELLS]; CELLS],
}

/// `Tile` of `shade_clear.wgsl`, which begins like the cascade of `shadow.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct TileConstants {
    view_projection: [[f32; 4]; 4],
    place: [f32; 4],
}

/// The pictures of a renderer.
pub(crate) struct Pictures {
    /// The image with all of them, and the texels along the edge of each.
    texture: Option<(Texture, u32)>,
    /// Nothing has been drawn into it yet.
    is_new: bool,
    clear: Pipeline,
    kept: [Option<Kept>; MOST_SHADES],
    views: Vec<Buffer>,
    constants: Buffer,
    written: Box<Constants>,
}

/// A rectangle across the light: its lower left and its upper right corner.
fn around(center: [f32; 2], half: [f32; 2]) -> [[f32; 2]; 2] {
    [[center[0] - half[0], center[1] - half[1]], [center[0] + half[0], center[1] + half[1]]]
}

impl Pictures {
    pub fn new(device: &mut dyn Device) -> Result<Self> {
        let size = size_of::<Constants>() as u64;
        let constants = device.create_buffer(BufferKind::Storage, size, &[], true)?;
        let written = Box::new(Zeroable::zeroed());
        let shader = Shader::parse("shade clear", &[include_str!("shaders/shade_clear.wgsl")])?;
        let clear = device.create_pipeline(&PipelineDesc {
            shader: &shader,
            vertex: "vertex",
            fragment: Some("clear"),
            streams: &[],
            colors: &[Format::R8],
            depth: Depth::Off,
            blend: Blend::Replace,
            two_sided: true,
        })?;
        let (texture, kept, views) = (None, [None; MOST_SHADES], vec![]);
        Ok(Self { texture, is_new: false, clear, kept, views, constants, written })
    }

    pub fn check(shades: &Shades) -> Result<()> {
        let fits = |own: &Shade| {
            let [first, extra, end] = own.draws;
            (own.slot as usize) < MOST_SHADES
                && own.place.is_finite()
                && own.taken.is_finite()
                && own.strength.iter().all(|own| (0.0..=1.0).contains(own))
                && first <= extra
                && extra <= end
                && end as usize <= shades.draws.len()
        };
        let [across, down] = shades.outline;
        let joints = shades.joints.len();
        let holds = |draw: &Draw| (draw.joints.first + draw.joints.count) as usize <= joints;
        if shades.list.len() <= MOST_SHADES
            && (16..=1024).contains(&shades.edge)
            && across[0] < across[1]
            && down[0] < down[1]
            && shades.list.iter().all(fits)
            && shades.draws.iter().all(holds)
        {
            return Ok(());
        }
        Err(Error::Invalid(format!("the shadows of {} people", shades.list.len())))
    }

    /// Whether the picture that is kept shows something else.
    pub fn is_old(&self, shade: &Shade, edge: u32) -> bool {
        self.texture.is_none_or(|(_, known)| known != edge)
            || self.kept[shade.slot as usize].is_none_or(|kept| kept.name != shade.name)
    }

    /// The image with all pictures, and whether it has to be emptied first.
    pub fn image(
        &mut self,
        device: &mut dyn Device,
        groups: &mut Groups,
        edge: u32,
    ) -> Result<(Texture, bool)> {
        if let Some((texture, known)) = self.texture {
            if known == edge {
                return Ok((texture, std::mem::take(&mut self.is_new)));
            }
            groups.clear(device);
            device.destroy_texture(texture);
        }
        let size = [ACROSS, DOWN].map(|count| count as u32 * edge);
        let texture = device.create_texture(&TextureDesc::target(size, Format::R8))?;
        (self.texture, self.kept) = (Some((texture, edge)), [None; MOST_SHADES]);
        Ok((texture, true))
    }

    /// The image if there is one.
    pub fn latest(&self) -> Option<Texture> {
        self.texture.map(|(texture, _)| texture)
    }

    pub fn constants(&self) -> Buffer {
        self.constants
    }

    /// The call that empties the place of a picture, whose view this is.
    pub fn emptied(
        &self,
        device: &mut dyn Device,
        groups: &mut Groups,
        view: Buffer,
    ) -> Result<DrawCall> {
        let bindings: Bindings = groups.get(device, self.clear, &[Resource::Buffer(view)])?;
        Ok(DrawCall {
            pipeline: self.clear,
            bindings: [Some(bindings), None, None, None],
            streams: [None; 2],
            indices: None,
            count: 6,
            first_instance: 0,
            instances: 1,
            arguments: None,
        })
    }

    /// World to clip space of a picture that is about to be drawn, of somebody who takes up so much room with all that he has,
    /// and so much without what he holds.
    pub fn view(
        &mut self,
        device: &mut dyn Device,
        (shade, rooms): (&Shade, [Room; 2]),
        shades: &Shades,
        axes: &[Vec3; 3],
    ) -> Result<Buffer> {
        let slot = shade.slot as usize;
        let kept = Kept::new(shade.name, shade.taken, rooms, shades, axes);
        let middle = shade.taken + kept.middle;
        while self.views.len() <= slot {
            let size = size_of::<TileConstants>() as u64;
            self.views.push(device.create_buffer(BufferKind::Uniform, size, &[], true)?);
        }
        let [across, up, towards] = *axes;
        let row = |axis: Vec3, half: f32| (axis / half).extend(-axis.dot(middle) / half);
        // Depth is 1 towards the light.
        let depth = row(towards, 2.0 * kept.deep) + Vec4::W * 0.5;
        let rows = [row(across, kept.half), row(up, kept.half), depth, Vec4::W];
        let view = Mat4::from_cols_array_2d(&rows.map(|row| row.to_array())).transpose();
        // Its place among the others. The first one is at the upper left.
        let scale = Vec2::new(1.0 / ACROSS as f32, 1.0 / DOWN as f32);
        let at = Vec2::new((slot % ACROSS) as f32, (slot / ACROSS) as f32) * 2.0 + 1.0;
        let middle = (at * scale - 1.0) * Vec2::new(1.0, -1.0);
        let place =
            Mat4::from_translation(middle.extend(0.0)) * Mat4::from_scale(scale.extend(1.0));
        let constants = TileConstants {
            view_projection: (place * view).to_cols_array_2d(),
            place: [middle.x, middle.y, scale.x, scale.y],
        };
        device.write_buffer(self.views[slot], bytemuck::bytes_of(&constants))?;
        self.kept[slot] = Some(kept);
        Ok(self.views[slot])
    }

    /// Tells the surfaces where the shades of a frame are.
    pub fn write(
        &mut self,
        device: &mut dyn Device,
        shades: &Shades,
        axes: &[Vec3; 3],
    ) -> Result<()> {
        let out = &mut *self.written;
        out.axes = axes.map(|axis| axis.extend(0.0).to_array());
        let [[a, b], [c, d], [e, f], [g, h]] = shades.taps;
        out.taps = [[a, b, c, d], [e, f, g, h]];
        // A little less than a picture, so that nothing of its neighbours comes in.
        let inside = 0.5 / shades.edge as f32;
        out.tiles = [1.0 / ACROSS as f32, 1.0 / DOWN as f32, inside, ACROSS as f32];
        let all: Vec<_> = (shades.list.iter())
            .filter_map(|own| {
                let kept = self.kept[own.slot as usize].filter(|kept| kept.name == own.name)?;
                Some((own, kept, axes.map(|axis| axis.dot(own.place + kept.middle))))
            })
            .collect();
        // What each of them covers, with its sheet if that counts.
        let covers = all.iter().map(|(own, kept, [x, y, _])| {
            let [aside, above, wide, high] = kept.sheet;
            let picture = around([*x, *y], [kept.half; 2]);
            let sheet = around([x + aside, y + above], [wide, high]);
            match own.strength {
                [_, sheet_counts] if sheet_counts <= 0.0 => picture,
                [picture_counts, _] if picture_counts <= 0.0 => sheet,
                _ => [
                    [0, 1].map(|n| picture[0][n].min(sheet[0][n])),
                    [0, 1].map(|n| picture[1][n].max(sheet[1][n])),
                ],
            }
        });
        let covers: Vec<_> = covers.collect();
        let low = [0, 1].map(|n| covers.iter().map(|own| own[0][n]).fold(f32::MAX, f32::min));
        let high = [0, 1].map(|n| covers.iter().map(|own| own[1][n]).fold(f32::MIN, f32::max));
        let scale = [0, 1].map(|n| CELLS as f32 / (high[n] - low[n]).max(1e-3));
        out.cells = [low[0], low[1], scale[0], scale[1]];
        out.reach = [[[0; 4]; CELLS]; CELLS];
        for (n, ((own, kept, [x, y, z]), covers)) in all.iter().zip(&covers).enumerate() {
            let [aside, above, wide, high] = kept.sheet;
            let wide = [wide, high].map(|half| half.max(1e-3));
            out.list[n] = ShadeConstants {
                picture: [*x, *y, *z, kept.half],
                sheet: [x + aside, y + above, wide[0], wide[1]],
                strength: [own.strength[0], own.strength[1], own.slot as f32, kept.deep],
            };
            let cell = |at: f32, n: usize| ((at - low[n]) * scale[n]).clamp(0.0, 31.0) as usize;
            let [from, to] = covers.map(|corner| [0, 1].map(|n| cell(corner[n], n)));
            for row in &mut out.reach[from[1]..=to[1]] {
                row[from[0]..=to[0]].iter_mut().for_each(|cell| cell[n / 32] |= 1 << (n % 32));
            }
        }
        device.write_buffer(self.constants, bytemuck::bytes_of(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn up_in_a_picture_is_up_in_the_world() {
        for towards in [Vec3::new(0.3, -0.4, 0.8), Vec3::new(-1.0, 0.2, 0.05), Vec3::Z] {
            let [across, up, to] = light_axes(towards);
            assert!(across.cross(up).distance(to) < 1e-5, "{across} {up} {to}");
            assert!(to.distance(towards.normalize()) < 1e-6 && across.z.abs() < 1e-6);
            assert!(up.z >= -1e-6, "{up}");
        }
    }

    #[test]
    fn the_outline_on_the_sheet_covers_the_body() {
        let sun = Vec3::new(0.0, -0.6, 0.8);
        let (axes, place) = (light_axes(sun), Vec3::new(3.0, 4.0, 5.0));
        let outline = [[0.35, 0.65], [0.15, 0.95]];
        let (list, sheet, taps) = (&[][..], None, [[0.0; 2]; 4]);
        let shades = Shades {
            list,
            draws: &[],
            joints: &[],
            sheet,
            outline,
            edge: 256,
            taps,
            people: [0; 2],
        };
        let body = [place + Vec3::Z * 0.9, Vec3::new(0.4, 0.3, 0.9)];
        // He holds something out to one side.
        let all = [body[0] + Vec3::X * 0.5, body[1] + Vec3::X * 0.5];
        let own = Kept::new(1, place, [all, body], &shades, &axes);
        assert!(own.middle.distance(Vec3::new(0.5, 0.0, 0.9)) < 1e-5 && own.half > 0.9);
        // Where a point of him lies on the sheet, from its upper left corner.
        let on_sheet = |at: Vec3| {
            let way = at - place - own.middle;
            let [x, y] = [0, 1].map(|n| (axes[n].dot(way) - own.sheet[n]) / own.sheet[n + 2]);
            [(x + 1.0) / 2.0, (1.0 - y) / 2.0]
        };
        let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
        let sides = [-0.4, 0.4].map(|x| on_sheet(place + Vec3::new(x, 0.0, 0.9))[0]);
        assert!(near(sides[0].min(sides[1]), 0.35) && near(sides[0].max(sides[1]), 0.65));
        // The sun stands in the south, and sees the top behind him and the feet before him.
        let (top, foot) = (place + Vec3::new(0.0, 0.3, 1.8), place - Vec3::Y * 0.3);
        assert!(near(on_sheet(top)[1], 0.15) && near(on_sheet(foot)[1], 0.95));
    }
}
