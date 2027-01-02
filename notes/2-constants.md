# 2-constants: constants that stay, instead of thousands of small buffers in each picture

Begun at `claude/2-train11`. No new dependency. No function of the original belongs to this, so the ledger has no new rows. Nothing looks different, so `CHANGES.md` needs no row either.

## Result

- **No picture makes or drops a buffer any more**, if the things in it are those of the one before. That holds while the camera moves, too.
- All passes do it in the same way, in `Resources::bind_with`, and hardly any line of them changed.

| Processor's time of a picture, half below / longest | Before | Now |
|---|---:|---:|
| `f4 walk RedRocketExt`, 2.5 s across borders of cells (153 pictures) | 79 / 163 ms | 33 / 47 ms |
| The same place, 27 pictures | 84 / 162 ms | 36 / 56 ms |
| Museum of Concord, 27 pictures | 53 / 81 ms | 27 / 47 ms |
| 5,000 made-up things, every fifth of them clear | 312 / 511 ms | 65 / 78 ms |

Making 4,000 of the 5,000 things ready took 2.1 s, and takes 0.2 s now.

On four cores with llvmpipe and without the game's textures. In the second and third row, two programs ran at once, before and after alike. The first row was measured before constants were held back until the end of a picture, which saves about 2 ms more in the museum. **Nothing was measured on a graphics card.** To compare there: `f4 walk RedRocketExt` with this and with `main`.

## Who made buffers (step 1)

For each picture while one stands still. Each of these buffers was dropped with its picture.

| Made by | Museum of Concord: buffers, groups | `RedRocketExt`: buffers, groups |
|---|---:|---:|
| Effects, such as smoke and light in the air (`effect_pass/draw.rs`) | 598, 266 | 589, 270 |
| Cubes of lamps, twice for each lamp (`screen_pass.rs`) | 424, 424 | 132, 132 |
| Lamps, the sun and finishing the picture (`screen_pass.rs`) | 224, 224 | 78, 78 |
| Water (`water_pass.rs`) | none here | 126, 66 |
| Triangles of smoke (`mesh.rs`) | none here | 18, none |
| Sky, and the sun that is counted (`sky_pass.rs`) | 2, 2 | 2, 2 |
| What lamps and the sun see for shadows (`resources.rs`) | 1, none | 2, none |
| **Together** | **1,249, 916** | **947, 548** |
| **Now** | **0, 10** | **0, 10** |

The 10 groups that are still new belong to the last pass, which draws into new images each time. Something solid that stays was made once by the threads that make cells ready, and had about 20 buffers of its own. These were not in the way by themselves, but `wgpu` goes through all of them whenever another one is dropped. Now a whole grid of cells has 10 buffers of 4 MB.

## How it works

`FrameBuffer`, which all passes have anyway, lends places (`resources/pages.rs`, and `resources/places.rs` for what is free):

1. **Somebody borrows** a place for constants on a large page, and gives it back by dropping what has it.
2. **It is free from the next picture on**, which `FrameBuffer::set` begins. Until then, commands that read it may still be on their way. So commands have to be submitted before the next `set`, which had to be so before, as the frame itself would be wrong otherwise.
3. **A group goes along with its places.** Whoever wants a group with the same textures in the next picture gets it, and only the numbers are written. So it does not matter in which order things come, or what the numbers are.
4. **Who keeps something longer** than a picture, such as a cell, keeps its places. When it goes, its group is dropped at once by the same thread, so that its textures can go too.
5. **All is written at once** at the end of a picture (`FrameBuffer::hold`), places beside each other together. Who does not ask for that, as most tests, has everything written when a pass first uses it. Threads that make cells ready write 4 MB at a time themselves.

Before somebody has given a queue (`GeometryPass::new` or `FrameBuffer::set`), each group has buffers of its own, as before. Only tests are like that.

## Step 3: cells

Cells were made ready and put away by other threads before this. What held up pictures was that both went through the list of all buffers, which is locked meanwhile. Across borders of cells, the longest picture fell from 163 to 47 ms.

Putting away 4,000 things still takes 0.7 s (0.8 s before). Nearly all of that is one loop in the driver of llvmpipe, and no picture waits for it. Nobody knows yet how it is on a graphics card.

## Step 4: an issue for `wgpu`

**It is worth writing.** On 2 January 2027 the loop is still in their main branch, and a search found no issue about it. Whoever makes many buffers pays for it, and the cause is hard to find. We do not depend on it any more, but for meshes, whose two buffers still come and go with cells. Nothing was sent. The text:

> **Dropping a `Buffer` takes time proportional to the number of live buffers**
>
> In wgpu 31.0.1 (and trunk as of January 2027), every `Buffer` registers its `MapContext` in a set that belongs to the device, so that `Device::destroy` can unmap all buffers. `Drop for MapContext` cleans that set up like this (`wgpu/src/api/buffer.rs`):
>
> ```rust
> impl Drop for MapContext {
>     fn drop(&mut self) {
>         self.device_buffers.lock().retain(|f| f.alive());
>     }
> }
> ```
>
> So each drop visits every live buffer, while holding a lock that `create_buffer` needs on all threads. With B live buffers, a frame that drops N small buffers costs O(N · B). Dropping all buffers of a scene is quadratic.
>
> We found this in a game with many live buffers and about 1,000 short-lived uniform buffers per frame. With the `retain` skipped except when the set has to grow, CPU time per frame fell from 780 ms to 360 ms in one scene and from 1,300 ms to 155 ms in another.
>
> **Reproduction:** keep some buffers of 256 bytes, then create and drop 1,000 more, one after the other (release build, llvmpipe):
>
> | Live buffers | Time for 1,000 |
> |---:|---:|
> | 0 | 0.6 ms |
> | 1,000 | 1.9 ms |
> | 10,000 | 32 ms |
> | 100,000 | 748 ms |
>
> **Possible fix:** let each `MapContext` know its own key (a counter of the device, or its address) and remove only that entry, which is O(1). Or keep the set as it is and call `retain` only when its length has doubled since the last time.

The table was measured here. The two times of scenes are from `2-combined`.

## Proof

- **Pictures are the same to the byte.** The tests of `drawing`, `corners` and `skinning` read 1,216 pictures back. Their hashes are the same before and after, and so are 17 pictures of `f4 walk`: in the museum and at `RedRocketExt`, standing, walking and turned, with marks of hits, with somebody who walks, and with a sun. The walks had no textures of the game, and the sun a white one that was made up for this.
- `pictures_of_the_same_things_need_no_new_buffers` in `crates/f4-oracle/tests/drawing/constants.rs`: 2,000 things in ten pictures, in another order each time, while the camera moves. After the second, none makes a buffer. Three of the pictures are compared with the same ones drawn by a program that has drawn nothing else.
- `pictures_of_a_street_need_no_new_buffers` and `pictures_of_a_room_need_no_new_buffers` in `crates/f4/src/view/tests.rs`: the same in the real game, with everything that a picture has.
- `five_thousand_things_take_their_time`, beside the first one, prints the times of the table.
- The tests of `places.rs` need no graphics card, and run in CI.

## Planted errors

15, one at a time. One of them does no harm: if nobody writes early what is much, it is written with the rest.

- **Found by tests in this repository, 12:** places that are free at once; that never come back; that are not rounded; that do not fill a page; textures that do not count for a group; known groups that keep their old numbers; groups that are made anew; views that are made anew; parts of a run at a wrong place; `set` that begins no picture; nothing written at the end; two writes of one place in the wrong order. Three of these were missed at first, and the tests were made stricter.
- **Found only by comparing pictures of `f4 walk` with a sun, 2:** constants for counting the sun that are not written before they are submitted in the middle of the first picture (its glare is missing there), and the room for the answer, which has to be unmapped (the program stops). The tests of the viewer would find the second with the game's textures, which were not fetched here.
- **Not planted:** a group that is used twice in one picture. The rule is the same as for places, which is tested.

## Not tested, not known

- **No graphics card, no window.** Drivers can be slow where llvmpipe is not.
- **Rules of the skill:** checked were `own`, `err`, `name`, `api`, `type`, `mem`, `conc`, `perf`, `test`, `doc` and `anti`. Left aside: `own-mutex-interior`, which wants no locks in shipped code, as threads that make cells ready and the picture borrow at the same time; and `api-avoid-statics` for `Made`, which only counts for tests, by thread, so that tests do not disturb each other.
- **A test that has nothing to do with this fails now and then** in release if others run beside it: `the_ground_of_cells_carries_the_player_until_they_fly` in `crates/f4-game/src/game/tests.rs`, 4 of 15 times here with all tests of `f4-game`, and never in 40 times alone. Nothing that `f4-game` uses was changed. Likely the player runs faster than another thread makes the ground ready; that was not looked into.
- **On llvmpipe, everything outdoors crashes with Linux's usual limit for mapped memory**, with this change or without it: `SanctuaryExt` needs 91,000 parts and `RedRocketExt` 83,000, and 65,530 are allowed. `pictures_of_a_street_need_no_new_buffers` and the older tests that walk outdoors need `sysctl -w vm.max_map_count=2000000` there. The setup script of the cloud could do that.
- Inside, `wgpu` still makes a buffer for each time that something is written: one or a few for each picture now.
- Pages are never given back. They are as large as the most that was there at once: 40 MB for 25 cells at `RedRocketExt`.
- The dark corners, and cutting a limb, still make buffers of their own. The viewer does not draw the first yet, and the second happens once.
- Finishing a picture makes new images each time. These are no buffers, but whoever changes `finish_pass` next could keep them. Then their groups stay too.

## For other branches

- `2-lamps-draw`: `Marker::draw` takes `(device, frame)` in place of `device`, as in `light/lamps.rs`. In `light/focus_pass.rs` that is `self.marker.draw((device, drawn.frame), pass, area)`. `view_of` in `light.rs` is a closure in `draw` now.
- Everybody: `mesh::sampler(device, tiling)` is `frame.sampler(device, tiling)`. A sampler or a view that is made anew for each picture makes its group new, too: take them from `frame.sampler`, `frame.view` and `frame.depth_view`.
- `Sprites::squares` takes `(device, frame)`.

## Slices that should follow

1. **Measure on the owner's computer**, and look where the rest goes.
2. **Joined meshes** (`2-combined`) should now bring what they promise.
3. **Keep the images of `finish_pass`** from picture to picture.
