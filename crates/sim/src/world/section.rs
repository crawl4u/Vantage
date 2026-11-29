//! Cached sub-chunk reads shared by every per-cell palette scan.

use std::sync::Arc;

use assets::block_shapes::SelectionContext;
use world::{ChunkKey, SubChunk, SubChunkKey};

use super::{PaletteWorld, WorldQueryError};

/// The sub-chunk a scan read last, so its cells look the section up once instead of once each.
#[derive(Default)]
pub(super) struct SectionCache {
    key: Option<SubChunkKey>,
    /// `None` when the section is unloaded; `Some(None)` when loaded with no palette storage.
    section: Option<Option<Arc<SubChunk>>>,
    /// The column whose pick revision the ray recorded last, so its cells record it once.
    pub(super) revision_chunk: Option<ChunkKey>,
    /// Whether a cell of air can never be picked, resolved on first use.
    air_inert: Option<bool>,
    /// The column last asked about and whether it holds any block entity.
    entity_column: Option<(ChunkKey, bool)>,
    /// The ray cell whose whole halo was inspected last.
    pub(super) halo_cell: Option<[i32; 3]>,
}

impl SectionCache {
    /// Whether air cells neither pick nor own another block's selection, so a ray skips them.
    pub(super) fn air_is_inert(&mut self, world: &PaletteWorld<'_>) -> bool {
        *self.air_inert.get_or_insert_with(|| {
            world
                .registry
                .physics(world.registry.air_runtime_id)
                .is_some_and(|physics| {
                    !world.may_pick(physics)
                        && !matches!(
                            physics.selection_context,
                            SelectionContext::PistonArm | SelectionContext::MovingBlock
                        )
                })
        })
    }

    /// Whether `chunk` holds any block entity; a missing column holds none.
    pub(super) fn column_has_block_entities(
        &mut self,
        world: &PaletteWorld<'_>,
        chunk: ChunkKey,
    ) -> bool {
        if let Some((cached, holds)) = self.entity_column
            && cached == chunk
        {
            return holds;
        }
        let holds = world
            .store
            .chunk(chunk)
            .is_some_and(world::Chunk::has_block_entities);
        self.entity_column = Some((chunk, holds));
        holds
    }

    /// The loaded section at `key` (`Some(None)` for an all-air one), or `None` when unloaded.
    pub(super) fn get(
        &mut self,
        world: &PaletteWorld<'_>,
        key: SubChunkKey,
    ) -> Option<&Option<Arc<SubChunk>>> {
        world.record_cell_read(key).ok()?;
        if self.key != Some(key) {
            self.key = Some(key);
            self.section = world
                .store
                .is_sub_chunk_loaded(key)
                .then(|| world.store.sub_chunk(key));
        }
        self.section.as_ref()
    }
}

/// Every storage layer's runtime id at one block, borrowed from a [`SectionCache`].
///
/// A block without palette storage (an absent or storage-free section, or an unloaded
/// movement-boundary column) reads as one air layer.
#[derive(Clone, Copy)]
pub(super) struct BlockLayers<'a> {
    section: Option<&'a SubChunk>,
    local: [u8; 3],
    air: u32,
}

impl BlockLayers<'_> {
    /// Number of layers; always at least one.
    pub(super) fn len(self) -> usize {
        self.section.map_or(1, |section| section.storages().len())
    }

    /// The runtime id stored on `layer`, or `None` past the last layer.
    pub(super) fn get(self, layer: usize) -> Option<u32> {
        match self.section {
            None => (layer == 0).then_some(self.air),
            Some(section) => {
                let [x, y, z] = self.local;
                section.runtime_id(layer, x, y, z)
            }
        }
    }

    /// Runtime ids from the primary layer upward.
    pub(super) fn iter(self) -> impl Iterator<Item = u32> {
        (0..self.len()).map(move |layer| {
            self.get(layer)
                .expect("validated palette storage resolves every local coordinate")
        })
    }
}

impl PaletteWorld<'_> {
    /// Reads the layers of a loaded block through `section`.
    ///
    /// An unloaded section reads as air only inside an unloaded movement-boundary column;
    /// otherwise it fails with [`WorldQueryError::UnloadedChunk`] for its column.
    pub(super) fn layers_at<'c>(
        &self,
        [x, y, z]: [i32; 3],
        section: &'c mut SectionCache,
    ) -> Result<BlockLayers<'c>, WorldQueryError> {
        let key = SubChunkKey::new(self.dimension, x >> 4, y >> 4, z >> 4);
        let air = self.registry.air_runtime_id;
        let Some(loaded) = section.get(self, key) else {
            if self.unloaded_boundary_revision(key.chunk()).is_some() {
                return Ok(BlockLayers {
                    section: None,
                    local: [0; 3],
                    air,
                });
            }
            return Err(WorldQueryError::UnloadedChunk(key.chunk()));
        };
        Ok(BlockLayers {
            section: loaded
                .as_deref()
                .filter(|section| !section.storages().is_empty()),
            local: [x, y, z].map(|coordinate| coordinate.rem_euclid(16) as u8),
            air,
        })
    }
}
