//! Putting tiles of ground on the GPU, also from other threads.

use glam::DVec3;

use super::{Ground, GroundTile, GroundTileData, TILE, vertices};
use crate::renderer::{Renderer, Uploader};

/// Uploads the tiles of a [`Ground`]. Can be used on other threads.
pub struct GroundLoader {
    uploader: Uploader,
    tile_layout: wgpu::BindGroupLayout,
}

impl Ground {
    /// What uploads its tiles.
    pub fn loader(&self, renderer: &Renderer) -> GroundLoader {
        GroundLoader {
            uploader: renderer.uploader().clone(),
            tile_layout: self.tile_layout.clone(),
        }
    }
}

impl GroundLoader {
    /// Uploads a tile, counted from the route's origin. `None` if there is no room for it.
    pub fn tile(&self, tile: [i32; 2], data: &GroundTileData) -> Option<GroundTile> {
        let buffer = |contents: &[u8], usage| self.uploader.buffer("ground tile", contents, usage);
        let cells: Vec<u32> = data
            .cells
            .iter()
            .map(|cell| cell.start << 8 | cell.len().min(255) as u32)
            .collect();
        let cells = buffer(bytemuck::cast_slice(&cells), wgpu::BufferUsages::STORAGE)?;
        let layers = buffer(
            bytemuck::cast_slice(&data.layers),
            wgpu::BufferUsages::STORAGE,
        )?;
        let (lowest, highest) = data
            .points
            .iter()
            .fold((f32::MAX, f32::MIN), |(low, high), point| {
                (low.min(point.height), high.max(point.height))
            });
        let shape = data.cut.as_ref().map(|cut| {
            let levels = cut.levels.iter().map(|triangles| {
                let contents = bytemuck::cast_slice(triangles);
                Some((
                    buffer(contents, wgpu::BufferUsages::INDEX)?,
                    triangles.len() as u32,
                ))
            });
            levels.collect::<Option<Vec<_>>>()
        });
        let plain;
        let vertices = match &data.cut {
            Some(cut) => &cut.vertices,
            None => {
                plain = vertices(&data.points);
                &plain
            }
        };
        Some(GroundTile {
            corner: DVec3::new(f64::from(tile[0]) * TILE, 0.0, f64::from(tile[1]) * TILE),
            lowest,
            highest,
            vertices: buffer(bytemuck::cast_slice(vertices), wgpu::BufferUsages::VERTEX)?,
            cut: match (shape, &data.cut) {
                (Some(levels), Some(cut)) => Some((cut.bounds, levels?)),
                _ => None,
            },
            bind_group: self
                .uploader
                .device()
                .create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("ground tile"),
                    layout: &self.tile_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: cells.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: layers.as_entire_binding(),
                        },
                    ],
                }),
        })
    }
}
