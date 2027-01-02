//! Reads what meshes have for cloth.

use std::{iter, sync::Arc};

use f4_animation::Skeleton;
use f4_formats::{
    Error, Result,
    hkx::{Object, Packfile},
};
use f4_physics::cloth::{
    Buffer, Fabric, Operator, Rule,
    fabric::{
        Bend, BendLink, BoneOnTriangle, BonePlane, Carrier, Collider, ColliderShape, CompressibleLink, Link, Particle,
        Range, Share, Skin, SkinVertex, Solve, Triangle, Volume, VolumePoint,
    },
};
use glam::{Affine3A, Vec3};

use super::fields::{Count, Fields};

/// The cloth in a mesh.
#[derive(Clone, Debug)]
pub struct Garment {
    /// The bones that it knows: those of the body, and some of its own that only it moves.
    pub skeleton: Arc<Skeleton>,
    /// Its parts. Each falls on its own.
    pub fabrics: Vec<Arc<Fabric>>,
}

/// The name of the state in which cloth falls, and of that in which it follows the bones.
const FALLING: &str = "Simulate";
const FOLLOWING: &str = "Animate";

impl Garment {
    /// Reads the data that a mesh has for its cloth, a `BSClothExtraData`.
    ///
    /// # Errors
    ///
    /// If it is no such data, does not fit together, or needs something that no file of the game has: cloth that moves a
    /// mesh itself and not its bones, or that has several simulated parts in one.
    pub fn read(data: &[u8]) -> Result<Self> {
        let file = Packfile::read(data)?;
        let of_class = |class: &'static str| file.objects().filter(move |object| object.is_a(class));
        let Some(skeleton) = of_class("hkaSkeleton").next() else {
            return Err(Fields(file.root()).invalid("there is no skeleton"));
        };
        let skeleton = Arc::new(Skeleton::read(skeleton)?);
        let fabrics = of_class("hclClothData").map(|cloth| Ok(Arc::new(fabric(cloth, skeleton.bones().len())?)));
        Ok(Self { fabrics: fabrics.collect::<Result<_>>()?, skeleton })
    }
}

/// What the numbers in a cloth may refer to.
#[derive(Clone, Copy, Debug)]
struct Limits<'a> {
    particles: Count,
    bones: Count,
    buffers: &'a [Buffer],
    /// How many vertices each scratch list has.
    scratch: &'a [usize],
}

impl Limits<'_> {
    /// The buffer that a member names.
    fn buffer(&self, fields: Fields, name: &str) -> Result<Buffer> {
        Ok(self.buffers[fields.index(name, Count { of: "buffer", count: self.buffers.len() })?])
    }

    fn vertices(&self, buffer: Buffer) -> Count {
        let count = match buffer {
            Buffer::Particles => self.particles.count,
            Buffer::Scratch(number) => self.scratch[number],
        };
        Count { of: "vertex", count }
    }
}

fn fabric(cloth: Object, bones: usize) -> Result<Fabric> {
    let cloth = Fields(cloth);
    let simulated = cloth.only_object("simClothDatas")?;
    let settings = simulated.object("simulationInfo")?;
    cloth.only_object("transformSetDefinitions")?;

    let particles = particles(simulated)?;
    let rest = simulated.only_object("simClothPoses")?.points("positions")?;
    if rest.len() != particles.len() {
        return Err(simulated.invalid("there must be a place for each particle"));
    }
    let (buffers, scratch) = buffers(cloth, particles.len())?;
    let limits = Limits {
        particles: Count { of: "particle", count: particles.len() },
        bones: Count { of: "bone", count: bones },
        buffers: &buffers,
        scratch: &scratch,
    };
    let triangles = triangles(simulated, limits.particles)?;
    let rules = simulated.objects("staticConstraintSets")?;
    let rules = rules.into_iter().map(|found| rule(found, &limits)).collect::<Result<Vec<_>>>()?;

    // The number of parts of a step is in two places, of which this one counts unless it is 0.
    let parts = settings.number("subSteps")?;
    let operators = cloth.objects("operators")?;
    let operators = operators.into_iter().map(|found| operator(found, &limits, triangles.len(), rules.len(), parts));
    let operators = operators.collect::<Result<Vec<_>>>()?;
    let states = cloth.objects("clothStateDatas")?;
    let (falling, following) = modes(cloth, &states, operators.len())?;
    Ok(Fabric {
        name: cloth.text("name")?,
        rest,
        triangles,
        colliders: colliders(simulated, limits.bones)?,
        gravity: settings.point("gravity")?,
        damping: settings.real("globalDampingPerSecond")?,
        tolerance: settings.real("collisionTolerance")?,
        carrier: if settings.flag("transferMotionEnabled")? { Some(carrier(simulated, limits.bones)?) } else { None },
        needs: needs(&states, bones)?,
        particles,
        rules,
        scratch,
        operators,
        falling,
        following,
    })
}

fn particles(simulated: Fields) -> Result<Vec<Particle>> {
    /// The bit for the ground, which the game never gives to cloth.
    const GROUND: u32 = 1 << 31;

    let particles = simulated.objects("particleDatas")?;
    let masks = simulated.numbers("staticCollisionMasks")?;
    if masks.len() != particles.len() {
        return Err(simulated.invalid("each particle needs to know what stops it"));
    }
    let particles = particles.into_iter().zip(masks).map(|(particle, mask)| {
        Ok(Particle {
            mass: particle.real("mass")?,
            radius: particle.real("radius")?,
            friction: particle.real("friction")?,
            stopped_by: mask as u32 & !GROUND,
        })
    });
    particles.collect()
}

fn triangles(simulated: Fields, particles: Count) -> Result<Vec<Triangle>> {
    let flips = simulated.numbers("triangleFlips")?;
    let corners = simulated.numbers("triangleIndices")?;
    let triangles = corners.as_chunks().0.iter().enumerate().map(|(number, &[a, b, c])| {
        let corner = |corner| simulated.short(corner, particles);
        let Some(flips) = flips.get(number / 8) else {
            return Err(simulated.invalid("each triangle needs to know which way it faces"));
        };
        // The highest bit of a byte is for the first of its eight triangles.
        Ok(Triangle { corners: [corner(a)?, corner(b)?, corner(c)?], is_flipped: flips >> (7 - number % 8) & 1 != 0 })
    });
    triangles.collect()
}

fn colliders(simulated: Fields, bones: Count) -> Result<Vec<Collider>> {
    let map = simulated.object("collidableTransformMap")?;
    // No set of bones at all stands for colliders that never move.
    let hang = map.integer("transformSetIndex")? >= 0;
    let places = map.numbers("transformIndices")?.into_iter().zip(map.matrices("offsets")?);
    let mut places = places.map(|(bone, offset)| Ok::<_, Error>((map.check(bone, bones)?, offset)));
    let colliders = simulated.objects("perInstanceCollidables")?.into_iter().map(|collider| {
        let shape = collider.object("shape")?;
        let shape = match shape.0.class_name() {
            "hclCapsuleShape" => ColliderShape::Capsule {
                ends: [shape.point("start")?, shape.point("end")?],
                radius: shape.real("radius")?,
            },
            "hclTaperedCapsuleShape" => ColliderShape::Tapered {
                ends: [shape.point("small")?, shape.point("big")?],
                radii: [shape.real("smallRadius")?, shape.real("bigRadius")?],
            },
            _ => return Err(unknown(shape)),
        };
        let place = if hang { places.next().transpose()? } else { None };
        if hang && place.is_none() {
            return Err(map.invalid("each collider needs a bone"));
        }
        Ok(Collider { shape, rest: collider.matrix("transform")?, bone: place })
    });
    colliders.collect()
}

fn carrier(simulated: Fields, bones: Count) -> Result<Carrier> {
    let carrier = simulated.object("transferMotionData")?;
    let share = |is_on, [low_speed, high_speed, low_part, high_part]: [&str; 4]| {
        let share = Share {
            speeds: [carrier.real(low_speed)?, carrier.real(high_speed)?],
            parts: [carrier.real(low_part)?, carrier.real(high_part)?],
        };
        Ok::<_, Error>(if carrier.flag(is_on)? { Some(share) } else { None })
    };
    Ok(Carrier {
        bone: carrier.index("transformIndex", bones)?,
        moves: share(
            "transferTranslationMotion",
            ["minTranslationSpeed", "maxTranslationSpeed", "minTranslationBlend", "maxTranslationBlend"],
        )?,
        turns: share(
            "transferRotationMotion",
            ["minRotationSpeed", "maxRotationSpeed", "minRotationBlend", "maxRotationBlend"],
        )?,
    })
}

/// What each number of a buffer stands for, and how many vertices the scratch lists have.
fn buffers(cloth: Fields, particles: usize) -> Result<(Vec<Buffer>, Vec<usize>)> {
    /// The kinds of buffers that files of the game have. Others would be the triangles of a mesh, for example.
    const PARTICLES: i64 = 1;
    const SCRATCH: i64 = 6;

    let mut scratch = Vec::new();
    let buffers = cloth.objects("bufferDefinitions")?.into_iter().map(|buffer| {
        let count = buffer.number("numVertices")?;
        match buffer.integer("type")? {
            PARTICLES if count == particles => Ok(Buffer::Particles),
            PARTICLES => Err(buffer.invalid("it needs a vertex for each particle")),
            SCRATCH => {
                scratch.push(buffer.check(count, Count { of: "number of vertices", count: 1 << 16 })?);
                Ok(Buffer::Scratch(scratch.len() - 1))
            }
            kind => Err(buffer.invalid(&format!("buffers of kind {kind} are not known"))),
        }
    });
    let buffers = buffers.collect::<Result<_>>()?;
    Ok((buffers, scratch))
}

/// The operators of the state in which the cloth falls, and of that in which it follows the bones. The original uses the
/// first state if it does not find both names.
fn modes(cloth: Fields, states: &[Fields], operators: usize) -> Result<(Vec<usize>, Option<Vec<usize>>)> {
    let of = |state: Fields| {
        let order = state.numbers("operators")?.into_iter();
        order.map(|number| state.check(number, Count { of: "operator", count: operators })).collect::<Result<Vec<_>>>()
    };
    let find = |name| {
        let mut named = states.iter().filter(|state| state.text("name").is_ok_and(|found| found == name));
        // Of several with the same name, the last one counts.
        named.next_back().map(|&state| of(state)).transpose()
    };
    if let (Some(falling), Some(following)) = (find(FALLING)?, find(FOLLOWING)?) {
        return Ok((falling, Some(following)));
    }
    let Some(&first) = states.first() else { return Err(cloth.invalid("there is no state")) };
    Ok((of(first)?, None))
}

/// Which bones the operators of any state have to know.
fn needs(states: &[Fields], bones: usize) -> Result<Vec<bool>> {
    let mut needs = vec![false; bones];
    for state in states {
        for set in state.objects("usedTransformSets")? {
            // The places of bones come first, then what turns normals.
            for tracker in set.object("transformSetUsage")?.objects("perComponentTransformTrackers")? {
                let read = tracker.bits("read")?;
                if read.len() != bones {
                    return Err(tracker.invalid("there must be a bit for each bone"));
                }
                needs.iter_mut().zip(read).for_each(|(needs, read)| *needs |= read);
            }
        }
    }
    Ok(needs)
}

fn unknown(object: Fields) -> Error {
    object.invalid("no cloth of the game has one, and it is not known")
}

fn operator(operator: Fields, limits: &Limits, triangles: usize, rules: usize, parts: usize) -> Result<Operator> {
    match operator.0.class_name() {
        "hclObjectSpaceSkinPNOperator" => skin(operator, limits).map(Operator::Skin),
        "hclCopyVerticesOperator" => {
            let [first_in, first_out] = [operator.number("startVertexIn")?, operator.number("startVertexOut")?];
            let pairs = (0..operator.number("numberOfVertices")?).map(|number| (first_in + number, first_out + number));
            copy(operator, limits, pairs, "copyNormals")
        }
        "hclGatherAllVerticesOperator" => {
            // Vertices that nothing is copied to have a negative number.
            let sources = operator.integers("vertexInputFromVertexOutput")?;
            let pairs =
                sources.into_iter().enumerate().filter_map(|(to, from)| Some((usize::try_from(from).ok()?, to)));
            copy(operator, limits, pairs, "gatherNormals")
        }
        "hclGatherSomeVerticesOperator" => {
            let pairs = operator.objects("vertexPairs")?.into_iter();
            let pairs = pairs.map(|pair| Ok((pair.number("indexInput")?, pair.number("indexOutput")?)));
            copy(operator, limits, pairs.collect::<Result<Vec<_>>>()?, "gatherNormals")
        }
        "hclMoveParticlesOperator" => {
            let from = limits.buffer(operator, "refBufferIdx")?;
            let pairs = operator.objects("vertexParticlePairs")?.into_iter().map(|pair| {
                let vertex = pair.short_index("vertexIndex", limits.vertices(from))?;
                Ok([vertex, pair.short_index("particleIndex", limits.particles)?])
            });
            Ok(Operator::Hold { from, particles: pairs.collect::<Result<_>>()? })
        }
        "hclSimulateOperator" => {
            let parts = if parts == 0 { operator.number("subSteps")? } else { parts };
            Ok(Operator::Simulate {
                parts: u32::try_from(parts.max(1)).map_err(|_| operator.invalid("too many parts"))?,
                order: order(operator, rules)?,
            })
        }
        "hclSimpleMeshBoneDeformOperator" => {
            let from = limits.buffer(operator, "inputBufferIdx")?;
            Ok(Operator::MoveBones { from, bones: bones_on_triangles(operator, limits.bones, triangles)? })
        }
        _ => Err(unknown(operator)),
    }
}

fn copy(
    operator: Fields,
    limits: &Limits,
    pairs: impl IntoIterator<Item = (usize, usize)>,
    with_normals: &str,
) -> Result<Operator> {
    let from = limits.buffer(operator, "inputBufferIdx")?;
    let to = limits.buffer(operator, "outputBufferIdx")?;
    let vertices = pairs.into_iter().map(|(source, target)| {
        Ok([operator.short(source, limits.vertices(from))?, operator.short(target, limits.vertices(to))?])
    });
    Ok(Operator::Copy {
        from,
        to,
        vertices: vertices.collect::<Result<_>>()?,
        with_normals: operator.flag(with_normals)?,
    })
}

/// In which order rules and colliders act.
fn order(operator: Fields, rules: usize) -> Result<Vec<Solve>> {
    /// Stands for the colliders.
    const COLLIDERS: i64 = -1;

    let order = operator.integers("constraintExecution")?;
    let once: Vec<_> = if order.is_empty() {
        (0..rules).map(Solve::Rule).chain([Solve::Colliders]).collect()
    } else {
        let solve = |number| match usize::try_from(number) {
            Ok(number) => operator.check(number, Count { of: "rule", count: rules }).map(Solve::Rule),
            Err(_) if number == COLLIDERS => Ok(Solve::Colliders),
            Err(_) => Err(operator.invalid("a rule has a negative number")),
        };
        order.into_iter().map(solve).collect::<Result<_>>()?
    };
    let rounds = operator.check(operator.number("numberOfSolveIterations")?, Count { of: "round", count: 1 << 8 })?;
    Ok(once.repeat(rounds))
}

fn bones_on_triangles(operator: Fields, bones: Count, triangles: usize) -> Result<Vec<BoneOnTriangle>> {
    /// Files have how far away the matrix of the bone and the corners of the triangle are from the first ones, in bytes.
    const MATRIX: usize = 64;
    const CORNERS: usize = 6;

    let pairs = operator.objects("triangleBonePairs")?;
    let offsets = operator.matrices("localBoneTransforms")?;
    if offsets.len() != pairs.len() {
        return Err(operator.invalid("each bone needs a place on its triangle"));
    }
    let moved = pairs.into_iter().zip(offsets).map(|(pair, offset)| {
        Ok(BoneOnTriangle {
            bone: pair.check(pair.number("boneOffset")? / MATRIX, bones)?,
            triangle: pair
                .check(pair.number("triangleOffset")? / CORNERS, Count { of: "triangle", count: triangles })?,
            offset,
        })
    });
    moved.collect()
}

fn skin(operator: Fields, limits: &Limits) -> Result<Skin> {
    /// How many vertices a block has.
    const BLOCK: usize = 16;
    /// The lists of blocks by how many bones move each vertex. A list of numbers says which one the next block is from.
    const LISTS: [(&str, usize); 4] =
        [("fourBlendEntries", 4), ("threeBlendEntries", 3), ("twoBlendEntries", 2), ("oneBlendEntries", 1)];

    let to = limits.buffer(operator, "outputBufferIndex")?;
    let subset = operator.numbers("transformSubset")?;
    let offsets = operator.matrices("boneFromSkinMeshTransforms")?;
    if subset.len() != offsets.len() {
        return Err(operator.invalid("each bone needs a place for the vertices"));
    }
    let bones: Vec<(usize, Affine3A)> = subset
        .into_iter()
        .zip(offsets)
        .map(|(bone, offset)| Ok((operator.check(bone, limits.bones)?, offset)))
        .collect::<Result<_>>()?;
    let own_bones = Count { of: "bone of the skin", count: bones.len() };

    let deformer = operator.object("objectSpaceDeformer")?;
    let kinds = deformer.numbers("controlBytes")?;
    let places = operator.objects("localPNs")?;
    if places.len() != kinds.len() {
        return Err(operator.invalid("each block of vertices needs places"));
    }
    let mut blocks = Vec::new();
    for (name, _) in LISTS {
        blocks.push(deformer.objects(name)?.into_iter());
    }
    let mut vertices = Vec::with_capacity(kinds.len() * BLOCK);
    for (kind, places) in kinds.into_iter().zip(places) {
        let Some(block) = blocks.get_mut(kind).and_then(Iterator::next) else {
            return Err(deformer.invalid("there are too few blocks"));
        };
        let (_, count) = LISTS[kind];
        let [positions, normals] = [packed(places, "localPosition")?, packed(places, "localNormal")?];
        let numbers = block.numbers("vertexIndices")?;
        let weights = weights(block, count)?;
        for (vertex, ((position, normal), weights)) in
            numbers.into_iter().zip(positions.into_iter().zip(normals).zip(weights))
        {
            let mut weights = weights;
            for (bone, _) in &mut weights {
                *bone = block.short(usize::from(*bone), own_bones)?;
            }
            let vertex = block.short(vertex, limits.vertices(to))?;
            vertices.push(SkinVertex { vertex, position, normal, weights });
        }
    }
    Ok(Skin { to, bones, vertices })
}

/// For each vertex of a block, the bones that move it with their weights.
fn weights(block: Fields, count: usize) -> Result<Vec<[(u16, f32); 4]>> {
    /// The highest weight.
    const WHOLE: f32 = 255.0;

    let bones = block.numbers("boneIndices")?;
    // A single bone counts in full, and has no weight in the file.
    let weights = if count == 1 { vec![255; bones.len()] } else { block.numbers("boneWeights")? };
    let vertices = iter::zip(bones.chunks_exact(count), weights.chunks_exact(count)).map(|(bones, weights)| {
        let mut all = [(0, 0.0); 4];
        for (place, (&bone, &weight)) in all.iter_mut().zip(bones.iter().zip(weights)) {
            let bone = u16::try_from(bone).map_err(|_| block.invalid("the number of a bone is too high"))?;
            *place = (bone, weight as f32 * (1.0 / WHOLE));
        }
        Ok(all)
    });
    vertices.collect()
}

/// Vectors with 16 bits for each part, and the same for a factor of all three.
fn packed(block: Fields, name: &str) -> Result<Vec<Vec3>> {
    /// The parts are the upper halves of whole numbers with 32 bits.
    const HALF: f32 = 65536.0;

    let numbers = block.integers(name)?;
    let vectors = numbers.as_chunks().0.iter().map(|&[x, y, z, factor]| {
        let factor = f32::from_bits((factor as u32) << 16);
        Vec3::new(x as f32, y as f32, z as f32) * HALF * factor
    });
    Ok(vectors.collect())
}

fn rule(rule: Fields, limits: &Limits) -> Result<Rule> {
    let particle = |fields: Fields, name| fields.short_index(name, limits.particles);
    let pair = |link: Fields| Ok::<_, Error>([particle(link, "particleA")?, particle(link, "particleB")?]);
    let links = || {
        let links = rule.objects("links")?.into_iter().map(|link| {
            Ok(Link { particles: pair(link)?, length: link.real("restLength")?, stiffness: link.real("stiffness")? })
        });
        links.collect::<Result<Vec<_>>>()
    };
    Ok(match rule.0.class_name() {
        "hclStandardLinkConstraintSet" => Rule::Links(links()?),
        "hclStretchLinkConstraintSet" => Rule::StretchLinks(links()?),
        "hclBendLinkConstraintSet" => {
            let links = rule.objects("links")?.into_iter().map(|link| {
                Ok(BendLink {
                    particles: pair(link)?,
                    shortest: link.real("bendMinLength")?,
                    longest: link.real("stretchMaxLength")?,
                    push: link.real("bendStiffness")?,
                    pull: link.real("stretchStiffness")?,
                })
            });
            Rule::BendLinks(links.collect::<Result<_>>()?)
        }
        "hclCompressibleLinkConstraintSet" => {
            let links = rule.objects("links")?.into_iter().map(|link| {
                Ok(CompressibleLink {
                    particles: pair(link)?,
                    length: link.real("restLength")?,
                    shortest: link.real("compressionLength")?,
                    stiffness: link.real("stiffness")?,
                })
            });
            Rule::CompressibleLinks(links.collect::<Result<_>>()?)
        }
        "hclBendStiffnessConstraintSet" => {
            let bends = rule.objects("links")?.into_iter().map(|bend| {
                let [a, b] = pair(bend)?;
                Ok(Bend {
                    particles: [a, b, particle(bend, "particleC")?, particle(bend, "particleD")?],
                    weights: [
                        bend.real("weightA")?,
                        bend.real("weightB")?,
                        bend.real("weightC")?,
                        bend.real("weightD")?,
                    ],
                    stiffness: bend.real("bendStiffness")?,
                    rest: bend.real("restCurvature")?,
                })
            });
            Rule::Bends { bends: bends.collect::<Result<_>>()?, has_rest: rule.flag("useRestPoseConfig")? }
        }
        "hclLocalRangeConstraintSet" => {
            let skin = limits.buffer(rule, "referenceMeshBufferIdx")?;
            let ranges = rule.objects("localConstraints")?.into_iter().map(|range| {
                Ok(Range {
                    particle: particle(range, "particleIndex")?,
                    vertex: range.short_index("referenceVertex", limits.vertices(skin))?,
                    distance: range.real("maximumDistance")?,
                    along_normal: [range.real("minNormalDistance")?, range.real("maxNormalDistance")?],
                })
            });
            if rule.integer("shapeType")? != 0 {
                return Err(rule.invalid("only balls are known as the form of a range"));
            }
            Rule::Ranges {
                skin,
                ranges: ranges.collect::<Result<_>>()?,
                stiffness: rule.real("stiffness")?,
                has_normals: rule.flag("applyNormalComponent")?,
            }
        }
        "hclBonePlanesConstraintSet" => {
            let planes = rule.objects("bonePlanes")?.into_iter().map(|plane| {
                let equation = plane.vector("planeEquationBone")?;
                Ok(BonePlane {
                    particle: particle(plane, "particleIndex")?,
                    bone: plane.index("transformIndex", limits.bones)?,
                    normal: equation.truncate(),
                    offset: equation.w,
                    stiffness: plane.real("stiffness")?,
                })
            });
            Rule::Planes(planes.collect::<Result<_>>()?)
        }
        "hclVolumeConstraintMx" => Rule::Volume(Volume {
            frame: volume_points(rule, ["frameBatchDatas", "frameSingleDatas"], "weight", limits.particles)?,
            moved: volume_points(rule, ["applyBatchDatas", "applySingleDatas"], "stiffness", limits.particles)?,
        }),
        _ => return Err(unknown(rule)),
    })
}

/// The particles of a volume, of which files have some in groups of 16 and the rest one by one.
fn volume_points(
    rule: Fields,
    [groups, singles]: [&str; 2],
    weight: &str,
    particles: Count,
) -> Result<Vec<VolumePoint>> {
    let mut points = Vec::new();
    for group in rule.objects(groups)? {
        let places = group.points("frameVector")?.into_iter().zip(group.reals(weight)?);
        for (particle, (place, weight)) in group.numbers("particleIndex")?.into_iter().zip(places) {
            points.push(VolumePoint { particle: group.short(particle, particles)?, place, weight });
        }
    }
    for single in rule.objects(singles)? {
        points.push(VolumePoint {
            particle: single.short_index("particleIndex", particles)?,
            place: single.point("frameVector")?,
            weight: single.real(weight)?,
        });
    }
    Ok(points)
}
