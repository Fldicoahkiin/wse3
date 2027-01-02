//! Props and items of a mission that are not where the file of its scene has them.

use crate::{
    place::{Levels, levels_as},
    stage::{Content, Stage},
};
use anyhow::Result;
use glam::Affine3A;
use openwarband_assets::Library;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// What a thing looks like.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Model {
    /// By the names in `scene_props.txt`, and in `item_kinds1.txt`.
    Prop(String),
    Item(String),
    /// A prop at one of its frames, and with other materials for some parts, by their numbers, or for all with -1.
    Changed {
        prop: String,
        frame: Option<i32>,
        paints: Arc<[(i64, Arc<str>)]>,
    },
}

impl Model {
    /// As its table has it.
    fn plain(&self) -> Self {
        match self {
            Self::Changed { prop, .. } => Self::Prop(prop.clone()),
            other => other.clone(),
        }
    }
}

/// Props that look otherwise than in their table, in all pictures of one scene.
const MOST_CHANGED: usize = 1024;

/// A thing at one moment that is not as in the file any more.
pub struct Moved {
    /// Its place in the file, or behind that.
    pub thing: usize,
    /// Nothing if it is not seen.
    pub seen: Option<(Model, Affine3A)>,
    /// Where it was in the picture before, if that matters.
    pub from: Option<Affine3A>,
    /// The level of detail that it is always drawn at, from 1 on, or 0.
    pub level: u8,
}

/// What is ready to be shown, and what is.
#[derive(Default)]
pub(crate) struct Things {
    models: HashMap<Model, usize>,
    /// Those that are not ready yet.
    asked: HashSet<Model>,
    /// How many of both look otherwise than in their table.
    changed: usize,
    /// The frames of the mesh of each prop that somebody has deformed.
    frames: HashMap<String, Vec<i32>>,
    pub levels: Vec<Levels>,
    /// For each of them whether it is among the shadows of the scene, if it is there from the beginning.
    pub casts: Vec<bool>,
    /// Things that are not drawn where the file has them.
    pub hidden: HashSet<usize>,
    /// Each with the level of detail that it is always drawn at, or 0.
    pub shown: Vec<(usize, Affine3A, u8, Option<Affine3A>)>,
}

impl Things {
    /// Whether somebody has to get ready what it looks like. Beyond a number, whatever looks otherwise than in
    /// its table stays as it is there.
    pub fn takes(&mut self, model: &Model) -> bool {
        let is_changed = matches!(model, Model::Changed { .. });
        let is_new = !self.models.contains_key(model) && !self.asked.contains(model);
        if !is_new || is_changed && self.changed >= MOST_CHANGED {
            return false;
        }
        self.changed += usize::from(is_changed);
        self.asked.insert(model.clone());
        true
    }

    /// What comes nearest to something that is not ready: the prop at another frame, or as its table has it.
    fn like(&self, model: &Model) -> Option<usize> {
        let Model::Changed { prop, frame: Some(wanted), paints } = model else {
            return self.models.get(&model.plain()).copied();
        };
        let near = self.models.iter().filter_map(|(own, place)| match own {
            Model::Changed { prop: own, frame: Some(frame), paints: painted }
                if own == prop && painted == paints =>
            {
                Some((frame.abs_diff(*wanted), *place))
            }
            _ => None,
        });
        near.min().map(|(_, place)| place).or_else(|| self.models.get(&model.plain()).copied())
    }

    pub fn learn(&mut self, model: Model, levels: Levels, casts: bool) {
        self.asked.remove(&model);
        self.models.insert(model, self.levels.len());
        self.levels.push(levels);
        self.casts.push(casts);
    }
}

/// Whether a thing is among the shadows of the scene, if it is there from the beginning.
pub(crate) fn casts_shadow(library: &Library, model: &Model) -> bool {
    match model {
        Model::Prop(name) | Model::Changed { prop: name, .. } => {
            library.prop(name).is_ok_and(|prop| prop.casts_shadow())
        }
        Model::Item(_) => true,
    }
}

/// The mesh that a thing usually has.
fn mesh_of<'l>(library: &'l Library, model: &Model) -> Option<&'l str> {
    match model {
        Model::Prop(name) | Model::Changed { prop: name, .. } => {
            library.prop(name).ok()?.mesh.as_deref()
        }
        Model::Item(name) => Some(&library.item(name).ok()?.mesh),
    }
}

impl Content<'_> {
    /// The same with a frame that the mesh of the prop has: the nearest one. Without any, it looks as usual.
    pub(crate) fn settled(&mut self, model: Model) -> Model {
        let Model::Changed { prop, frame: Some(wanted), paints } = model else { return model };
        if !self.things.frames.contains_key(&prop) {
            let library = self.catalog.library;
            let mesh = library.prop(&prop).ok().and_then(|prop| prop.mesh.as_deref());
            let levels = mesh.and_then(|mesh| library.levels(mesh).ok()).unwrap_or_default();
            let parts = levels.iter().flat_map(|(_, parts)| parts);
            let mut frames: Vec<i32> = parts.flat_map(|part| part.mesh.frames.clone()).collect();
            frames.sort_unstable();
            frames.dedup();
            self.things.frames.insert(prop.clone(), frames);
        }
        let frames = &self.things.frames[&prop];
        let frame = frames.iter().copied().min_by_key(|frame| frame.abs_diff(wanted));
        match frame {
            None if paints.is_empty() => Model::Prop(prop),
            frame => Model::Changed { prop, frame, paints },
        }
    }

    /// Whether what a pack has in place of a thing is still being read. It is asked for again until it is there.
    pub(crate) fn is_fetching_thing(&mut self, model: &Model) -> bool {
        let mesh = mesh_of(self.catalog.library, model);
        self.catalog.is_fetching(mesh.map(|mesh| (mesh, None)))
    }

    /// Reads what packs have in place of these things, before any of them is made ready.
    pub fn read_ahead_things<'m>(&mut self, models: impl IntoIterator<Item = &'m Model>) {
        let library = self.catalog.library;
        let meshes = models.into_iter().filter_map(|model| mesh_of(library, model)).collect();
        self.catalog.look_ahead(&meshes);
    }

    /// What a thing is made of. Something without a look is not seen.
    pub(crate) fn look_of(&mut self, model: &Model) -> Result<Levels> {
        let library = self.catalog.library;
        let look = match model {
            Model::Changed { frame, paints, .. } => (*frame, &paints[..]),
            _ => (None, &[][..]),
        };
        let mesh = match model {
            Model::Prop(name) | Model::Changed { prop: name, .. } => {
                let prop = library.prop(name)?;
                prop.mesh.as_ref().filter(|_| !prop.invisible())
            }
            Model::Item(name) => Some(&library.item(name)?.mesh),
        };
        let found = mesh.map(|mesh| levels_as(&mut self.catalog, mesh, false, look)).transpose()?;
        Ok(found.flatten().unwrap_or_default())
    }
}

impl Stage<'_> {
    /// Shows things where they are now. Those that are not named are where the file of the scene has them.
    pub fn arrange(&mut self, moved: impl IntoIterator<Item = Moved>) {
        let content = self.content_mut();
        let moved: Vec<Moved> = (moved.into_iter())
            .map(|moved| {
                let seen = moved.seen.map(|(model, place)| (content.settled(model), place));
                Moved { seen, ..moved }
            })
            .collect();
        let things = &mut content.things;
        things.hidden.clear();
        things.shown.clear();
        for Moved { thing, seen, from, level } in moved {
            things.hidden.insert(thing);
            let known =
                |model: &Model| things.models.get(model).copied().or_else(|| things.like(model));
            let model = seen.and_then(|(model, place)| Some((known(&model)?, place, level, from)));
            things.shown.extend(model);
        }
    }
}
