# 2-havok-closed: what the reader of Havok's files answers (slice 29)

No new dependency, and no code of the program changed. Slice 29 had 1,108 open rows: 852 are closed, 256 stay `todo`. The branch begins at `claude/2-train12`, which has `2-map-havok`.

## What the brief expected, and what was found

- **The writer is not only for meshes.** Three ways lead into it:
  1. `SaveBinary` of collision, ragdolls and cloth. The one console command behind it is `SetTargetRefractionFire` (`strf`, 0x140520230), which writes `Data\Meshes\TestSave.nif`. `NiObject::CreateDeepCopy` also saves, but only keys of animations.
  2. `hkbnpPhysicsInterface::onBodyCreatedSignal` (0x1418d4b60) **copies the local frame of a new body by saving it into memory and loading it again**. That is a `clone` for whoever ports ragdolls.
  3. `SaveWorld` of the console writes the other format (tagfiles) with `saveTagfile`.
- **M12 may need the writer.** After this brief was written, the owner took back the tools for developers, with `BSClothExtraData::SaveBinary` (three rows) and `SaveWorld` (56) among them, and `2-dev-tools` left both for M12. The brief's order was followed: 45 rows that only save are `dropped`. To open them again, search the ledgers for "only saves files of Havok". `SaveWorld` also uses `hkDataObjectNative`, and the writer uses the copier (`copies objects by their descriptions`).
- **`hkDataObjectNative` and `hkVariantDataUtil` belong to the reader.** `loadNewPackfileOnHeap` (0x141502a60) copies each object of a file through them.
- **359 rows that only need `mark`** were 370: 326 classes and 44 lists of their members.

## Closed

| Status | Path and proof, or reason | Rows |
|---|---|---:|
| `ported` | f4_formats::hkx::class::Class::all hkx.rs::classes_are_as_the_game_describes_them | 370 |
| `dropped` | only for the original's own reader of files, in whose place f4_formats::hkx::Packfile is | 140 |
| `generated` |  | 80 |
| `dropped` | gets an object ready after loading: stores only tables of functions, first values of what no file saves, and numbers that the file has already | 48 |
| `dropped` | only saves files of Havok: for meshes, and for a copy in memory of the place where a body begins. Open it again for M12, if that writes the cloth of meshes | 45 |
| `dropped` | a registry of classes, tables of functions and loaders; f4_formats::hkx::Class::find needs only names | 35 |
| `dropped` | copies objects by their descriptions, for graphs and the writer of files; f4_animation::graph shares what never changes and makes its own state | 28 |
| `dropped` | named resources that a file can have beside its objects: 13,174 files have a container for them, and all are empty | 28 |
| `ported` | f4_formats::hkx::Packfile::read hkx.rs::the_game_reads_the_same_files | 13 |
| `dropped` | works out places of members for other computers and compilers; f4_formats::hkx::Class has those of the files | 11 |
| `dropped` | hands out the description of a class; a class is a name for f4_formats::hkx::Object::is_a | 11 |
| `dropped` | asks for a part of the description of a class, which the public fields of f4_formats::hkx::Class have | 10 |
| `dropped` | works out the checksum of a description; f4_formats::hkx::Class::signature has it | 5 |
| `dropped` | reads a Havok file through a stream; f4_formats::hkx does it | 5 |
| `dropped` | numbers of optional parts that a file needs, which the loader of the game skips, as f4_formats::hkx does | 4 |
| `dropped` | reads a value of an object by the description of its class, for the named resources of files, which are all empty | 4 |
| `dropped` | finds an attribute of a class or member: what runs after loading, which only sets tables of functions, and which bindings of graphs go out, which f4_animation::graph knows | 3 |
| `ported` | f4_formats::hkx::object::Object::members hkx.rs::members_are_found_as_in_the_game | 2 |
| `ported` | f4_formats::hkx::object::Object::class_name hkx.rs::members_are_found_as_in_the_game | 1 |
| `ported` | f4_formats::hkx::class::Class::is_a hkx.rs::classes_are_found_as_in_the_game | 1 |
| `ported` | f4_formats::hkx::object::Object::get hkx.rs::members_are_found_as_in_the_game | 1 |
| `ported` | f4_formats::hkx::object::Object::class_name hkx.rs::objects_are_found_by_class_as_in_the_game | 1 |
| `ported` | f4_formats::hkx::class::Class::find hkx.rs::classes_are_found_as_in_the_game | 1 |
| `ported` | f4_formats::hkx::class::Kind::size hkx.rs::classes_are_as_the_game_describes_them | 1 |
| `ported` | f4_formats::hkx::class::Kind::size hkx.rs::classes_are_found_as_in_the_game | 1 |
| `ported` | f4_formats::hkx::Header::read crates/f4-formats/src/hkx.rs::other_files_are_errors | 1 |
| `dropped` | the class of a shape is a variant of f4_physics::Shape | 1 |
| `dropped` | fills in the description of a class when the game starts; f4_formats::hkx::Class is a constant | 1 |

## Nothing answers these

1. **A file whose classes are described differently is not noticed.** `classSignaturesUpToDate` (0x141501ea0, `todo`) compares the signature of each class that a file names. If one differs or is unknown, the original gives the file to its converter for old versions. `Packfile::read` keeps the signature in `Object::signature` and compares nothing, so the file of a mod that was made with other classes is either refused by chance or read wrongly. All files of the game have the right ones (`every_file_can_be_read` checks that). Repair: refuse an object of a known class with another signature, in `hkx.rs` of `f4-formats`, which was not mine to change.
2. **221 classes have a description that `f4_formats::hkx` does not have** (255 rows: 223 descriptions, as `hkClass` and `hkClassMember` have an older one too, and 32 lists of members). No file of the game has them. 376 others like them were given back to M12 by the owner, so these stay `todo` for M12 too. The list is below. The table can be made from the executable, as `classes_are_as_the_game_describes_them` already reads every description.

Values that a class has by default, its version and its attributes are not in our table either. Only tagfiles and old versions need them (M12).

## Tests

Three new ones in `crates/f4-oracle/tests/hkx.rs`. The expected values come from the game's own functions:

| Test | Asks the game | Compares |
|---|---|---|
| `classes_are_found_as_in_the_game` | `getClassByName`, `isSuperClass`, `getArrayMemberSize` | Each of 332 classes by name, each pair of them, the size of what is in each list |
| `members_are_found_as_in_the_game` | `getNumMembers`, `getMember`, `getMemberByName` | Every member of each class in a tenth of the meshes in `Fallout4 - Meshes.ba2` |
| `objects_are_found_by_class_as_in_the_game` | `findObjectByType` | Every object in the roots of the same files, also the second of a class |

**Six planted errors, all found:** ancestors only up to the parent, `find` one place off, a struct in a list 8 bytes too large, the own members before those of the parent, `get` without the first member, and the name of the parent for the class. The test for objects alone sees only some of them, as a class that is not found also spoils reading the file.

**What load hooks store** (48 rows) was checked twice: the code was read, and `the_game_reads_the_same_files` runs them all and finds every saved member unchanged in 17,510 files.

**100 random rows** were read again in the machine code, with all that calls them or has them in a table. All were right. Addresses without the leading `0x`: 1414fffe0 1414ffff0 141504420 141504900 141504930 1415054a0 141506750 1417488a0 141748eb0 14174c640 1417c5260 1417c8560 1417d8c20 1417da290 1417da2b0 1417da5a0 1417dacd0 1417dad80 1417dada0 1417dadc0 1417daed0 1417db0c0 1417e2990 1417fa130 1418b9610 1418bc700 1418e2470 141932840 141932dc0 141933440 141935400 1419389d0 141938d70 1419b4940 1419b5de0 1419c9fa0 1419cb460 1419cbae0 141a6a5e0 141de1fa0 141de76c0 141df38b0 141df3ab0 141df4d20 141dfa3b0 141e00d40 141e0c270 141ef8cc0 141efaf80 142ae17f0 142ae1880 142ae1c20 142ae1e50 142ae2b40 142ae4620 142ae4750 142ae50f0 142ae5290 142ae5590 142ae5fa0 142ae67e0 142ae7670 142ae80a0 142ae8160 142ae8640 142ae8db0 142ae8e10 142ae92a0 142af93e0 142afab00 142afb890 142afbe10 142afc030 142afc3e0 142afcad0 142afce10 142afce80 142afd240 142afde10 142aff570 142b021e0 142b05c40 142b069c0 142b06ce0 142b07030 142b095a0 142b09cb0 142b0a1a0 142b0a7a0 142b0abf0 142b0bd50 142b0c030 142b0c7d0 142b0cda0 142b0f690 142b101d0 142b11a60 142b123d0 142b12500 142b133f0

## Not tested

- That nothing else saves was found by following calls and tables (the tools of `2-map-havok`), not by running the game.
- That all containers of resources are empty is from `notes/1-hkx.md` and the map. A mod could fill one: its objects then stay in the list of the file, and nobody looks for them by name.
- No file of a mod was read.

## Decisions, for `DECISIONS.md`

- **Classes of Havok that no file has stay `todo` for M12**, also where only their description is left. They are not `dropped`, as the owner wants all of Havok.
- **Copying a graph is no work of its own**: the original copies all objects by their descriptions, `f4_animation::graph` shares what never changes.

`CHANGES.md`: no row. Nothing that one sees differs.

## Slices that should follow

1. Refuse files with other signatures (see above): a few lines and a test.
2. M12: the 221 descriptions, then the writer, if `SaveWorld` and the cloth of meshes are wanted.
3. `bhkStream::SaveBinary` (0x141dba830, 0x141dba420) and `SaveBinary` of collision and ragdolls are rows of `bshavok` and not of this slice. They fall with slice 42 of `2-map-engine`, or go to M12.

## Commands

`cargo xtask mark -` with one line for each row of the table under "Closed". No other `mark` was run.

## The rows for M12

255 rows, without the leading `0x`: 142ae2840 142ae2bd0 142ae2dd0 142ae31a0 142ae31d0 142ae3240 142ae3250 142ae32c0 142ae3320 142ae3330 142ae33a0 142ae3410 142ae3d00 142ae3d60 142ae3f60 142ae41a0 142ae4200 142ae4260 142ae43a0 142ae4410 142ae49e0 142ae4ab0 142ae4b20 142ae5910 142ae5c00 142ae5da0 142ae5e70 142ae61b0 142ae6220 142ae62f0 142ae6360 142ae6430 142ae64a0 142ae6570 142ae65e0 142ae66b0 142ae6710 142ae68d0 142ae6930 142ae6990 142ae69c0 142ae6b20 142ae6c50 142ae7750 142ae77b0 142ae7810 142ae78e0 142ae7950 142ae79c0 142ae7f00 142ae7fd0 142ae8370 142ae8770 142ae8830 142ae8890 142ae88f0 142ae89c0 142ae8a30 142ae8aa0 142ae8b70 142ae8bd0 142ae8c30 142ae8f90 142ae9060 142ae9130 142ae9590 142ae95f0 142ae9650 142ae96b0 142ae9710 142ae9770 142ae9b00 142ae9b70 142ae9be0 142ae9cb0 142ae9d20 142ae9d40 142ae9dc0 142ae9e20 142ae9ef0 142ae9f00 142ae9fd0 142aea030 142aea110 142aea170 142aea580 142aea5f0 142aea660 142aeae60 142aeaf40 142aeb0c0 142aeb120 142aeb180 142aeb1f0 142aeb250 142af9550 142af9690 142af96f0 142af9750 142af97c0 142af9820 142af9cc0 142af9f70 142af9fe0 142afa120 142afa200 142afa2a0 142afa440 142afa780 142afb0b0 142afb180 142afb4c0 142afb9e0 142afbba0 142afbc70 142afc650 142afc660 142afc6e0 142afc750 142afc900 142afc970 142afcba0 142afcc70 142afcf50 142afcf60 142afcfd0 142afd0a0 142afd330 142afd6a0 142afd770 142afd780 142afdac0 142afdb90 142afe080 142afe2f0 142afe580 142afe5f0 142afe780 142afe850 142afe8b0 142afe920 142afe980 142afeb20 142aff0a0 142aff130 142aff500 142affa70 142affc20 142affc80 142affdb0 142afff40 142b00010 142b00070 142b000d0 142b00130 142b00190 142b001f0 142b00250 142b00690 142b01000 142b01070 142b01200 142b013b0 142b01420 142b014e0 142b01690 142b01760 142b01830 142b01950 142b01a90 142b01b00 142b01b60 142b01ea0 142b01fd0 142b022b0 142b03ab0 142b057d0 142b05830 142b05d40 142b05e10 142b06120 142b06150 142b062f0 142b06490 142b06500 142b06560 142b06620 142b06750 142b06ab0 142b06dc0 142b072a0 142b07370 142b073e0 142b077f0 142b07d10 142b07d90 142b07ed0 142b07f30 142b080d0 142b08130 142b084d0 142b08540 142b08d30 142b08d90 142b09000 142b09060 142b09470 142b094d0 142b09bc0 142b09d40 142b09db0 142b0a0c0 142b0a210 142b0a650 142b0ab20 142b0ab80 142b0d210 142b0d270 142b0d340 142b0d3a0 142b0daa0 142b0db70 142b0dd00 142b0dd70 142b0e140 142b0e2d0 142b0e470 142b0e4e0 142b0e5c0 142b0e6f0 142b0e750 142b0e7b0 142b0e810 142b0e880 142b0ea80 142b0eae0 142b0eb50 142b0f5c0 142b0f9d0 142b0fa40 142b0fbe0 142b10500 142b10760 142b113d0 142b11570 142b118c0 142b12f80 142b12ff0 142b13150 142b131b0 142b13350 142b133d0 142b13be0 142b13eb0 142b142c0

Their classes: BSDecomposeVectorModifier, BSDistTriggerModifier, BSIStateManagerModifier, BSIStateManagerModifierBSIStateManagerStateListener, BSIStateManagerModifierBSiStateData, BSLimbIKModifier, BSiStateTaggingStateListener, hclAction, hclShadowBufferDefinition, hclSkinOperator, hclSkinOperatorBoneInfluence, hclTransitionConstraintSet, hclTransitionConstraintSetPerParticle, hclUpdateAllVertexFramesOperator, hkAabb16, hkClass, hkClassEnum, hkClassEnumItem, hkClassMember, hkCustomAttributes, hkCustomAttributesAttribute, hkDescriptionAttribute, hkFloat16, hkFloat16Transform, hkFreeListArrayhknpMaterialhknpMaterialId8hknpMaterialFreeListArrayOperations, hkFreeListArrayhknpMotionPropertieshknpMotionPropertiesId8hknpMotionPropertiesFreeListArrayOperations, hkGeometry, hkGeometryTriangle, hkIntRealPair, hkLocalFrameGroup, hkMemoryMeshMaterial, hkMemoryMeshTexture, hkMemoryMeshVertexBuffer, hkMemoryResourceHandle, hkMemoryResourceHandleExternalLink, hkMeshBoneIndexMapping, hkMeshMaterial, hkMeshShape, hkMeshTexture, hkMeshTextureRawBufferDescriptor, hkMeshVertexBuffer, hkMotionState, hkMultipleVertexBuffer, hkMultipleVertexBufferElementInfo, hkMultipleVertexBufferLockedElement, hkMultipleVertexBufferVertexBufferInfo, hkPackfileHeader, hkPackfileSectionHeader, hkPostFinishAttribute, hkRangeInt32Attribute, hkRangeRealAttribute, hkResourceHandle, hkSetIntFloatPair, hkSetUint32, hkSetUint64, hkSethkIntRealPairhkContainerHeapAllocatorhkMapOperationshkIntRealPair, hkSetunsignedinthkContainerHeapAllocatorhkMapOperationsunsignedint, hkSetunsignedlonglonghkContainerHeapAllocatorhkMapOperationsunsignedlonglong, hkSkinBinding, hkStringObject, hkUiAttribute, hkVertexFormat, hkVertexFormatElement, hkaBoneAttachment, hkaDirectionalReferenceFrame, hkaMeshBinding, hkaMeshBindingMapping, hkaParameterizedAnimationReferenceFrame, hkaParameterizedReferenceFrame, hkbBlendingTransitionEffectInternalState, hkbBoolVariableSequencedData, hkbBoolVariableSequencedDataSample, hkbCharacter, hkbCharacterControllerModifierControlData, hkbCharacterSetup, hkbClipGeneratorEcho, hkbCustomIdSelector, hkbDampingModifierInternalState, hkbDelayedModifier, hkbEventDrivenModifierInternalState, hkbEventSequencedData, hkbEventSequencedDataSequencedEvent, hkbFootIkModifier, hkbFootIkModifierInternalLegData, hkbFootIkModifierLeg, hkbGeneratorOutputListener, hkbGeneratorSyncInfo, hkbGeneratorSyncInfoActiveInterval, hkbGeneratorSyncInfoSyncPoint, hkbGeneratorTransitionEffectInternalState, hkbGetUpModifierInternalState, hkbGetWorldFromModelModifier, hkbHandIkModifier, hkbHandIkModifierHand, hkbHandle, hkbIntVariableSequencedData, hkbIntVariableSequencedDataSample, hkbJigglerModifierInternalState, hkbLayerGeneratorInternalState, hkbLayerGeneratorLayerInternalState, hkbManualSelectorGeneratorInternalState, hkbManualSelectorTransitionEffect, hkbMoveBoneAttachmentModifier, hkbNodeInternalStateInfo, hkbProceduralBlenderGenerator, hkbRealVariableSequencedData, hkbRealVariableSequencedDataSample, hkbReferencedGeneratorSyncInfo, hkbRotateCharacterModifier, hkbSenseHandleModifierRange, hkbSequence, hkbSequenceStringData, hkbSequencedData, hkbStateChooser, hkbStateChooserWrapper, hkbStateListener, hkbStateMachineActiveTransitionInfo, hkbStateMachineTransitionInfoReference, hkbTimerModifierInternalState, hkcdAdf, hkcdDynamicAabbTree, hkcdDynamicTreeCodecInt16, hkcdDynamicTreeCodecInt16IntAabb, hkcdDynamicTreeCodecRawUint, hkcdDynamicTreeCodecRawUlong, hkcdDynamicTreeCodecRawunsignedint, hkcdDynamicTreeCodecRawunsignedlong, hkcdDynamicTreeDefaultDynamicStoragehkcdDynamicTreeCodecInt16, hkcdDynamicTreeDefaultDynamicStoragehkcdDynamicTreeCodecRawUint, hkcdDynamicTreeDefaultDynamicStoragehkcdDynamicTreeCodecRawUlong, hkcdDynamicTreeDefaultTree48Storage, hkcdDynamicTreeDefaultTreeInt16Storage, hkcdDynamicTreeDefaultTreePtrStorage, hkcdDynamicTreeDynamicStorage0hkcdDynamicTreeAnisotropicMetrichkcdDynamicTreeCodecInt16, hkcdDynamicTreeDynamicStorage0hkcdDynamicTreeAnisotropicMetrichkcdDynamicTreeCodecRawUint, hkcdDynamicTreeDynamicStorage0hkcdDynamicTreeAnisotropicMetrichkcdDynamicTreeCodecRawUlong, hkcdDynamicTreeDynamicStorage32, hkcdDynamicTreeDynamicStorageInt16, hkcdDynamicTreeDynamicStoragePtr, hkcdDynamicTreeTreehkcdDynamicTreeDynamicStorage32, hkcdDynamicTreeTreehkcdDynamicTreeDynamicStorageInt16, hkcdDynamicTreeTreehkcdDynamicTreeDynamicStoragePtr, hkcdPlanarCsgOperand, hkcdPlanarCsgOperandGeomSource, hkcdPlanarEntity, hkcdPlanarGeometry, hkcdPlanarGeometryPlanesCollection, hkcdPlanarGeometryPolygonCollection, hkcdPlanarGeometryPrimitivesCollection28, hkcdPlanarGeometryPrimitivesPlane, hkcdPlanarSolid, hkcdPlanarSolidNode, hkcdPlanarSolidNodeStorage, hknpBodyQuality, hknpBodyQualityLibrary, hknpBroadPhaseConfig, hknpCharacterProxyCinfo, hknpCharacterRigidBodyCinfo, hknpCollisionFilter, hknpDefaultExternMeshShapeGeometry, hknpDummyShape, hknpExternMeshShapeGeometry, hknpHeightFieldShape, hknpMaterialLibrary, hknpMinMaxQuadTree, hknpMinMaxQuadTreeMinMaxLevel, hknpMotionPropertiesLibrary, hknpRagdollKeyFrameHierarchyUtilityControlData, hknpRefWorldCinfo, hknpShapeTagCodec, hknpSurfaceVelocity, hknpVehicleAerodynamics, hknpVehicleBrake, hknpVehicleDriverInput, hknpVehicleDriverInputStatus, hknpVehicleSteering, hknpVehicleSuspension, hknpVehicleSuspensionSuspensionWheelParameters, hknpWorldCinfo, hkpBridgeAtoms, hkpBridgeConstraintAtom, hkpCallbackConstraintMotor, hkpCogWheelConstraintAtom, hkpCogWheelConstraintData, hkpCogWheelConstraintDataAtoms, hkpDeformableAngConstraintAtom, hkpDeformableFixedConstraintData, hkpDeformableFixedConstraintDataAtoms, hkpDeformableLinConstraintAtom, hkpHingeLimitsData, hkpHingeLimitsDataAtoms, hkpParametricCurve, hkpPointToPlaneConstraintData, hkpPointToPlaneConstraintDataAtoms, hkpPulleyConstraintAtom, hkpPulleyConstraintData, hkpPulleyConstraintDataAtoms, hkpRotationalConstraintData, hkpRotationalConstraintDataAtoms, hkpSetLocalRotationsConstraintAtom, hkpSpringDamperConstraintMotor, hkpVehicleFrictionDescription, hkpVehicleFrictionDescriptionAxisDescription, hkpVehicleFrictionStatus, hkpVehicleFrictionStatusAxisStatus, hkxAttribute, hkxAttributeGroup, hkxAttributeHolder, hkxIndexBuffer, hkxMaterial, hkxMaterialProperty, hkxMaterialTextureStage, hkxMesh, hkxMeshSection, hkxMeshUserChannelInfo, hkxVertexAnimation, hkxVertexAnimationUsageMap, hkxVertexBuffer, hkxVertexBufferVertexData, hkxVertexDescription, hkxVertexDescriptionElementDecl
