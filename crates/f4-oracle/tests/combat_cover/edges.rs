//! What the files say about edges that protect somebody.

use f4_forms::navmesh::NavMesh;

/// Whether the cover at a triangle is missing in its mesh, or has corners that are. Some meshes of the files are like that.
/// The game then goes on with whatever is in memory there, and the port has no cover.
pub fn is_broken(mesh: &NavMesh, triangle: u16) -> bool {
    const GOES_ON: [u32; 2] = [1, 2];
    let corner_is_missing = |number: usize, side: usize| {
        let Some(piece) = mesh.covers.get(number) else { return true };
        piece.data & GOES_ON[side] == 0 && usize::from(piece.vertices[side]) >= mesh.vertices.len()
    };
    let flags = mesh.triangles[usize::from(triangle)].flags;
    (0..3).filter(|edge| flags & 1 << (16 + edge) != 0).any(|edge| {
        let Some(&first) = mesh.cover_places.get(&(triangle << 2 | edge)) else { return true };
        let mut last = usize::from(first);
        while mesh.covers.get(last).is_some_and(|piece| piece.data & GOES_ON[1] != 0) {
            last += 1;
        }
        corner_is_missing(first.into(), 0) || corner_is_missing(last, 1)
    })
}
