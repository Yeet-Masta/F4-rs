# 1-hkx: reader for Havok's files (M6.1)

No new dependency. Two things need a change outside of my files, see "For the main session".

## Result

`f4_formats::hkx` reads Havok's binary packfiles: the owner's `.hkx` files and the Havok data inside meshes (`bhkPhysicsSystem`, `bhkRagdollSystem`, `BSClothExtraData`).

- `Packfile::read` checks the whole file once: header, sections, links, the class of each object and each list. After that, `Object`, `List` and `Value` only look into the bytes of the file.
- What a class stores is in `hkx/classes.rs`: 332 classes with 1,587 members. It is the game's own description of them, taken from its executable, and a test compares it with the game.
- `f4 inspect` shows every object with its members for an `.hkx` file, and the objects in each Havok block of a mesh.

**What was read:** 17,510 `.hkx` files with 148,491 objects, and 278,098 blocks in meshes with 1,930,959 objects. They have 164 classes.

- No byte is left unexplained, and every link leads to an object of the expected class or of one that extends it.
- The signature that each file stores for a class is the one that the game computes for it. So the descriptions fit all files.

**The one exception:** 42 files for hair and clothes have 854 objects of 20 classes of the tool that made the cloth (`hcl…Setup…`). The game has no description of them, and its own reader leaves them alone too.
They stay in the list with their name and bytes, without members. Every other object in these files is read, but those that only a tool's object leads to were not compared with the game. The cloth that the game uses is in the meshes.

## Proof

Tests are in `crates/f4-oracle/tests/hkx.rs` (5, ignored, as they need the game) and in `f4_formats::hkx` (11, which need nothing).

| Test | Oracle | What it shows |
|---|---|---|
| `classes_are_as_the_game_describes_them` | C1 | Name, parent, size, signature and every member of each class, against the game's `hkClass` objects |
| `every_file_can_be_read`, `every_part_of_a_mesh_can_be_read` | B | No unread byte, no unused link, the same signatures, and the exact numbers of files, objects and classes |
| `the_game_reads_the_same_files` | C1 | **The game's own reader takes `.hkx` files in the test process.** All 17,510 were loaded with `hkNativePackfileUtils::load`, and every member, list, text and link in its memory is what we read |
| `the_game_reads_the_same_collision` | C1 | The same for the Havok blocks of one mesh in 50: shapes, bodies, materials, ragdolls and cloth. The game's loader of meshes also says the same about the kind of each body's shape |

A second reader, written separately in Python for the lists below, found the same numbers of files and objects.

Planted errors: 14, and tests found all of them. They were a wrong offset, kind, size, signature and class of a link in the table; the near list measured from elsewhere, or with its two numbers swapped; no check of a link's class, of unused links or of gaps;
a text that ends one byte too late; 16-bit numbers with a fraction shifted; the last value of a list left out; rotation and size of a pose swapped.

Of these, only the unit tests notice the checks that were taken out, as all of the owner's files are right. The same goes for the end of texts and the last three, as the comparisons with the game use the bytes of numbers and not their values.

## For M6.0 and the steps after it

- An `.hkx` file loads in the test process without further stand-ins. So M6.2 can let the game sample an animation from the owner's files (C1). A behavior graph is loaded too, but none was run: M6.0 still has to try that.
- All 16,147 bindings of animations belong to two kinds of compression: spline (15,062) and lossless (1,085). No file has any other kind.
- Empty lists that only the running game uses are stored as empty arrays, not as zeros.
- In a compressed mesh, an item whose last three numbers are equal stands for a convex shape, and `de ad de ad` for nothing.

## Classes in the owner's files

Counts are for the base game and its six add-ons. "Blocks of meshes" are counted one by one, as a mesh can have several. Functions are those still `todo` in the ledger whose name has the class.
"That do work" leaves out constructors, destructors, and what describes, registers or finishes a class. Names of functions are partly made up by contributors, so these numbers are estimates.

"Needed" says whether functions of the class have to be ported. "Its data only" means that other code uses what it stores.

- Solver, collision detection, sampling and the like are functions of no class in this list, and come on top.
- 592 more classes are registered in the game and in none of the files: 185 of behavior, 145 of collision, 84 of cloth, 48 of ragdolls, 18 of animation and 112 others. About 1,470 functions that do work have their names. They are out of scope for M6, but for the next list.
- Of these, the game's code outside of Havok names 15, so it makes or uses them itself: `hkbCharacter`, `hkbContext`, `hknpAction`, `hknpUnaryAction`, `hknpBody`, `hknpBodyQualityLibrary`, `hknpCharacterProxyCinfo`, `hknpCharacterRigidBodyCinfo`,
  `hknpHeightFieldShape`, `hknpMinMaxQuadTree`, `hknpMaskedShape`, `hknpWorldSnapshot`, `hclSimpleWindAction`, `hkGeometry` and `hkClass`. The height field is the ground. This was searched by name, so it can miss some.

### Behavior: 82 classes, with 570 functions that do work

| Class | `.hkx` files | Objects | Blocks of meshes | Objects | Functions: all | that do work | Needed |
|---|---:|---:|---:|---:|---:|---:|---|
| `hkbVariableValueSet` | 778 | 778 | 0 | 0 | 2 | 2 | yes |
| `hkbBehaviorGraph` | 450 | 450 | 0 | 0 | 87 | 81 | yes |
| `hkbBehaviorGraphData` | 450 | 450 | 0 | 0 | 2 | 2 | yes |
| `hkbBehaviorGraphStringData` | 450 | 450 | 0 | 0 | 0 | 0 | its data only |
| `hkbStateMachine` | 450 | 2,075 | 0 | 0 | 78 | 60 | yes |
| `hkbStateMachineStateInfo` | 449 | 7,230 | 0 | 0 | 0 | 0 | its data only |
| `hkbStateMachineTransitionInfoArray` | 379 | 4,727 | 0 | 0 | 0 | 0 | its data only |
| `hkbBlendingTransitionEffect` | 378 | 1,692 | 0 | 0 | 22 | 21 | yes |
| `hkbProjectData` | 342 | 342 | 0 | 0 | 2 | 0 | its data only |
| `hkbProjectStringData` | 342 | 342 | 0 | 0 | 1 | 0 | its data only |
| `hkbCharacterData` | 328 | 328 | 0 | 0 | 2 | 2 | yes |
| `hkbCharacterStringData` | 328 | 328 | 0 | 0 | 2 | 1 | its data only |
| `hkbMirroredSkeletonInfo` | 328 | 328 | 0 | 0 | 2 | 1 | yes |
| `hkbClipGenerator` | 235 | 4,505 | 0 | 0 | 36 | 35 | yes |
| `hkbStateMachineEventPropertyArray` | 225 | 2,969 | 0 | 0 | 0 | 0 | its data only |
| `hkbVariableBindingSet` | 222 | 4,137 | 0 | 0 | 14 | 10 | yes |
| `BGSGamebryoSequenceGenerator` | 209 | 1,427 | 0 | 0 | 7 | 7 | yes |
| `hkbModifierGenerator` | 185 | 2,260 | 0 | 0 | 8 | 7 | yes |
| `hkbClipTriggerArray` | 166 | 2,391 | 0 | 0 | 2 | 0 | its data only |
| `hkbBlenderGeneratorChild` | 160 | 2,727 | 0 | 0 | 2 | 1 | yes |
| `hkbStringEventPayload` | 160 | 774 | 0 | 0 | 3 | 0 | its data only |
| `hkbBlenderGenerator` | 131 | 917 | 0 | 0 | 21 | 20 | yes |
| `hkbModifierList` | 126 | 730 | 0 | 0 | 7 | 7 | yes |
| `hkbBoneWeightArray` | 122 | 1,081 | 0 | 0 | 1 | 0 | its data only |
| `BSIsActiveModifier` | 109 | 599 | 0 | 0 | 6 | 4 | yes |
| `hkbBehaviorReferenceGenerator` | 84 | 131 | 0 | 0 | 9 | 7 | yes |
| `hkbEventDrivenModifier` | 84 | 292 | 0 | 0 | 13 | 11 | yes |
| `BSAssignVariablesModifier` | 73 | 283 | 0 | 0 | 4 | 2 | yes |
| `hkbEventRangeDataArray` | 67 | 102 | 0 | 0 | 1 | 0 | its data only |
| `hkbEventsFromRangeModifier` | 67 | 102 | 0 | 0 | 9 | 7 | yes |
| `hkbManualSelectorGenerator` | 57 | 134 | 0 | 0 | 16 | 16 | yes |
| `BSModifyOnceModifier` | 56 | 124 | 0 | 0 | 11 | 7 | yes |
| `hkbBoneIndexArray` | 53 | 246 | 0 | 0 | 1 | 0 | its data only |
| `DynamicAnimationTaggingGenerator` | 48 | 256 | 0 | 0 | 7 | 6 | yes |
| `BSBehaviorGraphSwapGenerator` | 47 | 47 | 0 | 0 | 10 | 6 | yes |
| `hkbEvaluateExpressionModifier` | 46 | 111 | 0 | 0 | 16 | 15 | yes |
| `hkbExpressionDataArray` | 46 | 111 | 0 | 0 | 3 | 0 | its data only |
| `hkbReferencePoseGenerator` | 45 | 106 | 0 | 0 | 4 | 2 | yes |
| `BSTimerModifier` | 43 | 68 | 0 | 0 | 3 | 2 | yes |
| `hkbKeyframeBonesModifier` | 42 | 60 | 0 | 0 | 7 | 5 | yes |
| `hkbPoweredRagdollControlsModifier` | 42 | 85 | 0 | 0 | 5 | 4 | yes |
| `BSEventOnDeactivateModifier` | 41 | 220 | 0 | 0 | 4 | 3 | yes |
| `BSEventEveryNEventsModifier` | 40 | 100 | 0 | 0 | 5 | 4 | yes |
| `hkbTimerModifier` | 38 | 56 | 0 | 0 | 8 | 6 | yes |
| `hkbGetUpModifier` | 37 | 39 | 0 | 0 | 8 | 8 | yes |
| `hkbPoseMatchingGenerator` | 37 | 111 | 0 | 0 | 16 | 12 | yes |
| `hkbRigidBodyRagdollControlsModifier` | 37 | 37 | 0 | 0 | 4 | 3 | yes |
| `hkbTwistModifier` | 37 | 218 | 0 | 0 | 9 | 7 | yes |
| `hkbLayer` | 35 | 158 | 0 | 0 | 5 | 0 | its data only |
| `hkbLayerGenerator` | 35 | 41 | 0 | 0 | 19 | 19 | yes |
| `BSRagdollContactListenerModifier` | 34 | 37 | 0 | 0 | 6 | 5 | yes |
| `BSInterpValueModifier` | 31 | 42 | 0 | 0 | 4 | 3 | yes |
| `BSLookAtModifier` | 31 | 47 | 0 | 0 | 10 | 9 | yes |
| `BSGetTimeStepModifier` | 29 | 30 | 0 | 0 | 3 | 1 | yes |
| `BSiStateTaggingGenerator` | 26 | 91 | 0 | 0 | 8 | 6 | yes |
| `hkbDampingModifier` | 24 | 52 | 0 | 0 | 8 | 6 | yes |
| `BSCyclicBlendTransitionGenerator` | 17 | 81 | 0 | 0 | 14 | 13 | yes |
| `hkbFootIkControlsModifier` | 16 | 16 | 0 | 0 | 8 | 4 | yes |
| `BSDirectAtModifier` | 15 | 39 | 0 | 0 | 8 | 6 | yes |
| `hkbExpressionCondition` | 14 | 55 | 0 | 0 | 3 | 2 | yes |
| `hkbFootIkDriverInfo` | 14 | 14 | 0 | 0 | 2 | 1 | yes |
| `BSBoneSwitchGenerator` | 9 | 27 | 0 | 0 | 8 | 7 | yes |
| `BSBoneSwitchGeneratorBoneData` | 9 | 27 | 0 | 0 | 3 | 1 | yes |
| `hkbGeneratorTransitionEffect` | 9 | 68 | 0 | 0 | 18 | 17 | yes |
| `BSRootTwistModifier` | 8 | 11 | 0 | 0 | 3 | 3 | yes |
| `BSLookAtCapturePoseModifier` | 7 | 28 | 0 | 0 | 5 | 3 | yes |
| `hkbMirrorModifier` | 6 | 23 | 0 | 0 | 6 | 5 | yes |
| `BSOffsetAnimationGenerator` | 5 | 5 | 0 | 0 | 12 | 10 | yes |
| `hkbHandIkDriverInfo` | 4 | 4 | 0 | 0 | 4 | 1 | yes |
| `hkbJigglerGroup` | 4 | 13 | 0 | 0 | 2 | 1 | yes |
| `hkbJigglerModifier` | 4 | 13 | 0 | 0 | 18 | 17 | yes |
| `BSDirectAtCapturePoseModifier` | 3 | 6 | 0 | 0 | 5 | 4 | yes |
| `BSEventOnFalseToTrueModifier` | 2 | 2 | 0 | 0 | 4 | 2 | yes |
| `BSLimbCycleModifier` | 2 | 4 | 0 | 0 | 4 | 3 | yes |
| `BSRandomAlarmModifier` | 2 | 6 | 0 | 0 | 7 | 4 | yes |
| `BSSpeedSamplerModifier` | 2 | 2 | 0 | 0 | 3 | 1 | yes |
| `hkbGetHandleOnBoneModifier` | 2 | 3 | 0 | 0 | 6 | 3 | yes |
| `hkbHandIkControlsModifier` | 2 | 2 | 0 | 0 | 5 | 4 | yes |
| `hkbStringCondition` | 2 | 3 | 0 | 0 | 2 | 1 | yes |
| `BSPassByTargetTriggerModifier` | 1 | 1 | 0 | 0 | 4 | 2 | yes |
| `BSReverseSpineTwistModifier` | 1 | 1 | 0 | 0 | 8 | 6 | yes |
| `BSTweenerModifier` | 1 | 2 | 0 | 0 | 6 | 6 | yes |

### Animation: 7 classes, with 107 functions that do work

| Class | `.hkx` files | Objects | Blocks of meshes | Objects | Functions: all | that do work | Needed |
|---|---:|---:|---:|---:|---:|---:|---|
| `hkaAnimationContainer` | 16,390 | 16,390 | 0 | 0 | 0 | 0 | its data only |
| `hkaAnimationBinding` | 16,147 | 16,147 | 0 | 0 | 5 | 4 | yes |
| `hkaDefaultAnimatedReferenceFrame` | 15,190 | 15,190 | 0 | 0 | 6 | 4 | yes |
| `hkaSplineCompressedAnimation` | 15,062 | 15,062 | 0 | 0 | 76 | 65 | yes |
| `hkaLosslessCompressedAnimation` | 1,085 | 1,085 | 0 | 0 | 18 | 17 | yes |
| `hkaSkeleton` | 241 | 284 | 600 | 600 | 9 | 3 | yes |
| `hkaSkeletonMapper` | 43 | 86 | 0 | 0 | 15 | 14 | yes |

### Collision: 15 classes, with 106 functions that do work

| Class | `.hkx` files | Objects | Blocks of meshes | Objects | Functions: all | that do work | Needed |
|---|---:|---:|---:|---:|---:|---:|---|
| `hknpPhysicsSystemData` | 0 | 0 | 277,498 | 277,498 | 11 | 9 | yes |
| `hknpCompressedMeshShape` | 7 | 10 | 156,378 | 169,582 | 17 | 15 | yes |
| `hknpCompressedMeshShapeData` | 7 | 10 | 156,378 | 169,582 | 1 | 0 | its data only |
| `hknpBSMaterialProperties` | 0 | 0 | 156,378 | 169,582 | 3 | 1 | yes |
| `hknpShapeMassProperties` | 41 | 1,014 | 143,241 | 220,592 | 3 | 0 | its data only |
| `hknpConvexPolytopeShape` | 22 | 125 | 143,138 | 220,482 | 13 | 11 | yes |
| `hknpScaledConvexShape` | 0 | 0 | 94,759 | 100,169 | 2 | 1 | yes |
| `hknpStaticCompoundShape` | 0 | 0 | 87,920 | 88,429 | 15 | 11 | yes |
| `hknpStaticCompoundShapeData` | 0 | 0 | 87,920 | 88,429 | 1 | 0 | its data only |
| `hknpDynamicCompoundShape` | 0 | 0 | 8,601 | 8,971 | 22 | 19 | yes |
| `hknpDynamicCompoundShapeData` | 0 | 0 | 8,601 | 8,971 | 1 | 0 | its data only |
| `hknpCapsuleShape` | 39 | 933 | 1,556 | 4,313 | 13 | 10 | yes |
| `hknpSphereShape` | 0 | 0 | 207 | 279 | 7 | 5 | yes |
| `hknpConvexShape` | 0 | 0 | 110 | 110 | 25 | 22 | yes |
| `hknpPhysicsSceneData` | 43 | 43 | 0 | 0 | 3 | 2 | yes |

### Ragdolls and joints: 10 classes, with 72 functions that do work

| Class | `.hkx` files | Objects | Blocks of meshes | Objects | Functions: all | that do work | Needed |
|---|---:|---:|---:|---:|---:|---:|---|
| `hkpPositionConstraintMotor` | 42 | 42 | 358 | 358 | 1 | 1 | yes |
| `hkpRagdollConstraintData` | 39 | 669 | 269 | 1,128 | 22 | 16 | yes |
| `hkpLimitedHingeConstraintData` | 35 | 238 | 231 | 666 | 16 | 10 | yes |
| `hknpRagdollData` | 43 | 43 | 188 | 188 | 6 | 1 | yes |
| `hkpBallAndSocketConstraintData` | 0 | 0 | 9 | 284 | 16 | 12 | yes |
| `hkpHingeConstraintData` | 0 | 0 | 9 | 18 | 12 | 9 | yes |
| `hknpBreakableConstraintData` | 1 | 1 | 7 | 11 | 7 | 4 | yes |
| `hkpPrismaticConstraintData` | 0 | 0 | 3 | 8 | 7 | 4 | yes |
| `hkpFixedConstraintData` | 1 | 3 | 0 | 0 | 15 | 11 | yes |
| `hkpStiffSpringConstraintData` | 0 | 0 | 1 | 2 | 6 | 4 | yes |

### Cloth: 46 classes, with 101 functions that do work

| Class | `.hkx` files | Objects | Blocks of meshes | Objects | Functions: all | that do work | Needed |
|---|---:|---:|---:|---:|---:|---:|---|
| `hclCollidable` | 36 | 124 | 391 | 1,294 | 4 | 1 | yes |
| `hclBufferDefinition` | 0 | 0 | 412 | 451 | 3 | 2 | yes |
| `hclClothData` | 0 | 0 | 412 | 451 | 5 | 1 | yes |
| `hclClothState` | 0 | 0 | 412 | 900 | 2 | 0 | its data only |
| `hclMoveParticlesOperator` | 0 | 0 | 412 | 451 | 8 | 6 | yes |
| `hclObjectSpaceSkinPNOperator` | 0 | 0 | 412 | 453 | 5 | 4 | yes |
| `hclScratchBufferDefinition` | 0 | 0 | 412 | 453 | 2 | 1 | yes |
| `hclSimClothData` | 0 | 0 | 412 | 451 | 15 | 3 | yes |
| `hclSimClothPose` | 0 | 0 | 412 | 451 | 2 | 0 | its data only |
| `hclSimpleMeshBoneDeformOperator` | 0 | 0 | 412 | 451 | 5 | 4 | yes |
| `hclSimulateOperator` | 0 | 0 | 412 | 451 | 18 | 15 | yes |
| `hclTransformSetDefinition` | 0 | 0 | 412 | 451 | 2 | 1 | yes |
| `hclStandardLinkConstraintSet` | 0 | 0 | 410 | 449 | 3 | 2 | yes |
| `hclStretchLinkConstraintSet` | 0 | 0 | 405 | 444 | 4 | 3 | yes |
| `hclBendStiffnessConstraintSet` | 0 | 0 | 388 | 423 | 4 | 3 | yes |
| `hclTaperedCapsuleShape` | 22 | 66 | 290 | 840 | 7 | 4 | yes |
| `hclLocalRangeConstraintSet` | 0 | 0 | 299 | 318 | 6 | 4 | yes |
| `hclCopyVerticesOperator` | 0 | 0 | 298 | 320 | 10 | 8 | yes |
| `hclCapsuleShape` | 36 | 58 | 157 | 454 | 6 | 3 | yes |
| `hclGatherAllVerticesOperator` | 0 | 0 | 129 | 129 | 10 | 9 | yes |
| `hclClothContainer` | 42 | 42 | 0 | 0 | 1 | 0 | its data only |
| `hclClothSetupContainer` | 42 | 42 | 0 | 0 | 0 | 0 | no, unknown to the game |
| `hclClothSetupObject` | 42 | 42 | 0 | 0 | 0 | 0 | no, unknown to the game |
| `hclClothStateSetupObject` | 42 | 84 | 0 | 0 | 0 | 0 | no, unknown to the game |
| `hclMeshBoneDeformSetupObject` | 42 | 42 | 0 | 0 | 0 | 0 | no, unknown to the game |
| `hclMoveFixedParticlesSetupObject` | 42 | 42 | 0 | 0 | 0 | 0 | no, unknown to the game |
| `hclNamedSetupMesh` | 42 | 42 | 0 | 0 | 0 | 0 | no, unknown to the game |
| `hclNamedTransformSetSetupObject` | 42 | 42 | 0 | 0 | 0 | 0 | no, unknown to the game |
| `hclScratchBufferSetupObject` | 42 | 42 | 0 | 0 | 0 | 0 | no, unknown to the game |
| `hclSimClothBufferSetupObject` | 42 | 42 | 0 | 0 | 0 | 0 | no, unknown to the game |
| `hclSimClothSetupObject` | 42 | 42 | 0 | 0 | 0 | 0 | no, unknown to the game |
| `hclSimulateSetupObject` | 42 | 42 | 0 | 0 | 0 | 0 | no, unknown to the game |
| `hclSimulationSetupMesh` | 42 | 42 | 0 | 0 | 0 | 0 | no, unknown to the game |
| `hclSkinSetupObject` | 42 | 42 | 0 | 0 | 0 | 0 | no, unknown to the game |
| `hclStandardLinkSetupObject` | 42 | 42 | 0 | 0 | 0 | 0 | no, unknown to the game |
| `hclStaticDisplayBufferSetupObject` | 42 | 42 | 0 | 0 | 0 | 0 | no, unknown to the game |
| `hclStretchLinkSetupObject` | 42 | 42 | 0 | 0 | 0 | 0 | no, unknown to the game |
| `hclVertexGatherSetupObject` | 42 | 42 | 0 | 0 | 0 | 0 | no, unknown to the game |
| `hclBendStiffnessSetupObject` | 36 | 36 | 0 | 0 | 0 | 0 | no, unknown to the game |
| `hclVolumeConstraintSetupObject` | 34 | 34 | 0 | 0 | 0 | 0 | no, unknown to the game |
| `hclLocalRangeSetupObject` | 28 | 28 | 0 | 0 | 0 | 0 | no, unknown to the game |
| `hclVolumeConstraintMx` | 0 | 0 | 22 | 26 | 13 | 8 | yes |
| `hclBendLinkConstraintSet` | 0 | 0 | 2 | 2 | 4 | 3 | yes |
| `hclBonePlanesConstraintSet` | 0 | 0 | 2 | 4 | 5 | 4 | yes |
| `hclCompressibleLinkConstraintSet` | 0 | 0 | 2 | 2 | 4 | 3 | yes |
| `hclGatherSomeVerticesOperator` | 0 | 0 | 2 | 2 | 9 | 9 | yes |

### For all of them: 4 classes, with 26 functions that do work

| Class | `.hkx` files | Objects | Blocks of meshes | Objects | Functions: all | that do work | Needed |
|---|---:|---:|---:|---:|---:|---:|---|
| `hkRefCountedProperties` | 41 | 1,014 | 276,655 | 390,174 | 9 | 4 | yes |
| `hkRootLevelContainer` | 17,510 | 17,510 | 412 | 412 | 9 | 2 | yes |
| `hkMemoryResourceContainer` | 13,174 | 13,174 | 0 | 0 | 11 | 10 | no, all are empty |
| `hkSimpleLocalFrame` | 244 | 244 | 0 | 0 | 11 | 10 | yes |

## What does not fit into `f4_physics::System`

Counted over all systems: 277,686 in meshes and 43 in `.hkx` files. The second number of each pair is for the `.hkx` files.

**Shapes**

| In the files | Count | In `Shape` |
|---|---:|---|
| Triangles with convex shapes among them | 6,555 of 169,582 meshes; 7 of 7 | **No.** `Mesh` has only triangles. It can become a `Compound` of a `Mesh` and the convex shapes, but then numbers of parts change |
| Triangles with a collision filter of their own | 2,604 meshes with more than one filter | **No.** A `Material` has no filter, and `Filter` belongs to the whole body |
| Convex shapes stretched along their axes | 99,147 of 100,169 scaled ones | After stretching the points. `Transform` has one size for all axes |
| Balls that are not at the origin | 51 of 279 | As a `Compound` with one part |
| Compounds whose parts may change while the game runs | 8,971 | As `Compound`, but it cannot say which ones they are |
| Balls, capsules, convex shapes, compounds with parts of one size along all axes | all others | Yes. No compound has another one inside, and no part is stretched |

**Bodies**

| In the files | Count | In `Body` |
|---|---:|---|
| Bodies that only notice what enters them (trigger type 2) | 552 in 536 meshes | **No.** Nothing in `Body`, `Filter` or `Material` says so |
| Highest speeds other than most have | 358 of 14,935 properties of motion; all 955 | **No.** Most have 104.4 m/s and 31.6 rad/s, those of `.hkx` files 200 and 100 |
| Bodies with a mass of 0 that have a motion | 2,406 | As `Keyframed`, if that is what they are. Not checked with the game |
| Gravity and time at another rate | none | Not needed |

**Materials:** every one of the 336,330 and 962 fits. Both frictions are the same in each, friction combines by the lower value and bounce by the higher one, and no surface moves by itself. `Material` does not say how values combine, so this belongs into the engine.

**Joints**

| In the files | Count | In `Joint` |
|---|---:|---|
| Ragdoll joints: a cone, a second limit between planes, and a twist | 1,128; 669 | **Not exactly.** `turn` has a range for each axis, which is a box and no cone |
| Limited hinges | 666; 238 | Yes |
| Friction against turning | 1,794 joints; 565 | **No** |
| Motors: a position motor in joints that is switched off in the file | 1,461; 906 | **No.** `Drive` has one strength for a whole ragdoll, but none of the motor's own numbers |
| Limits that give way softly (0.8 for ragdoll joints) | 1,128; 669 | **No** |
| Springs that hold a distance | 2 in one mesh | **No** |
| Ball joints, hinges, sliders, fixed joints | 284, 18, 8; 3 fixed ones | Yes |
| Joints that break | 11; 1 | Yes, if the threshold means the same |
| Joints with the world | 170 | Yes |

## Decisions, with reasons

- **The table has the classes of the owner's files only**, with what they extend and contain. A mod's file can have one of the other 592. Such an object is kept with its name and bytes, and everything else in the file can be read.
  Adding classes needs nothing but rows in `classes.rs`, and the test checks them.
- **Members are found by Havok's own names**, such as `get("convexRadius")`. This is right for a description that comes from the game at run time. The steps that port something should read what they need once into types of their own, and not carry these names further.
- **Values are looked at, not copied.** The reader keeps the file's bytes, and a list of numbers can be had as bytes.
- **Files are checked more strictly than the game does it.** The game applies any link blindly and would crash on a wrong one. Ours refuses files with links that no member has, or with lists that are larger than the file together.
- **Only files of this version and layout are read** (`hk_2014.1.0-r1`, 64 bits), as the game does. It refuses others too.

## Not tested

- Names of the values of enums. The game has them, and they are not in the table: `f4 inspect` shows numbers.
- `hkPackfileData` and the other readers of `hkSerializeUtil` (tagfiles, XML). None of the owner's files needs them. Their rows stay `todo`.
- Whether the game really takes bodies without mass for keyframed ones.
- Files of mods.
- Speed. All `.hkx` files are unpacked and read in about 5 s on four cores in a build for debug.

## Rows for CHANGES.md

None: files that the game can use are read the same.

## For the main session

- `crates/f4-oracle/tests/kinds.rs` still lists `hkx` under `LATER`. It can move to the kinds that are read.
- DECISIONS.md, "Files that wait", names `.hkx`.
- `f4_physics` needs answers for the rows in bold above before M6.3 and M6.4. The trigger bodies, the filters of triangles and the convex shapes in meshes matter most.

## Review against the skill `rust-port`

Done with the version of the skill that main has since pull request 14, over the whole diff: `own-`, `err-`, `mem-`, `num-`, `api-`, `type-`, `conv-`, `const-`, `macro-`, `pat-`, `name-`, `doc-`, `coll-`, `test-`, `unsafe-`, `lint-`, `anti-`, and `references/house-style.md`.

Repaired:

- `pat-exhaustive-enum`: the check of a value had a `_` that would have taken a new kind for a plain number.
- `unsafe-sound-abstractions`: functions of the test that read at an address are `unsafe fn` now, and names come from methods of the game's own objects.
- `anti-over-abstraction`: an `IntoIterator` with a boxed iterator, which nothing used, is gone. So is a list that was joined only to see whether it is empty.
- `doc-first-sentence`: eight kinds of numbers all said "A number."

Left aside, with the reason:

- `type-no-stringly` for the names of classes and members: they are Havok's own, and the table is its description. See "Decisions".
- `name-iter-method` asks for `IntoIterator` beside `iter`: nothing needs it, and its iterator has no name that could be written.
- `num-cast-try-from` for `u32` to `usize`: the crate does this everywhere, and no number is lost on 64 bits.
- The file recipe's last step, to move `hkx` from `LATER` in `kinds.rs`: that file is not mine.

## `mark` commands

```
cargo xtask mark ported "f4_formats::hkx::Header::read crates/f4-formats/src/hkx.rs::other_files_are_errors" 0x14174ad70 0x1417f4d90
cargo xtask mark ported "f4_formats::hkx::Section::read crates/f4-oracle/tests/hkx.rs::the_game_reads_the_same_files" 0x1417f4bf0 0x1417f4c50
cargo xtask mark ported "f4_formats::hkx::Packfile::read crates/f4-oracle/tests/hkx.rs::the_game_reads_the_same_files" 0x14174a0e0 0x14174a2c0 0x14174a6d0 0x14174b030 0x14174b0a0 0x14174b150
cargo xtask mark ported "f4_formats::hkx::Packfile::root crates/f4-oracle/tests/hkx.rs::the_game_reads_the_same_files" 0x14174c2c0
cargo xtask mark ported "f4_formats::hkx::object::Object::class_name crates/f4-formats/src/hkx.rs::reads_objects_and_what_they_refer_to" 0x14174aaa0 0x14174c360
cargo xtask mark dropped "the reader borrows the bytes of the file and needs no buffer of its own" 0x14174a220 0x14174af40 0x14174c590
cargo xtask mark dropped "objects are only looked at in the bytes of the file, so there is nothing to take down" 0x14174abb0 0x14174ac90 0x14174bb60 0x14174bd10 0x14174bd70 0x14174c070 0x14174c0a0
cargo xtask mark dropped "no file of the game has links to other files, and f4_formats::hkx refuses them" 0x14174ab20 0x14174b3f0 0x14174c3a0 0x14174c3c0 0x1418e1ff0 0x1418e20d0 0x1418e21b0 0x1418e2210
```

Rows of the packfile reader that stay `todo`: `readPredicates`, which only the function that guesses a file's format calls; the name of `hkNativeResource`; two copies of functions of arrays; and the descriptions of the header's two classes.

## Slices that should follow

1. M6.0, the rest: let the game sample an animation and run a behavior graph from the owner's files.
2. M6.2: skeletons, spline and lossless animations. Everything that they store can be read now.
3. The step from these files to `f4_physics::System`, after the questions above are answered.
