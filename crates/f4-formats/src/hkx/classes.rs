//! The classes of Havok that files of the game use, with everything that they extend or contain.
//!
//! This is how the game describes them to itself, for its own reader. Names are Havok's, as later code has to find
//! members by them. The test `classes_are_as_the_game_describes_them` compares the whole list with the game.

#![expect(non_upper_case_globals, reason = "they have the names of Havok's classes")]

use super::class::{Class, Kind::*, Member};

/// Each class has its name, what it extends, its size and its signature. Each member has its place, name and kind.
macro_rules! classes {
    ($($class:ident $(: $parent:ident)? = $size:literal, $signature:literal {
        $($offset:literal $member:literal: $kind:expr,)*
    })*) => {
        $(static $class: Class = Class {
            name: stringify!($class),
            parent: classes!(@parent $($parent)?),
            size: $size,
            signature: $signature,
            members: &[$(Member { name: $member, offset: $offset, kind: $kind },)*],
        };)*

        /// Every class, by name.
        pub(super) static ALL: &[&Class] = &[$(&$class,)*];
    };
    (@parent) => { None };
    (@parent $parent:ident) => { Some(&$parent) };
}

classes! {
    BGSGamebryoSequenceGenerator: hkbGenerator = 184, 0x4e70_8fb6 {
        136 "pSequence": Text,
        144 "eBlendModeFunction": I8,
        148 "fPercent": Real,
        152 "eUseTimePercentage": I8,
        156 "fTimePercent": Real,
        160 "events": UnsavedArray,
        176 "fTime": Unsaved(4),
        180 "bDelayedActivate": Unsaved(1),
        181 "bLooping": Unsaved(1),
    }
    BSAssignVariablesModifier: hkbModifier = 280, 0x64a6_ca08 {
        88 "floatVariable1": Real,
        92 "floatValue1": Real,
        96 "floatVariable2": Real,
        100 "floatValue2": Real,
        104 "floatVariable3": Real,
        108 "floatValue3": Real,
        112 "floatVariable4": Real,
        116 "floatValue4": Real,
        120 "floatVariable5": Real,
        124 "floatValue5": Real,
        128 "floatVariable6": Real,
        132 "floatValue6": Real,
        136 "floatVariable7": Real,
        140 "floatValue7": Real,
        144 "floatVariable8": Real,
        148 "floatValue8": Real,
        152 "floatVariable9": Real,
        156 "floatValue9": Real,
        160 "floatVariable10": Real,
        164 "floatValue10": Real,
        168 "floatVariable11": Real,
        172 "floatValue11": Real,
        176 "floatVariable12": Real,
        180 "floatValue12": Real,
        184 "floatVariable13": Real,
        188 "floatValue13": Real,
        192 "floatVariable14": Real,
        196 "floatValue14": Real,
        200 "floatVariable15": Real,
        204 "floatValue15": Real,
        208 "floatVariable16": Real,
        212 "floatValue16": Real,
        216 "floatVariable17": Real,
        220 "floatValue17": Real,
        224 "floatVariable18": Real,
        228 "floatValue18": Real,
        232 "floatVariable19": Real,
        236 "floatValue19": Real,
        240 "floatVariable20": Real,
        244 "floatValue20": Real,
        248 "intVariable1": I32,
        252 "intValue1": I32,
        256 "intVariable2": I32,
        260 "intValue2": I32,
        264 "intVariable3": I32,
        268 "intValue3": I32,
        272 "intVariable4": I32,
        276 "intValue4": I32,
    }
    BSBehaviorGraphSwapGenerator: hkbGenerator = 160, 0xe763_3191 {
        144 "pDefaultGenerator": Link("hkbGenerator"),
    }
    BSBoneSwitchGenerator: hkbGenerator = 176, 0x450f_c55e {
        144 "pDefaultGenerator": Link("hkbGenerator"),
        152 "ChildrenA": Array(&Link("BSBoneSwitchGeneratorBoneData")),
    }
    BSBoneSwitchGeneratorBoneData: hkbBindable = 64, 0x0977_b904 {
        48 "pGenerator": Link("hkbGenerator"),
        56 "spBoneWeight": Link("hkbBoneWeightArray"),
    }
    BSCyclicBlendTransitionGenerator: hkbGenerator = 288, 0x8640_1931 {
        144 "pBlenderGenerator": Link("hkbGenerator"),
        152 "EventToFreezeBlendValue": Struct(&hkbEventProperty),
        168 "EventToCrossBlend": Struct(&hkbEventProperty),
        184 "TransitionOutEvent": Struct(&hkbEventProperty),
        200 "TransitionInEvent": Struct(&hkbEventProperty),
        216 "fBlendParameter": Real,
        220 "fTransitionDuration": Real,
        224 "eBlendCurve": I8,
        232 "pTransitionBlenderGeneratorsA": UnsavedArray,
        248 "sortedChildren": UnsavedArray,
        264 "pTempOutput": Unsaved(8),
        272 "currentMode": Unsaved(1),
    }
    BSDirectAtCapturePoseModifier: hkbModifier = 96, 0x10a3_e22b {
        88 "capturePoseEventId": I32,
        92 "capturePoseOnActivate": Bool,
        93 "capturePose": Unsaved(1),
    }
    BSDirectAtModifier: hkbModifier = 432, 0xcda5_6038 {
        88 "directAtOn": Bool,
        89 "target": I8,
        90 "context": I8,
        92 "sourceBoneIndex": I16,
        94 "offsetsCharacterRelative": Bool,
        96 "startBoneIndex": I16,
        98 "endBoneIndex": I16,
        100 "limitHeadingDegreesCCW": Real,
        104 "limitHeadingDegreesCW": Real,
        108 "limitPitchDegreesUp": Real,
        112 "limitPitchDegreesDown": Real,
        116 "onGain": Real,
        120 "offGain": Real,
        124 "onLeadIn": Real,
        128 "offLeadIn": Real,
        132 "initialHeadingOffset": Real,
        136 "initialPitchOffset": Real,
        140 "initialGain": Real,
        144 "allowSourceBonePoseCapture": Bool,
        148 "sourceBonePoseCaptureBlendGain": Real,
        152 "useCurrentSourceBonePoseEventId": I32,
        156 "counteractSourceBoneWorldSpaceDelta": Bool,
        160 "snapToTargetEventId": I32,
        164 "directAtCameraX": Real,
        168 "directAtCameraY": Real,
        172 "directAtCameraZ": Real,
        176 "drawDebugInfo": Bool,
        177 "active": Bool,
        180 "currentHeadingOffset": Real,
        184 "currentPitchOffset": Real,
        188 "currentGain": Real,
        192 "firstModify": Unsaved(1),
        196 "headingOffset": Unsaved(4),
        200 "pitchOffset": Unsaved(4),
        204 "buseSourceBonePoseCapture": Unsaved(1),
        208 "sourceBonePoseGain": Unsaved(4),
        224 "sourceBonePoseCapture": Unsaved(48),
        272 "sourceBonePose": Unsaved(48),
        320 "sourceBoneDirWS": Unsaved(16),
        336 "snapToTarget": Unsaved(1),
        340 "timeStep": Unsaved(4),
        344 "directAtTarget": Unsaved(1),
        352 "targetLocation": Unsaved(16),
        368 "worldTransform": Unsaved(48),
        416 "boneChainIndices": UnsavedArray,
    }
    BSEventEveryNEventsModifier: hkbModifier = 136, 0x0320_ef75 {
        88 "eventToCheckFor": Struct(&hkbEventProperty),
        104 "eventToSend": Struct(&hkbEventProperty),
        120 "numberOfEventsBeforeSend": I8,
        121 "minimumNumberOfEventsBeforeSend": I8,
        122 "randomizeNumberOfEvents": Bool,
        124 "numberOfEventsSeen": Unsaved(4),
        128 "calculatedNumberOfEventsBeforeSend": Unsaved(1),
    }
    BSEventOnDeactivateModifier: hkbModifier = 104, 0xc6b8_2462 {
        88 "event": Struct(&hkbEventProperty),
    }
    BSEventOnFalseToTrueModifier: hkbModifier = 168, 0x921a_d1a5 {
        88 "bEnableEvent1": Bool,
        89 "bVariableToTest1": Bool,
        96 "EventToSend1": Struct(&hkbEventProperty),
        112 "bEnableEvent2": Bool,
        113 "bVariableToTest2": Bool,
        120 "EventToSend2": Struct(&hkbEventProperty),
        136 "bEnableEvent3": Bool,
        137 "bVariableToTest3": Bool,
        144 "EventToSend3": Struct(&hkbEventProperty),
        160 "bSlot1ActivatedLastFrame": Unsaved(1),
        161 "bSlot2ActivatedLastFrame": Unsaved(1),
        162 "bSlot3ActivatedLastFrame": Unsaved(1),
    }
    BSGetTimeStepModifier: hkbModifier = 96, 0x5634_1150 {
        88 "timeStep": Real,
    }
    BSInterpValueModifier: hkbModifier = 112, 0x4c10_e936 {
        88 "source": Real,
        92 "target": Real,
        96 "result": Real,
        100 "gain": Real,
        104 "timeStep": Unsaved(4),
    }
    BSIsActiveModifier: hkbModifier = 104, 0x5bf1_f5cf {
        88 "bIsActive0": Bool,
        89 "bInvertActive0": Bool,
        90 "bIsActive1": Bool,
        91 "bInvertActive1": Bool,
        92 "bIsActive2": Bool,
        93 "bInvertActive2": Bool,
        94 "bIsActive3": Bool,
        95 "bInvertActive3": Bool,
        96 "bIsActive4": Bool,
        97 "bInvertActive4": Bool,
    }
    BSLimbCycleModifier: hkbModifier = 168, 0x3413_bac0 {
        88 "limbBoneIndexA": Link("hkbBoneIndexArray"),
        96 "EventCycleLeft": Struct(&hkbEventProperty),
        112 "EventCycleRight": Struct(&hkbEventProperty),
        128 "EventCycleReset": Struct(&hkbEventProperty),
        144 "boneChainIndexA": UnsavedArray,
        160 "iFrontIndex": Unsaved(2),
    }
    BSLookAtCapturePoseModifier: hkbModifier = 96, 0x10a3_e22b {
        88 "capturePoseEventId": I32,
        92 "capturePoseOnActivate": Bool,
        93 "capturePose": Unsaved(1),
    }
    BSLookAtModifier: hkbModifier = 816, 0x5901_a37d {
        88 "additive": Bool,
        89 "clampAdditive": Bool,
        90 "target": I8,
        91 "HeadTrackingOn1": Bool,
        92 "HeadTrackingOn2": Bool,
        93 "characterType": I8,
        96 "rootBone": Struct(&BSLookAtModifierBoneData),
        624 "bones": Array(&Struct(&BSLookAtModifierBoneData)),
        640 "eyeBones": Array(&Struct(&BSLookAtModifierBoneData)),
        656 "useIndividualLimitAngles": Bool,
        660 "limitAngleThresholdDegrees": Real,
        664 "continueLookOutsideOfLimit": Bool,
        668 "onGain": Real,
        672 "offGain": Real,
        676 "onLeadIn": Real,
        680 "offLeadIn": Real,
        684 "useBoneGains": Bool,
        688 "refPoseBlendGain": Real,
        692 "restoreDefaultRefPosEventId": I32,
        704 "targetLocation": Vector,
        720 "targetOutsideLimits": Bool,
        728 "targetOutOfLimitEvent": Struct(&hkbEventProperty),
        744 "snapToTargetEventId": I32,
        748 "lookActive": Bool,
        749 "modificationActive": Bool,
        752 "lookAtCameraX": Real,
        756 "lookAtCameraY": Real,
        760 "lookAtCameraZ": Real,
        764 "drawDebugInfo": Bool,
        765 "prevLookAtTarget": Unsaved(1),
        766 "targetOutsideLimitsPrev": Unsaved(1),
        767 "buseCustomRefPose": Unsaved(1),
        768 "refPoseGain": Unsaved(4),
        772 "snapToTarget": Unsaved(1),
        776 "timeStep": Unsaved(4),
        780 "curLookAtTarget": Unsaved(1),
        784 "curTargetLocation": Unsaved(16),
        800 "ballBonesValid": Unsaved(1),
    }
    BSLookAtModifierBoneData = 528, 0xf3b4_d9be {
        0 "index": I16,
        16 "fwdAxisLS": Vector,
        32 "upAxisLS": Vector,
        48 "specifyAxesByColor": Bool,
        49 "forwardAxisColor": I8,
        50 "upAxisColor": I8,
        52 "limitAngleDegrees": Real,
        56 "limitAngleDegreesLeft": Real,
        60 "limitAngleDegreesRight": Real,
        64 "limitAngleDegreesUp": Real,
        68 "limitAngleDegreesDown": Real,
        72 "onGain": Real,
        76 "offGain": Real,
        80 "onLeadIn": Real,
        84 "offLeadIn": Real,
        88 "rotateAboutAxes": Bool,
        89 "enabled": Bool,
        90 "drawDebugInfo": Bool,
        96 "axisFwdLS": Unsaved(16),
        112 "axisUpLS": Unsaved(16),
        128 "axisSideLS": Unsaved(16),
        144 "currentFwdAxisLS": Unsaved(16),
        160 "currentRotMS": Unsaved(16),
        176 "currentGain": Unsaved(4),
        192 "defaultRefTransformMS": Unsaved(48),
        240 "defaultRefTransformLS": Unsaved(48),
        288 "defaultOffsetFwd": Unsaved(4),
        292 "defaultOffsetVert": Unsaved(4),
        304 "customRefTransformMS": Unsaved(48),
        352 "customRefTransformLS": Unsaved(48),
        400 "customOffsetFwd": Unsaved(4),
        404 "customOffsetVert": Unsaved(4),
        416 "currentRefTransformMS": Unsaved(48),
        464 "currentRefTransformLS": Unsaved(48),
        512 "currentOffsetFwd": Unsaved(4),
        516 "currentOffsetVert": Unsaved(4),
    }
    BSModifyOnceModifier: hkbModifier = 128, 0x14f0_75d2 {
        96 "pOnActivateModifier": Link("hkbModifier"),
        112 "pOnDeactivateModifier": Link("hkbModifier"),
    }
    BSOffsetAnimationGenerator: hkbGenerator = 240, 0x1fc8_41a6 {
        144 "pDefaultGenerator": Link("hkbGenerator"),
        160 "pOffsetClipGenerator": Link("hkbGenerator"),
        168 "fOffsetVariable": Real,
        172 "fOffsetRangeStart": Real,
        176 "fOffsetRangeEnd": Real,
        184 "BoneOffsetA": UnsavedArray,
        200 "BoneIndexA": UnsavedArray,
        216 "fCurrentPercentage": Unsaved(4),
        220 "iCurrentFrame": Unsaved(4),
        224 "bZeroOffset": Unsaved(1),
        225 "bOffsetValid": Unsaved(1),
    }
    BSPassByTargetTriggerModifier: hkbModifier = 176, 0xe496_02af {
        96 "targetPosition": Vector,
        112 "radius": Real,
        128 "movementDirection": Vector,
        144 "triggerEvent": Struct(&hkbEventProperty),
        160 "targetPassed": Unsaved(1),
    }
    BSRagdollContactListenerModifier: hkbModifier = 120, 0x7e6d_66c9 {
        88 "contactEvent": Struct(&hkbEventProperty),
        104 "bones": Link("hkbBoneIndexArray"),
        112 "throwEvent": Unsaved(1),
    }
    BSRandomAlarmModifier: hkbModifier = 120, 0x550f_ec31 {
        88 "alarmTimeSecondsMin": Real,
        92 "alarmTimeSecondsMax": Real,
        96 "alarmEvent": Struct(&hkbEventProperty),
        112 "resetAlarm": Bool,
        116 "secondsRemaining": Unsaved(4),
    }
    BSReverseSpineTwistModifier: hkbModifier = 256, 0xfc8a_deda {
        88 "isAdditive": Bool,
        90 "COMIndex": I16,
        92 "Bone0Index": I16,
        96 "Bone0Translate": Vector,
        112 "Bone0Rotate": Quaternion,
        128 "Bone1Index": I16,
        144 "Bone1Translate": Vector,
        160 "Bone1Rotate": Quaternion,
        176 "Bone2Index": I16,
        180 "RunSpeed": Real,
        184 "WalkSpeed": Real,
        188 "MaxZRotationRun": Real,
        192 "MaxZRotationWalk": Real,
        196 "MaxTurnDeltaRun": Real,
        200 "MaxTurnDeltaWalk": Real,
        204 "IN_Speed": Real,
        208 "SpringZ": Struct(&BSSpringState),
        232 "parentOfBone0ToCOMIndices": UnsavedArray,
    }
    BSRootTwistModifier: hkbModifier = 144, 0xcbc0_b864 {
        88 "rootTwistAngle": Real,
        92 "twistType": I8,
        96 "calculatedRotation": Unsaved(48),
    }
    BSSpeedSamplerModifier: hkbModifier = 104, 0x6b1a_bbe7 {
        88 "state": I32,
        92 "direction": Real,
        96 "goalSpeed": Real,
        100 "speedOut": Real,
    }
    BSSpringState = 20, 0xec2f_55f1 {
        0 "SpringConstant": Real,
        4 "IN_ValueToSmooth": Real,
        8 "Current": Unsaved(4),
        12 "Equilibrium": Unsaved(4),
        16 "Velocity": Unsaved(4),
    }
    BSTimerModifier: hkbModifier = 120, 0x9266_ffac {
        88 "alarmTimeSeconds": Real,
        96 "alarmEvent": Struct(&hkbEventProperty),
        112 "resetAlarm": Bool,
        116 "secondsElapsed": Unsaved(4),
    }
    BSTweenerModifier: hkbModifier = 208, 0xfe0a_9cb4 {
        88 "tweenPosition": Bool,
        89 "tweenRotation": Bool,
        90 "useTweenDuration": Bool,
        92 "tweenDuration": Real,
        96 "targetPosition": Vector,
        112 "targetRotation": Quaternion,
        128 "duration": Unsaved(4),
        144 "startTransform": Unsaved(48),
        192 "time": Unsaved(4),
    }
    BSiStateTaggingGenerator: hkbGenerator = 160, 0xc932_a82a {
        144 "pDefaultGenerator": Link("hkbGenerator"),
        152 "iStateToSetAs": I32,
        156 "iPriority": I32,
    }
    DynamicAnimationTaggingGenerator: hkbGenerator = 160, 0xe763_3191 {
        144 "pDefaultGenerator": Link("hkbGenerator"),
    }
    hclBendLinkConstraintSet: hclConstraintSet = 48, 0x2682_4757 {
        32 "links": Array(&Struct(&hclBendLinkConstraintSetLink)),
    }
    hclBendLinkConstraintSetLink = 20, 0x30c2_4e3d {
        0 "particleA": U16,
        2 "particleB": U16,
        4 "bendMinLength": Real,
        8 "stretchMaxLength": Real,
        12 "bendStiffness": Real,
        16 "stretchStiffness": Real,
    }
    hclBendStiffnessConstraintSet: hclConstraintSet = 56, 0x1131_5f09 {
        32 "links": Array(&Struct(&hclBendStiffnessConstraintSetLink)),
        48 "useRestPoseConfig": Bool,
    }
    hclBendStiffnessConstraintSetLink = 32, 0x8b8a_5e6f {
        0 "weightA": Real,
        4 "weightB": Real,
        8 "weightC": Real,
        12 "weightD": Real,
        16 "bendStiffness": Real,
        20 "restCurvature": Real,
        24 "particleA": U16,
        26 "particleB": U16,
        28 "particleC": U16,
        30 "particleD": U16,
    }
    hclBonePlanesConstraintSet: hclConstraintSet = 56, 0x5ac4_c7c9 {
        32 "bonePlanes": Array(&Struct(&hclBonePlanesConstraintSetBonePlane)),
        48 "transformSetIndex": U32,
    }
    hclBonePlanesConstraintSetBonePlane = 32, 0x5601_f817 {
        0 "planeEquationBone": Vector,
        16 "particleIndex": U16,
        18 "transformIndex": U16,
        20 "stiffness": Real,
    }
    hclBufferDefinition: hkReferencedObject = 72, 0x7f4a_5bfc {
        16 "name": Text,
        24 "type": I32,
        28 "subType": I32,
        32 "numVertices": U32,
        36 "numTriangles": U32,
        40 "bufferLayout": Struct(&hclBufferLayout),
    }
    hclBufferLayout = 26, 0xd268_25a7 {
        0 "elementsLayout": Several(4, &Struct(&hclBufferLayoutBufferElement)),
        16 "slots": Several(4, &Struct(&hclBufferLayoutSlot)),
        24 "numSlots": U8,
        25 "triangleFormat": U8,
    }
    hclBufferLayoutBufferElement = 4, 0x3e0b_1ef4 {
        0 "vectorConversion": U8,
        1 "vectorSize": U8,
        2 "slotId": U8,
        3 "slotStart": U8,
    }
    hclBufferLayoutSlot = 2, 0xc485_fa70 {
        0 "flags": U8,
        1 "stride": U8,
    }
    hclBufferUsage = 5, 0xf020_67ba {
        0 "perComponentFlags": Several(4, &U8),
        4 "trianglesRead": Bool,
    }
    hclCapsuleShape: hclShape = 96, 0xdd03_f524 {
        32 "start": Vector,
        48 "end": Vector,
        64 "dir": Vector,
        80 "radius": Real,
        84 "capLenSqrdInv": Real,
    }
    hclClothContainer: hkReferencedObject = 48, 0x3512_912b {
        16 "collidables": Array(&Link("hclCollidable")),
        32 "clothDatas": Array(&Link("hclClothData")),
    }
    hclClothData: hkReferencedObject = 128, 0xf943_cea2 {
        16 "name": Text,
        24 "simClothDatas": Array(&Link("hclSimClothData")),
        40 "bufferDefinitions": Array(&Link("hclBufferDefinition")),
        56 "transformSetDefinitions": Array(&Link("hclTransformSetDefinition")),
        72 "operators": Array(&Link("hclOperator")),
        88 "clothStateDatas": Array(&Link("hclClothState")),
        104 "actions": Array(&Link("hclAction")),
        120 "targetPlatform": U32,
    }
    hclClothState: hkReferencedObject = 88, 0x7b02_cd1b {
        16 "name": Text,
        24 "operators": Array(&U32),
        40 "usedBuffers": Array(&Struct(&hclClothStateBufferAccess)),
        56 "usedTransformSets": Array(&Struct(&hclClothStateTransformSetAccess)),
        72 "usedSimCloths": Array(&U32),
    }
    hclClothStateBufferAccess = 16, 0x06a9_c903 {
        0 "bufferIndex": U32,
        4 "bufferUsage": Struct(&hclBufferUsage),
        12 "shadowBufferIndex": U32,
    }
    hclClothStateTransformSetAccess = 32, 0x02b6_cbad {
        0 "transformSetIndex": U32,
        8 "transformSetUsage": Struct(&hclTransformSetUsage),
    }
    hclCollidable: hkReferencedObject = 144, 0xf140_68be {
        16 "name": Text,
        32 "transform": Matrix4,
        96 "linearVelocity": Vector,
        112 "angularVelocity": Vector,
        128 "pinchDetectionEnabled": Bool,
        129 "pinchDetectionPriority": I8,
        132 "pinchDetectionRadius": Real,
        136 "shape": Link("hclShape"),
    }
    hclCompressibleLinkConstraintSet: hclConstraintSet = 48, 0x51e7_d475 {
        32 "links": Array(&Struct(&hclCompressibleLinkConstraintSetLink)),
    }
    hclCompressibleLinkConstraintSetLink = 16, 0x93ac_24d1 {
        0 "particleA": U16,
        2 "particleB": U16,
        4 "restLength": Real,
        8 "compressionLength": Real,
        12 "stiffness": Real,
    }
    hclConstraintSet: hkReferencedObject = 32, 0x2f15_c82b {
        16 "name": Text,
        24 "type": Unsaved(4),
    }
    hclCopyVerticesOperator: hclOperator = 56, 0xe6db_074c {
        32 "inputBufferIdx": U32,
        36 "outputBufferIdx": U32,
        40 "numberOfVertices": U32,
        44 "startVertexIn": U32,
        48 "startVertexOut": U32,
        52 "copyNormals": Bool,
    }
    hclGatherAllVerticesOperator: hclOperator = 64, 0xda73_7296 {
        32 "vertexInputFromVertexOutput": Array(&I16),
        48 "inputBufferIdx": U32,
        52 "outputBufferIdx": U32,
        56 "gatherNormals": Bool,
        57 "partialGather": Bool,
    }
    hclGatherSomeVerticesOperator: hclOperator = 64, 0x8559_7cf0 {
        32 "vertexPairs": Array(&Struct(&hclGatherSomeVerticesOperatorVertexPair)),
        48 "inputBufferIdx": U32,
        52 "outputBufferIdx": U32,
        56 "gatherNormals": Bool,
    }
    hclGatherSomeVerticesOperatorVertexPair = 4, 0x1c36_06cc {
        0 "indexInput": U16,
        2 "indexOutput": U16,
    }
    hclLocalRangeConstraintSet: hclConstraintSet = 64, 0x8256_7805 {
        32 "localConstraints": Array(&Struct(&hclLocalRangeConstraintSetLocalConstraint)),
        48 "referenceMeshBufferIdx": U32,
        52 "stiffness": Real,
        56 "shapeType": U32,
        60 "applyNormalComponent": Bool,
    }
    hclLocalRangeConstraintSetLocalConstraint = 16, 0x63ab_ec5e {
        0 "particleIndex": U16,
        2 "referenceVertex": U16,
        4 "maximumDistance": Real,
        8 "maxNormalDistance": Real,
        12 "minNormalDistance": Real,
    }
    hclMoveParticlesOperator: hclOperator = 56, 0xe65a_701c {
        32 "vertexParticlePairs": Array(&Struct(&hclMoveParticlesOperatorVertexParticlePair)),
        48 "simClothIndex": U32,
        52 "refBufferIdx": U32,
    }
    hclMoveParticlesOperatorVertexParticlePair = 4, 0xdeca_d447 {
        0 "vertexIndex": U16,
        2 "particleIndex": U16,
    }
    hclObjectSpaceDeformer = 88, 0x3428_13e1 {
        0 "fourBlendEntries": Array(&Struct(&hclObjectSpaceDeformerFourBlendEntryBlock)),
        16 "threeBlendEntries": Array(&Struct(&hclObjectSpaceDeformerThreeBlendEntryBlock)),
        32 "twoBlendEntries": Array(&Struct(&hclObjectSpaceDeformerTwoBlendEntryBlock)),
        48 "oneBlendEntries": Array(&Struct(&hclObjectSpaceDeformerOneBlendEntryBlock)),
        64 "controlBytes": Array(&U8),
        80 "startVertexIndex": U16,
        82 "endVertexIndex": U16,
        84 "batchSizeSpu": U16,
        86 "partialWrite": Bool,
    }
    hclObjectSpaceDeformerFourBlendEntryBlock = 224, 0xa0ff_f771 {
        0 "vertexIndices": Several(16, &U16),
        32 "boneIndices": Several(64, &U16),
        160 "boneWeights": Several(64, &U8),
    }
    hclObjectSpaceDeformerLocalBlockPN = 256, 0xf66f_11c2 {
        0 "localPosition": Several(64, &I16),
        128 "localNormal": Several(64, &I16),
    }
    hclObjectSpaceDeformerLocalBlockUnpackedPN = 512, 0xbbef_768c {
        0 "localPosition": Several(16, &Vector),
        256 "localNormal": Several(16, &Vector),
    }
    hclObjectSpaceDeformerOneBlendEntryBlock = 64, 0xc1c2_87ad {
        0 "vertexIndices": Several(16, &U16),
        32 "boneIndices": Several(16, &U16),
    }
    hclObjectSpaceDeformerThreeBlendEntryBlock = 176, 0x4c91_300b {
        0 "vertexIndices": Several(16, &U16),
        32 "boneIndices": Several(48, &U16),
        128 "boneWeights": Several(48, &U8),
    }
    hclObjectSpaceDeformerTwoBlendEntryBlock = 128, 0x6e5e_aa75 {
        0 "vertexIndices": Several(16, &U16),
        32 "boneIndices": Several(32, &U16),
        96 "boneWeights": Several(32, &U8),
    }
    hclObjectSpaceSkinOperator: hclOperator = 160, 0x2755_b686 {
        32 "boneFromSkinMeshTransforms": Array(&Matrix4),
        48 "transformSubset": Array(&U16),
        64 "outputBufferIndex": U32,
        68 "transformSetIndex": U32,
        72 "objectSpaceDeformer": Struct(&hclObjectSpaceDeformer),
    }
    hclObjectSpaceSkinPNOperator: hclObjectSpaceSkinOperator = 192, 0x8448_8b96 {
        160 "localPNs": Array(&Struct(&hclObjectSpaceDeformerLocalBlockPN)),
        176 "localUnpackedPNs": Array(&Struct(&hclObjectSpaceDeformerLocalBlockUnpackedPN)),
    }
    hclOperator: hkReferencedObject = 32, 0x558e_e36b {
        16 "name": Text,
        24 "type": Unsaved(4),
    }
    hclScratchBufferDefinition: hclBufferDefinition = 96, 0xa013_0a2c {
        72 "triangleIndices": Array(&U16),
        88 "storeNormals": Bool,
        89 "storeTangentsAndBiTangents": Bool,
    }
    hclShape: hkReferencedObject = 24, 0xb5af_9cb6 {
        16 "type": Unsaved(4),
    }
    hclSimClothData: hkReferencedObject = 384, 0xe610_5187 {
        16 "simulationInfo": Struct(&hclSimClothDataOverridableSimulationInfo),
        48 "name": Text,
        56 "particleDatas": Array(&Struct(&hclSimClothDataParticleData)),
        72 "fixedParticles": Array(&U16),
        88 "triangleIndices": Array(&U16),
        104 "triangleFlips": Array(&U8),
        120 "totalMass": Real,
        128 "collidableTransformMap": Struct(&hclSimClothDataCollidableTransformMap),
        168 "perInstanceCollidables": Array(&Link("hclCollidable")),
        184 "staticConstraintSets": Array(&Link("hclConstraintSet")),
        200 "antiPinchConstraintSets": Array(&Link("hclConstraintSet")),
        216 "simClothPoses": Array(&Link("hclSimClothPose")),
        232 "actions": Array(&Link("hclAction")),
        248 "staticCollisionMasks": Array(&U32),
        264 "perParticlePinchDetectionEnabledFlags": Array(&Bool),
        280 "collidablePinchingDatas": Array(&Struct(&hclSimClothDataCollidablePinchingData)),
        296 "minPinchedParticleIndex": U16,
        298 "maxPinchedParticleIndex": U16,
        300 "maxCollisionPairs": U32,
        304 "maxParticleRadius": Real,
        308 "landscapeCollisionData": Struct(&hclSimClothDataLandscapeCollisionData),
        328 "numLandscapeCollidableParticles": U32,
        332 "doNormals": Bool,
        336 "transferMotionData": Struct(&hclSimClothDataTransferMotionData),
    }
    hclSimClothDataCollidablePinchingData = 8, 0x4c1e_daa8 {
        0 "pinchDetectionEnabled": Bool,
        1 "pinchDetectionPriority": I8,
        4 "pinchDetectionRadius": Real,
    }
    hclSimClothDataCollidableTransformMap = 40, 0x8add_bbbb {
        0 "transformSetIndex": I32,
        8 "transformIndices": Array(&U32),
        24 "offsets": Array(&Matrix4),
    }
    hclSimClothDataLandscapeCollisionData = 20, 0x1d59_5840 {
        0 "landscapeRadius": Real,
        4 "enableStuckParticleDetection": Bool,
        8 "stuckParticlesStretchFactorSq": Real,
        12 "pinchDetectionEnabled": Bool,
        13 "pinchDetectionPriority": I8,
        16 "pinchDetectionRadius": Real,
    }
    hclSimClothDataOverridableSimulationInfo = 32, 0x383b_984f {
        0 "gravity": Vector,
        16 "globalDampingPerSecond": Real,
        20 "collisionTolerance": Real,
        24 "subSteps": U32,
        28 "pinchDetectionEnabled": Bool,
        29 "landscapeCollisionEnabled": Bool,
        30 "transferMotionEnabled": Bool,
    }
    hclSimClothDataParticleData = 16, 0x230c_8c28 {
        0 "mass": Real,
        4 "invMass": Real,
        8 "radius": Real,
        12 "friction": Real,
    }
    hclSimClothDataTransferMotionData = 48, 0x0d49_be55 {
        0 "transformSetIndex": U32,
        4 "transformIndex": U32,
        8 "transferTranslationMotion": Bool,
        12 "minTranslationSpeed": Real,
        16 "maxTranslationSpeed": Real,
        20 "minTranslationBlend": Real,
        24 "maxTranslationBlend": Real,
        28 "transferRotationMotion": Bool,
        32 "minRotationSpeed": Real,
        36 "maxRotationSpeed": Real,
        40 "minRotationBlend": Real,
        44 "maxRotationBlend": Real,
    }
    hclSimClothPose: hkReferencedObject = 40, 0x1b25_4ca1 {
        16 "name": Text,
        24 "positions": Array(&Vector),
    }
    hclSimpleMeshBoneDeformOperator: hclOperator = 72, 0x80d9_769f {
        32 "inputBufferIdx": U32,
        36 "outputTransformSetIdx": U32,
        40 "triangleBonePairs": Array(&Struct(&hclSimpleMeshBoneDeformOperatorTriangleBonePair)),
        56 "localBoneTransforms": Array(&Matrix4),
    }
    hclSimpleMeshBoneDeformOperatorTriangleBonePair = 4, 0xa6d8_c675 {
        0 "boneOffset": U16,
        2 "triangleOffset": U16,
    }
    hclSimulateOperator: hclOperator = 72, 0x75c7_2f0f {
        32 "simClothIndex": U32,
        36 "subSteps": U32,
        40 "numberOfSolveIterations": I32,
        48 "constraintExecution": Array(&I32),
        64 "adaptConstraintStiffness": Bool,
    }
    hclStandardLinkConstraintSet: hclConstraintSet = 48, 0x426b_3354 {
        32 "links": Array(&Struct(&hclStandardLinkConstraintSetLink)),
    }
    hclStandardLinkConstraintSetLink = 12, 0x7fe2_e88e {
        0 "particleA": U16,
        2 "particleB": U16,
        4 "restLength": Real,
        8 "stiffness": Real,
    }
    hclStretchLinkConstraintSet: hclConstraintSet = 48, 0x426b_3354 {
        32 "links": Array(&Struct(&hclStretchLinkConstraintSetLink)),
    }
    hclStretchLinkConstraintSetLink = 12, 0x7fe2_e88e {
        0 "particleA": U16,
        2 "particleB": U16,
        4 "restLength": Real,
        8 "stiffness": Real,
    }
    hclTaperedCapsuleShape: hclShape = 176, 0xdfa5_8f21 {
        32 "small": Vector,
        48 "big": Vector,
        64 "coneApex": Vector,
        80 "coneAxis": Vector,
        96 "lVec": Vector,
        112 "dVec": Vector,
        128 "tanThetaVecNeg": Vector,
        144 "smallRadius": Real,
        148 "bigRadius": Real,
        152 "l": Real,
        156 "d": Real,
        160 "cosTheta": Real,
        164 "sinTheta": Real,
        168 "tanTheta": Real,
        172 "tanThetaSqr": Real,
    }
    hclTransformSetDefinition: hkReferencedObject = 32, 0x18fd_4565 {
        16 "name": Text,
        24 "type": I32,
        28 "numTransforms": U32,
    }
    hclTransformSetUsage = 24, 0xbf80_9381 {
        0 "perComponentFlags": Several(2, &U8),
        8 "perComponentTransformTrackers": Array(&Struct(&hclTransformSetUsageTransformTracker)),
    }
    hclTransformSetUsageTransformTracker = 72, 0xd9c5_ea8b {
        0 "read": Struct(&hkBitField),
        24 "readBeforeWrite": Struct(&hkBitField),
        48 "written": Struct(&hkBitField),
    }
    hclVolumeConstraintMx: hclConstraintSet = 96, 0x0375_82f2 {
        32 "frameBatchDatas": Array(&Struct(&hclVolumeConstraintMxFrameBatchData)),
        48 "frameSingleDatas": Array(&Struct(&hclVolumeConstraintMxFrameSingleData)),
        64 "applyBatchDatas": Array(&Struct(&hclVolumeConstraintMxApplyBatchData)),
        80 "applySingleDatas": Array(&Struct(&hclVolumeConstraintMxApplySingleData)),
    }
    hclVolumeConstraintMxApplyBatchData = 352, 0x9828_66a8 {
        0 "frameVector": Several(16, &Vector),
        256 "particleIndex": Several(16, &U16),
        288 "stiffness": Several(16, &Real),
    }
    hclVolumeConstraintMxApplySingleData = 32, 0x2dd9_d0d9 {
        0 "frameVector": Vector,
        16 "particleIndex": U16,
        20 "stiffness": Real,
    }
    hclVolumeConstraintMxFrameBatchData = 352, 0xd5bf_326b {
        0 "frameVector": Several(16, &Vector),
        256 "particleIndex": Several(16, &U16),
        288 "weight": Several(16, &Real),
    }
    hclVolumeConstraintMxFrameSingleData = 32, 0xaaea_3337 {
        0 "frameVector": Vector,
        16 "particleIndex": U16,
        20 "weight": Real,
    }
    hkAabb = 32, 0x4a94_8b16 {
        0 "min": Vector,
        16 "max": Vector,
    }
    hkBaseObject = 8, 0xe070_8a00 {}
    hkBitField: hkBitFieldBasehkBitFieldStoragehkArrayunsignedinthkContainerHeapAllocator = 24, 0xe5db_bb9c {}
    hkBitFieldBasehkBitFieldStoragehkArrayunsignedinthkContainerHeapAllocator = 24, 0x7538_539b {
        0 "storage": Struct(&hkBitFieldStoragehkArrayunsignedinthkContainerHeapAllocator),
    }
    hkBitFieldStoragehkArrayunsignedinthkContainerHeapAllocator = 24, 0xda41_bd9b {
        0 "words": Array(&U32),
        16 "numBits": I32,
    }
    hkCompressedMassProperties = 32, 0x9ac5_cee1 {
        0 "centerOfMass": Several(4, &I16),
        8 "inertia": Several(4, &I16),
        16 "majorAxisSpace": Several(4, &I16),
        24 "mass": Real,
        28 "volume": Real,
    }
    hkFreeListArrayhknpShapeInstancehkHandleshort32767hknpShapeInstanceIdDiscriminant8hknpShapeInstance = 24, 0x99a1_f34c {
        0 "elements": Array(&Struct(&hknpShapeInstance)),
        16 "firstFree": I32,
    }
    hkLocalFrame: hkReferencedObject = 16, 0xb5ef_a236 {}
    hkMemoryResourceContainer: hkResourceContainer = 64, 0x1de1_3a73 {
        16 "name": Text,
        24 "parent": Unsaved(8),
        32 "resourceHandles": Array(&Link("hkMemoryResourceHandle")),
        48 "children": Array(&Link("hkMemoryResourceContainer")),
    }
    hkRefCountedProperties = 16, 0x7c57_4867 {
        0 "entries": Array(&Struct(&hkRefCountedPropertiesEntry)),
    }
    hkRefCountedPropertiesEntry = 16, 0x28ef_93ed {
        0 "object": Link("hkReferencedObject"),
        8 "key": U16,
        10 "flags": U16,
    }
    hkReferencedObject: hkBaseObject = 16, 0xb70c_7949 {
        8 "memSizeAndRefCount": Unsaved(4),
    }
    hkResourceBase: hkReferencedObject = 16, 0x2344_afe9 {}
    hkResourceContainer: hkResourceBase = 16, 0xadc2_80df {}
    hkRootLevelContainer = 16, 0x2772_c11e {
        0 "namedVariants": Array(&Struct(&hkRootLevelContainerNamedVariant)),
    }
    hkRootLevelContainerNamedVariant = 24, 0xb103_a2cd {
        0 "name": Text,
        8 "className": Text,
        16 "variant": Link("hkReferencedObject"),
    }
    hkSimpleLocalFrame: hkLocalFrame = 128, 0x798a_df92 {
        16 "transform": Matrix4,
        80 "children": Array(&Link("hkLocalFrame")),
        96 "parentFrame": Link("hkLocalFrame"),
        104 "group": Link("hkLocalFrameGroup"),
        112 "name": Text,
    }
    hkUFloat8 = 1, 0x7c07_6f9a {
        0 "value": U8,
    }
    hkaAnimatedReferenceFrame: hkReferencedObject = 24, 0x985e_4297 {
        16 "frameType": Unsaved(1),
    }
    hkaAnimation: hkReferencedObject = 56, 0xb545_fe18 {
        16 "type": I32,
        20 "duration": Real,
        24 "numberOfTransformTracks": I32,
        28 "numberOfFloatTracks": I32,
        32 "extractedMotion": Link("hkaAnimatedReferenceFrame"),
        40 "annotationTracks": Array(&Struct(&hkaAnnotationTrack)),
    }
    hkaAnimationBinding: hkReferencedObject = 88, 0x0faf_9150 {
        16 "originalSkeletonName": Text,
        24 "animation": Link("hkaAnimation"),
        32 "transformTrackToBoneIndices": Array(&I16),
        48 "floatTrackToFloatSlotIndices": Array(&I16),
        64 "partitionIndices": Array(&I16),
        80 "blendHint": I8,
    }
    hkaAnimationContainer: hkReferencedObject = 96, 0x2685_9f4c {
        16 "skeletons": Array(&Link("hkaSkeleton")),
        32 "animations": Array(&Link("hkaAnimation")),
        48 "bindings": Array(&Link("hkaAnimationBinding")),
        64 "attachments": Array(&Link("hkaBoneAttachment")),
        80 "skins": Array(&Link("hkaMeshBinding")),
    }
    hkaAnnotationTrack = 24, 0xd411_4fdd {
        0 "trackName": Text,
        8 "annotations": Array(&Struct(&hkaAnnotationTrackAnnotation)),
    }
    hkaAnnotationTrackAnnotation = 16, 0x623b_f34f {
        0 "time": Real,
        8 "text": Text,
    }
    hkaBone = 16, 0x3591_2f8a {
        0 "name": Text,
        8 "lockTranslation": Bool,
    }
    hkaDefaultAnimatedReferenceFrame: hkaAnimatedReferenceFrame = 96, 0x60f8_e0b8 {
        32 "up": Vector,
        48 "forward": Vector,
        64 "duration": Real,
        72 "referenceFrameSamples": Array(&Vector),
    }
    hkaLosslessCompressedAnimation: hkaAnimation = 224, 0x278b_ffe8 {
        56 "dynamicTranslations": Array(&Real),
        72 "staticTranslations": Array(&Real),
        88 "translationTypeAndOffsets": Array(&U64),
        104 "dynamicRotations": Array(&Quaternion),
        120 "staticRotations": Array(&Quaternion),
        136 "rotationTypeAndOffsets": Array(&U16),
        152 "dynamicScales": Array(&Real),
        168 "staticScales": Array(&Real),
        184 "scaleTypeAndOffsets": Array(&U64),
        200 "floats": Array(&Real),
        216 "numFrames": I32,
    }
    hkaSkeleton: hkReferencedObject = 136, 0xfec1_cedb {
        16 "name": Text,
        24 "parentIndices": Array(&I16),
        40 "bones": Array(&Struct(&hkaBone)),
        56 "referencePose": Array(&Pose),
        72 "referenceFloats": Array(&Real),
        88 "floatSlots": Array(&Text),
        104 "localFrames": Array(&Struct(&hkaSkeletonLocalFrameOnBone)),
        120 "partitions": Array(&Struct(&hkaSkeletonPartition)),
    }
    hkaSkeletonLocalFrameOnBone = 16, 0xe915_1edc {
        0 "localFrame": Link("hkLocalFrame"),
        8 "boneIndex": I16,
    }
    hkaSkeletonMapper: hkReferencedObject = 192, 0xace9_849c {
        16 "mapping": Struct(&hkaSkeletonMapperData),
    }
    hkaSkeletonMapperData = 176, 0x3e0a_67fd {
        0 "skeletonA": Link("hkaSkeleton"),
        8 "skeletonB": Link("hkaSkeleton"),
        16 "partitionMap": Array(&I16),
        32 "simpleMappingPartitionRanges": Array(&Struct(&hkaSkeletonMapperDataPartitionMappingRange)),
        48 "chainMappingPartitionRanges": Array(&Struct(&hkaSkeletonMapperDataPartitionMappingRange)),
        64 "simpleMappings": Array(&Struct(&hkaSkeletonMapperDataSimpleMapping)),
        80 "chainMappings": Array(&Struct(&hkaSkeletonMapperDataChainMapping)),
        96 "unmappedBones": Array(&I16),
        112 "extractedMotionMapping": Pose,
        160 "keepUnmappedLocal": Bool,
        164 "mappingType": I32,
    }
    hkaSkeletonMapperDataChainMapping = 112, 0xa528_f7cf {
        0 "startBoneA": I16,
        2 "endBoneA": I16,
        4 "startBoneB": I16,
        6 "endBoneB": I16,
        16 "startAFromBTransform": Pose,
        64 "endAFromBTransform": Pose,
    }
    hkaSkeletonMapperDataPartitionMappingRange = 8, 0xfdf5_4e87 {
        0 "startMappingIndex": I32,
        4 "numMappings": I32,
    }
    hkaSkeletonMapperDataSimpleMapping = 64, 0x3405_deca {
        0 "boneA": I16,
        2 "boneB": I16,
        16 "aFromBTransform": Pose,
    }
    hkaSkeletonPartition = 16, 0x7c8e_6a55 {
        0 "name": Text,
        8 "startBoneIndex": I16,
        10 "numBones": I16,
    }
    hkaSplineCompressedAnimation: hkaAnimation = 176, 0x8c3b_5f7e {
        56 "numFrames": I32,
        60 "numBlocks": I32,
        64 "maxFramesPerBlock": I32,
        68 "maskAndQuantizationSize": I32,
        72 "blockDuration": Real,
        76 "blockInverseDuration": Real,
        80 "frameDuration": Real,
        88 "blockOffsets": Array(&U32),
        104 "floatBlockOffsets": Array(&U32),
        120 "transformOffsets": Array(&U32),
        136 "floatOffsets": Array(&U32),
        152 "data": Array(&U8),
        168 "endian": I32,
    }
    hkbAssetBundleStringData = 24, 0x4613_2bad {
        0 "bundleName": Text,
        8 "assetNames": Array(&Text),
    }
    hkbBehaviorGraph: hkbGenerator = 432, 0xfded_b83b {
        136 "variableMode": I8,
        144 "uniqueIdPool": UnsavedArray,
        160 "idToStateMachineTemplateMap": Unsaved(8),
        168 "mirroredExternalIdMap": UnsavedArray,
        184 "pseudoRandomGenerator": Unsaved(8),
        192 "rootGenerator": Link("hkbGenerator"),
        200 "data": Link("hkbBehaviorGraphData"),
        208 "template": Unsaved(8),
        216 "rootGeneratorClone": Unsaved(8),
        224 "activeNodes": Unsaved(8),
        232 "globalTransitionData": Unsaved(8),
        240 "eventIdMap": Unsaved(8),
        248 "attributeIdMap": Unsaved(8),
        256 "variableIdMap": Unsaved(8),
        264 "characterPropertyIdMap": Unsaved(8),
        272 "variableValueSet": Unsaved(8),
        280 "nodeTemplateToCloneMap": Unsaved(8),
        288 "stateListenerTemplateToCloneMap": Unsaved(8),
        296 "recentlyCreatedClones": UnsavedArray,
        312 "nodePartitionInfo": Unsaved(8),
        320 "numIntermediateOutputs": Unsaved(4),
        328 "intermediateOutputSizes": UnsavedArray,
        344 "jobs": UnsavedArray,
        360 "allPartitionMemory": UnsavedArray,
        376 "internalToRootVariableIdMap": UnsavedArray,
        392 "internalToCharacterCharacterPropertyIdMap": UnsavedArray,
        408 "internalToRootAttributeIdMap": UnsavedArray,
        424 "nextUniqueId": Unsaved(2),
        426 "isActive": Unsaved(1),
        427 "isLinked": Unsaved(1),
        428 "updateActiveNodes": Unsaved(1),
        429 "updateActiveNodesForEnable": Unsaved(1),
        430 "checkNodeValidity": Unsaved(1),
        431 "stateOrTransitionChanged": Unsaved(1),
    }
    hkbBehaviorGraphData: hkReferencedObject = 112, 0x907a_8222 {
        16 "attributeDefaults": Array(&Real),
        32 "variableInfos": Array(&Struct(&hkbVariableInfo)),
        48 "characterPropertyInfos": Array(&Struct(&hkbVariableInfo)),
        64 "eventInfos": Array(&Struct(&hkbEventInfo)),
        80 "variableBounds": Array(&Struct(&hkbVariableBounds)),
        96 "variableInitialValues": Link("hkbVariableValueSet"),
        104 "stringData": Link("hkbBehaviorGraphStringData"),
    }
    hkbBehaviorGraphStringData: hkReferencedObject = 80, 0x1bd2_7f38 {
        16 "eventNames": Array(&Text),
        32 "attributeNames": Array(&Text),
        48 "variableNames": Array(&Text),
        64 "characterPropertyNames": Array(&Text),
    }
    hkbBehaviorReferenceGenerator: hkbGenerator = 152, 0x154f_cfaa {
        136 "behaviorName": Text,
        144 "behavior": Unsaved(8),
    }
    hkbBindable: hkReferencedObject = 48, 0x654c_e763 {
        16 "variableBindingSet": Link("hkbVariableBindingSet"),
        24 "cachedBindables": UnsavedArray,
        40 "areBindablesCached": Unsaved(1),
        41 "hasEnableChanged": Unsaved(1),
    }
    hkbBlenderGenerator: hkbGenerator = 224, 0xce45_c088 {
        136 "referencePoseWeightThreshold": Real,
        140 "blendParameter": Real,
        144 "minCyclicBlendParameter": Real,
        148 "maxCyclicBlendParameter": Real,
        152 "indexOfSyncMasterChild": I16,
        154 "flags": I16,
        156 "subtractLastChild": Bool,
        160 "children": Array(&Link("hkbBlenderGeneratorChild")),
        176 "childrenInternalStates": UnsavedArray,
        192 "sortedChildren": UnsavedArray,
        208 "endIntervalWeight": Unsaved(4),
        212 "numActiveChildren": Unsaved(4),
        216 "beginIntervalIndex": Unsaved(2),
        218 "endIntervalIndex": Unsaved(2),
        220 "initSync": Unsaved(1),
        221 "doSubtractiveBlend": Unsaved(1),
    }
    hkbBlenderGeneratorChild: hkbBindable = 80, 0xb35b_bfd3 {
        48 "generator": Link("hkbGenerator"),
        56 "boneWeights": Link("hkbBoneWeightArray"),
        64 "weight": Real,
        68 "worldFromModelWeight": Real,
    }
    hkbBlendingTransitionEffect: hkbTransitionEffect = 320, 0x14e5_4c5c {
        168 "duration": Real,
        172 "toGeneratorStartTimeFraction": Real,
        176 "flags": U16,
        178 "endMode": I8,
        179 "blendCurve": I8,
        180 "alignmentBone": I16,
        192 "fromPos": Unsaved(16),
        208 "fromRot": Unsaved(16),
        224 "toPos": Unsaved(16),
        240 "toRot": Unsaved(16),
        256 "lastPos": Unsaved(16),
        272 "lastRot": Unsaved(16),
        288 "characterPoseAtBeginningOfTransition": UnsavedArray,
        304 "timeRemaining": Unsaved(4),
        308 "timeInTransition": Unsaved(4),
        312 "toGeneratorSelfTranstitionMode": Unsaved(1),
        313 "initializeCharacterPose": Unsaved(1),
        314 "alignThisFrame": Unsaved(1),
        315 "alignmentFinished": Unsaved(1),
    }
    hkbBoneIndexArray: hkbBindable = 64, 0x3d26_f425 {
        48 "boneIndices": Array(&I16),
    }
    hkbBoneWeightArray: hkbBindable = 64, 0x2c9b_5751 {
        48 "boneWeights": Array(&Real),
    }
    hkbCharacterControllerSetup = 40, 0xaf5f_7339 {
        0 "rigidBodySetup": Struct(&hkbRigidBodySetup),
        32 "controllerCinfo": Link("hkReferencedObject"),
    }
    hkbCharacterData: hkReferencedObject = 240, 0xfec4_6c1f {
        16 "characterControllerSetup": Struct(&hkbCharacterControllerSetup),
        64 "modelUpMS": Vector,
        80 "modelForwardMS": Vector,
        96 "modelRightMS": Vector,
        112 "characterPropertyInfos": Array(&Struct(&hkbVariableInfo)),
        128 "numBonesPerLod": Array(&I32),
        144 "characterPropertyValues": Link("hkbVariableValueSet"),
        152 "footIkDriverInfo": Link("hkbFootIkDriverInfo"),
        160 "handIkDriverInfo": Link("hkbHandIkDriverInfo"),
        168 "aiControlDriverInfo": Link("hkReferencedObject"),
        176 "stringData": Link("hkbCharacterStringData"),
        184 "mirroredSkeletonInfo": Link("hkbMirroredSkeletonInfo"),
        192 "boneAttachmentBoneIndices": Array(&I16),
        208 "boneAttachmentTransforms": Array(&Matrix4),
        224 "scale": Real,
        228 "numHands": Unsaved(2),
        230 "numFloatSlots": Unsaved(2),
    }
    hkbCharacterStringData: hkReferencedObject = 224, 0x0b9d_8a52 {
        16 "skinNames": Array(&Struct(&hkbCharacterStringDataFileNameMeshNamePair)),
        32 "boneAttachmentNames": Array(&Struct(&hkbCharacterStringDataFileNameMeshNamePair)),
        48 "animationBundleNameData": Array(&Struct(&hkbAssetBundleStringData)),
        64 "animationBundleFilenameData": Array(&Struct(&hkbAssetBundleStringData)),
        80 "characterPropertyNames": Array(&Text),
        96 "retargetingSkeletonMapperFilenames": Array(&Text),
        112 "lodNames": Array(&Text),
        128 "mirroredSyncPointSubstringsA": Array(&Text),
        144 "mirroredSyncPointSubstringsB": Array(&Text),
        160 "name": Text,
        168 "rigName": Text,
        176 "ragdollName": Text,
        184 "behaviorFilename": Text,
        192 "luaScriptOnCharacterActivated": Text,
        200 "luaScriptOnCharacterDeactivated": Text,
        208 "luaFiles": Array(&Text),
    }
    hkbCharacterStringDataFileNameMeshNamePair = 16, 0x026c_3a96 {
        0 "fileName": Text,
        8 "meshName": Text,
    }
    hkbClipGenerator: hkbGenerator = 352, 0x0d4c_c9f6 {
        136 "animationBundleName": Text,
        144 "animationName": Text,
        152 "triggers": Link("hkbClipTriggerArray"),
        160 "userPartitionMask": U32,
        164 "cropStartAmountLocalTime": Real,
        168 "cropEndAmountLocalTime": Real,
        172 "startTime": Real,
        176 "playbackSpeed": Real,
        180 "enforcedDuration": Real,
        184 "userControlledTimeFraction": Real,
        188 "animationBindingIndex": I16,
        190 "mode": I8,
        191 "flags": I8,
        192 "animDatas": UnsavedArray,
        208 "animationControl": Unsaved(8),
        216 "originalTriggers": Unsaved(8),
        224 "mapperData": Unsaved(8),
        232 "binding": Unsaved(8),
        240 "numAnimationTracks": Unsaved(4),
        256 "extractedMotion": Unsaved(48),
        304 "echos": UnsavedArray,
        320 "localTime": Unsaved(4),
        324 "time": Unsaved(4),
        328 "previousUserControlledTimeFraction": Unsaved(4),
        332 "bufferSize": Unsaved(4),
        336 "atEnd": Unsaved(1),
        337 "ignoreStartTime": Unsaved(1),
        338 "pingPongBackward": Unsaved(1),
    }
    hkbClipTrigger = 32, 0x7eb4_5cea {
        0 "localTime": Real,
        8 "event": Struct(&hkbEventProperty),
        24 "relativeToEndOfClip": Bool,
        25 "acyclic": Bool,
        26 "isAnnotation": Bool,
    }
    hkbClipTriggerArray: hkReferencedObject = 32, 0xf757_cd66 {
        16 "triggers": Array(&Struct(&hkbClipTrigger)),
    }
    hkbCondition: hkReferencedObject = 16, 0xb5ef_a236 {}
    hkbDampingModifier: hkbModifier = 192, 0x68a5_1d05 {
        88 "kP": Real,
        92 "kI": Real,
        96 "kD": Real,
        100 "enableScalarDamping": Bool,
        101 "enableVectorDamping": Bool,
        104 "rawValue": Real,
        108 "dampedValue": Real,
        112 "rawVector": Vector,
        128 "dampedVector": Vector,
        144 "vecErrorSum": Vector,
        160 "vecPreviousError": Vector,
        176 "errorSum": Real,
        180 "previousError": Real,
    }
    hkbEvaluateExpressionModifier: hkbModifier = 120, 0x4a3a_c449 {
        88 "expressions": Link("hkbExpressionDataArray"),
        96 "compiledExpressionSet": Unsaved(8),
        104 "internalExpressionsData": UnsavedArray,
    }
    hkbEvent: hkbEventBase = 24, 0x3e0f_d810 {
        16 "sender": Unsaved(8),
    }
    hkbEventBase = 16, 0x76bd_db31 {
        0 "id": I32,
        8 "payload": Link("hkbEventPayload"),
    }
    hkbEventDrivenModifier: hkbModifierWrapper = 112, 0x35ef_356b {
        96 "activateEventId": I32,
        100 "deactivateEventId": I32,
        104 "activeByDefault": Bool,
        105 "isActive": Unsaved(1),
    }
    hkbEventInfo = 4, 0x5874_eed4 {
        0 "flags": U32,
    }
    hkbEventPayload: hkReferencedObject = 16, 0xb5ef_a236 {}
    hkbEventProperty: hkbEventBase = 16, 0x0db3_8a15 {}
    hkbEventRangeData = 32, 0x6cb9_2c76 {
        0 "upperBound": Real,
        8 "event": Struct(&hkbEventProperty),
        24 "eventMode": I8,
    }
    hkbEventRangeDataArray: hkReferencedObject = 32, 0x8350_2c2d {
        16 "eventData": Array(&Struct(&hkbEventRangeData)),
    }
    hkbEventsFromRangeModifier: hkbModifier = 120, 0xc9ec_e705 {
        88 "inputValue": Real,
        92 "lowerBound": Real,
        96 "eventRanges": Link("hkbEventRangeDataArray"),
        104 "wasActiveInPreviousFrame": UnsavedArray,
    }
    hkbExpressionCondition: hkbCondition = 32, 0x78a6_9526 {
        16 "expression": Text,
        24 "compiledExpressionSet": Unsaved(8),
    }
    hkbExpressionData = 24, 0x6740_042a {
        0 "expression": Text,
        8 "assignmentVariableIndex": I32,
        12 "assignmentEventIndex": I32,
        16 "eventMode": I8,
        17 "raisedEvent": Unsaved(1),
        18 "wasTrueInPreviousFrame": Unsaved(1),
    }
    hkbExpressionDataArray: hkReferencedObject = 32, 0x1ebf_c6d7 {
        16 "expressionsData": Array(&Struct(&hkbExpressionData)),
    }
    hkbFootIkControlData = 80, 0xd613_e941 {
        0 "gains": Struct(&hkbFootIkGains),
        48 "enabled": Several(8, &Real),
    }
    hkbFootIkControlsModifier: hkbModifier = 224, 0xf039_3a52 {
        96 "controlData": Struct(&hkbFootIkControlData),
        176 "legs": Array(&Struct(&hkbFootIkControlsModifierLeg)),
        192 "errorOutTranslation": Vector,
        208 "alignWithGroundRotation": Quaternion,
    }
    hkbFootIkControlsModifierLeg = 48, 0xb68b_350a {
        0 "groundPosition": Vector,
        16 "ungroundedEvent": Struct(&hkbEventProperty),
        32 "verticalError": Real,
        36 "hitSomething": Bool,
        37 "isPlantedMS": Bool,
        38 "enabled": Bool,
    }
    hkbFootIkDriverInfo: hkReferencedObject = 72, 0xf79c_429d {
        16 "legs": Array(&Struct(&hkbFootIkDriverInfoLeg)),
        32 "raycastDistanceUp": Real,
        36 "raycastDistanceDown": Real,
        40 "originalGroundHeightMS": Real,
        44 "verticalOffset": Real,
        48 "collisionFilterInfo": U32,
        52 "forwardAlignFraction": Real,
        56 "sidewaysAlignFraction": Real,
        60 "sidewaysSampleWidth": Real,
        64 "lockFeetWhenPlanted": Bool,
        65 "useCharacterUpVector": Bool,
        66 "isQuadrupedNarrow": Bool,
        67 "keepSourceFootEndAboveGround": Bool,
    }
    hkbFootIkDriverInfoLeg = 80, 0x5a73_878a {
        0 "kneeAxisLS": Vector,
        16 "footEndLS": Vector,
        32 "footPlantedAnkleHeightMS": Real,
        36 "footRaisedAnkleHeightMS": Real,
        40 "maxAnkleHeightMS": Real,
        44 "minAnkleHeightMS": Real,
        48 "maxKneeAngleDegrees": Real,
        52 "minKneeAngleDegrees": Real,
        56 "maxAnkleAngleDegrees": Real,
        60 "hipIndex": I16,
        62 "hipSiblingIndex": I16,
        64 "kneeIndex": I16,
        66 "kneeSiblingIndex": I16,
        68 "ankleIndex": I16,
    }
    hkbFootIkGains = 48, 0xdf79_ffa5 {
        0 "onOffGain": Real,
        4 "groundAscendingGain": Real,
        8 "groundDescendingGain": Real,
        12 "footPlantedGain": Real,
        16 "footRaisedGain": Real,
        20 "footLockingGain": Real,
        24 "worldFromModelFeedbackGain": Real,
        28 "errorUpDownBias": Real,
        32 "alignWorldFromModelGain": Real,
        36 "hipOrientationGain": Real,
        40 "maxKneeAngleDifference": Real,
        44 "ankleOrientationGain": Real,
    }
    hkbGenerator: hkbNode = 136, 0xad63_4f7e {
        80 "partitionInfo": Unsaved(40),
        120 "syncInfo": Unsaved(8),
        128 "pad": Unsaved(4),
    }
    hkbGeneratorPartitionInfo = 40, 0xc5cf_46e6 {
        0 "boneMask": Several(8, &U32),
        32 "partitionMask": Several(1, &U32),
        36 "numBones": I16,
        38 "numMaxPartitions": I16,
    }
    hkbGeneratorTransitionEffect: hkbTransitionEffect = 216, 0x4420_8f07 {
        168 "transitionGenerator": Link("hkbGenerator"),
        176 "blendInDuration": Real,
        180 "blendOutDuration": Real,
        184 "syncToGeneratorStartTime": Bool,
        185 "childState": Unsaved(1),
        188 "timeInTransition": Unsaved(4),
        192 "duration": Unsaved(4),
        196 "effectiveBlendInDuration": Unsaved(4),
        200 "effectiveBlendOutDuration": Unsaved(4),
        204 "toGeneratorState": Unsaved(1),
        205 "echoTransitionGenerator": Unsaved(1),
        206 "toGeneratorSelfTransitionMode": Unsaved(1),
        207 "justActivated": Unsaved(1),
        208 "updateActiveNodes": Unsaved(1),
        209 "stage": Unsaved(1),
    }
    hkbGetHandleOnBoneModifier: hkbModifier = 112, 0x702b_a6fc {
        88 "handleOut": Link("hkbHandle"),
        96 "localFrameName": Text,
        104 "ragdollBoneIndex": I16,
        106 "animationBoneIndex": I16,
    }
    hkbGetUpModifier: hkbModifier = 144, 0x8451_9a60 {
        96 "groundNormal": Vector,
        112 "duration": Real,
        116 "alignWithGroundDuration": Real,
        120 "rootBoneIndex": I16,
        122 "otherBoneIndex": I16,
        124 "anotherBoneIndex": I16,
        128 "timeSinceBegin": Unsaved(4),
        132 "timeStep": Unsaved(4),
        136 "initNextModify": Unsaved(1),
    }
    hkbHandIkControlData = 96, 0xd72b_8d17 {
        0 "targetPosition": Vector,
        16 "targetRotation": Quaternion,
        32 "targetNormal": Vector,
        48 "targetHandle": Link("hkbHandle"),
        56 "transformOnFraction": Real,
        60 "normalOnFraction": Real,
        64 "fadeInDuration": Real,
        68 "fadeOutDuration": Real,
        72 "extrapolationTimeStep": Real,
        76 "handleChangeSpeed": Real,
        80 "handleChangeMode": I8,
        81 "fixUp": Bool,
    }
    hkbHandIkControlsModifier: hkbModifier = 104, 0x0d28_2dc7 {
        88 "hands": Array(&Struct(&hkbHandIkControlsModifierHand)),
    }
    hkbHandIkControlsModifierHand = 112, 0x9c72_e9e3 {
        0 "controlData": Struct(&hkbHandIkControlData),
        96 "handIndex": I32,
        100 "enable": Bool,
    }
    hkbHandIkDriverInfo: hkReferencedObject = 40, 0x3eab_47f1 {
        16 "hands": Array(&Struct(&hkbHandIkDriverInfoHand)),
        32 "fadeInOutCurve": I8,
    }
    hkbHandIkDriverInfoHand = 96, 0x14df_e1dd {
        0 "elbowAxisLS": Vector,
        16 "backHandNormalLS": Vector,
        32 "handOffsetLS": Vector,
        48 "handOrienationOffsetLS": Quaternion,
        64 "maxElbowAngleDegrees": Real,
        68 "minElbowAngleDegrees": Real,
        72 "shoulderIndex": I16,
        74 "shoulderSiblingIndex": I16,
        76 "elbowIndex": I16,
        78 "elbowSiblingIndex": I16,
        80 "wristIndex": I16,
        82 "enforceEndPosition": Bool,
        83 "enforceEndRotation": Bool,
        88 "localFrameName": Text,
    }
    hkbJigglerGroup: hkbBindable = 88, 0x99b1_4961 {
        48 "boneIndices": Link("hkbBoneIndexArray"),
        56 "mass": Real,
        60 "stiffness": Real,
        64 "damping": Real,
        68 "maxElongation": Real,
        72 "maxCompression": Real,
        76 "propagateToChildren": Bool,
        77 "affectSiblings": Bool,
        78 "rotateBonesForSkinning": Bool,
        79 "pad": Unsaved(5),
    }
    hkbJigglerModifier: hkbModifier = 152, 0x1c16_23ad {
        88 "jigglerGroups": Array(&Link("hkbJigglerGroup")),
        104 "jiggleCoordinates": I8,
        112 "currentVelocitiesWS": UnsavedArray,
        128 "currentPositions": UnsavedArray,
        144 "timeStep": Unsaved(4),
        148 "initNextModify": Unsaved(1),
    }
    hkbKeyFrameControlData = 48, 0xa3d0_ac71 {
        0 "hierarchyGain": Real,
        4 "velocityDamping": Real,
        8 "accelerationGain": Real,
        12 "velocityGain": Real,
        16 "positionGain": Real,
        20 "positionMaxLinearVelocity": Real,
        24 "positionMaxAngularVelocity": Real,
        28 "snapGain": Real,
        32 "snapMaxLinearVelocity": Real,
        36 "snapMaxAngularVelocity": Real,
        40 "snapMaxLinearDistance": Real,
        44 "snapMaxAngularDistance": Real,
    }
    hkbKeyframeBonesModifier: hkbModifier = 112, 0x4e45_d0f7 {
        88 "keyframeInfo": Array(&Struct(&hkbKeyframeBonesModifierKeyframeInfo)),
        104 "keyframedBonesList": Link("hkbBoneIndexArray"),
    }
    hkbKeyframeBonesModifierKeyframeInfo = 48, 0x72de_b7a6 {
        0 "keyframedPosition": Vector,
        16 "keyframedRotation": Quaternion,
        32 "boneIndex": I16,
        34 "isValid": Bool,
    }
    hkbLayer: hkbBindable = 96, 0x2916_a243 {
        48 "generator": Link("hkbGenerator"),
        56 "weight": Real,
        64 "boneWeights": Link("hkbBoneWeightArray"),
        72 "fadeInDuration": Real,
        76 "fadeOutDuration": Real,
        80 "onEventId": I32,
        84 "offEventId": I32,
        88 "onByDefault": Bool,
        89 "useMotion": Bool,
        90 "forceFullFadeDurations": Bool,
    }
    hkbLayerGenerator: hkbGenerator = 184, 0xb4e0_c52f {
        136 "layers": Array(&Link("hkbLayer")),
        152 "indexOfSyncMasterChild": I16,
        154 "flags": U16,
        156 "numActiveLayers": Unsaved(4),
        160 "layerInternalStates": UnsavedArray,
        176 "initSync": Unsaved(1),
    }
    hkbManualSelectorGenerator: hkbGenerator = 208, 0xeed8_d5cd {
        136 "generators": Array(&Link("hkbGenerator")),
        152 "selectedGeneratorIndex": I16,
        160 "indexSelector": Link("hkbCustomIdSelector"),
        168 "selectedIndexCanChangeAfterActivate": Bool,
        176 "generatorChangedTransitionEffect": Link("hkbTransitionEffect"),
        184 "currentGeneratorIndex": Unsaved(2),
        186 "generatorIndexAtActivate": Unsaved(2),
        192 "activeTransitions": UnsavedArray,
    }
    hkbMirrorModifier: hkbModifier = 96, 0xb3ef_2ee5 {
        88 "isAdditive": Bool,
    }
    hkbMirroredSkeletonInfo: hkReferencedObject = 64, 0x9f13_052e {
        16 "mirrorAxis": Vector,
        32 "bonePairMap": Array(&I16),
        48 "partitionPairMap": Array(&I16),
    }
    hkbModifier: hkbNode = 88, 0xc811_e80c {
        80 "enable": Bool,
        81 "padModifier": Unsaved(3),
    }
    hkbModifierGenerator: hkbGenerator = 152, 0xc499_fc9e {
        136 "modifier": Link("hkbModifier"),
        144 "generator": Link("hkbGenerator"),
    }
    hkbModifierList: hkbModifier = 104, 0x0ded_564c {
        88 "modifiers": Array(&Link("hkbModifier")),
    }
    hkbModifierWrapper: hkbModifier = 96, 0xfe70_50f4 {
        88 "modifier": Link("hkbModifier"),
    }
    hkbNode: hkbBindable = 80, 0x08b4_251f {
        48 "userData": U64,
        56 "name": Text,
        64 "id": Unsaved(2),
        66 "cloneState": Unsaved(1),
        67 "type": Unsaved(1),
        72 "nodeInfo": Unsaved(8),
    }
    hkbPoseMatchingGenerator: hkbBlenderGenerator = 304, 0xb2aa_2982 {
        224 "worldFromModelRotation": Quaternion,
        240 "blendSpeed": Real,
        244 "minSpeedToSwitch": Real,
        248 "minSwitchTimeNoError": Real,
        252 "minSwitchTimeFullError": Real,
        256 "startPlayingEventId": I32,
        260 "startMatchingEventId": I32,
        264 "rootBoneIndex": I16,
        266 "otherBoneIndex": I16,
        268 "anotherBoneIndex": I16,
        270 "pelvisIndex": I16,
        272 "mode": I8,
        276 "currentMatch": Unsaved(4),
        280 "bestMatch": Unsaved(4),
        284 "timeSinceBetterMatch": Unsaved(4),
        288 "error": Unsaved(4),
        292 "resetCurrentMatchLocalTime": Unsaved(1),
        296 "poseMatchingUtility": Unsaved(8),
    }
    hkbPoweredRagdollControlData = 32, 0x0f5b_a21b {
        0 "maxForce": Real,
        4 "tau": Real,
        8 "damping": Real,
        12 "proportionalRecoveryVelocity": Real,
        16 "constantRecoveryVelocity": Real,
    }
    hkbPoweredRagdollControlsModifier: hkbModifier = 160, 0x5222_11cb {
        96 "controlData": Struct(&hkbPoweredRagdollControlData),
        128 "bones": Link("hkbBoneIndexArray"),
        136 "worldFromModelModeData": Struct(&hkbWorldFromModelModeData),
        144 "boneWeights": Link("hkbBoneWeightArray"),
        152 "animationBlendFraction": Real,
    }
    hkbProjectData: hkReferencedObject = 48, 0x363c_1159 {
        16 "worldUpWS": Vector,
        32 "stringData": Link("hkbProjectStringData"),
        40 "defaultEventMode": I8,
    }
    hkbProjectStringData: hkReferencedObject = 128, 0xca08_c2ba {
        16 "animationFilenames": Array(&Text),
        32 "behaviorFilenames": Array(&Text),
        48 "characterFilenames": Array(&Text),
        64 "eventNames": Array(&Text),
        80 "animationPath": Text,
        88 "behaviorPath": Text,
        96 "characterPath": Text,
        104 "scriptsPath": Text,
        112 "fullPathToSource": Text,
        120 "rootPath": Unsaved(8),
    }
    hkbReferencePoseGenerator: hkbGenerator = 144, 0xbc15_36ee {
        136 "skeleton": Unsaved(8),
    }
    hkbRigidBodyRagdollControlData = 64, 0x34a5_6bef {
        0 "keyFrameControlData": Struct(&hkbKeyFrameControlData),
        48 "durationToBlend": Real,
    }
    hkbRigidBodyRagdollControlsModifier: hkbModifier = 176, 0xb7c3_fe7d {
        96 "controlData": Struct(&hkbRigidBodyRagdollControlData),
        160 "bones": Link("hkbBoneIndexArray"),
        168 "animationBlendFraction": Real,
    }
    hkbRigidBodySetup = 32, 0x3b08_2f95 {
        0 "collisionFilterInfo": U32,
        4 "type": I8,
        8 "shapeSetup": Struct(&hkbShapeSetup),
    }
    hkbRoleAttribute = 4, 0xfece_f669 {
        0 "role": I16,
        2 "flags": I16,
    }
    hkbShapeSetup = 24, 0xd7ff_86be {
        0 "capsuleHeight": Real,
        4 "capsuleRadius": Real,
        8 "fileName": Text,
        16 "type": I8,
    }
    hkbStateMachine: hkbGenerator = 328, 0xa589_6bcf {
        136 "eventToSendWhenStateOrTransitionChanges": Struct(&hkbEvent),
        160 "startStateIdSelector": Link("hkbCustomIdSelector"),
        168 "startStateId": I32,
        172 "returnToPreviousStateEventId": I32,
        176 "randomTransitionEventId": I32,
        180 "transitionToNextHigherStateEventId": I32,
        184 "transitionToNextLowerStateEventId": I32,
        188 "syncVariableIndex": I32,
        192 "currentStateId": Unsaved(4),
        196 "wrapAroundStateId": Bool,
        197 "maxSimultaneousTransitions": I8,
        198 "startStateMode": I8,
        199 "selfTransitionMode": I8,
        200 "isActive": Unsaved(1),
        208 "states": Array(&Link("hkbStateMachineStateInfo")),
        224 "wildcardTransitions": Link("hkbStateMachineTransitionInfoArray"),
        232 "stateIdToIndexMap": Unsaved(8),
        240 "activeTransitions": UnsavedArray,
        256 "transitionFlags": UnsavedArray,
        272 "wildcardTransitionFlags": UnsavedArray,
        288 "delayedTransitions": UnsavedArray,
        304 "timeInState": Unsaved(4),
        308 "lastLocalTime": Unsaved(4),
        312 "previousStateId": Unsaved(4),
        316 "nextStartStateIndexOverride": Unsaved(4),
        320 "stateOrTransitionChanged": Unsaved(1),
        321 "echoNextUpdate": Unsaved(1),
        322 "hasEventlessWildcardTransitions": Unsaved(1),
        324 "sCurrentStateIndexAndEntered": Unsaved(2),
    }
    hkbStateMachineEventPropertyArray: hkReferencedObject = 32, 0x7195_7c2d {
        16 "events": Array(&Struct(&hkbEventProperty)),
    }
    hkbStateMachineStateInfo: hkbBindable = 120, 0x39d7_6713 {
        48 "listeners": Array(&Link("hkbStateListener")),
        64 "enterNotifyEvents": Link("hkbStateMachineEventPropertyArray"),
        72 "exitNotifyEvents": Link("hkbStateMachineEventPropertyArray"),
        80 "transitions": Link("hkbStateMachineTransitionInfoArray"),
        88 "generator": Link("hkbGenerator"),
        96 "name": Text,
        104 "stateId": I32,
        108 "probability": Real,
        112 "enable": Bool,
        113 "hasEventlessTransitions": Unsaved(1),
    }
    hkbStateMachineTimeInterval = 16, 0x60a8_81e5 {
        0 "enterEventId": I32,
        4 "exitEventId": I32,
        8 "enterTime": Real,
        12 "exitTime": Real,
    }
    hkbStateMachineTransitionInfo = 72, 0xcdec_8025 {
        0 "triggerInterval": Struct(&hkbStateMachineTimeInterval),
        16 "initiateInterval": Struct(&hkbStateMachineTimeInterval),
        32 "transition": Link("hkbTransitionEffect"),
        40 "condition": Link("hkbCondition"),
        48 "eventId": I32,
        52 "toStateId": I32,
        56 "fromNestedStateId": I32,
        60 "toNestedStateId": I32,
        64 "priority": I16,
        66 "flags": I16,
    }
    hkbStateMachineTransitionInfoArray: hkReferencedObject = 40, 0x704a_19af {
        16 "transitions": Array(&Struct(&hkbStateMachineTransitionInfo)),
        32 "hasEventlessTransitions": Unsaved(1),
        33 "hasTimeBoundedTransitions": Unsaved(1),
    }
    hkbStringCondition: hkbCondition = 24, 0x93f4_05f5 {
        16 "conditionString": Text,
    }
    hkbStringEventPayload: hkbEventPayload = 24, 0xdf5f_e694 {
        16 "data": Text,
    }
    hkbTimerModifier: hkbModifier = 120, 0x7880_c5e2 {
        88 "alarmTimeSeconds": Real,
        96 "alarmEvent": Struct(&hkbEventProperty),
        112 "secondsElapsed": Unsaved(4),
    }
    hkbTransitionEffect: hkbGenerator = 168, 0xeca9_d564 {
        136 "selfTransitionMode": I8,
        137 "eventMode": I8,
        138 "defaultEventMode": Unsaved(1),
        144 "patchedBindingInfo": Unsaved(8),
        152 "fromGenerator": Unsaved(8),
        160 "toGenerator": Unsaved(8),
    }
    hkbTwistModifier: hkbModifier = 160, 0x98d6_23bc {
        96 "axisOfRotation": Vector,
        112 "twistAngle": Real,
        116 "startBoneIndex": I16,
        118 "endBoneIndex": I16,
        120 "setAngleMethod": I8,
        121 "rotationAxisCoordinates": I8,
        122 "isAdditive": Bool,
        128 "boneChainIndices": UnsavedArray,
        144 "parentBoneIndices": UnsavedArray,
    }
    hkbVariableBindingSet: hkReferencedObject = 40, 0xe942_f339 {
        16 "bindings": Array(&Struct(&hkbVariableBindingSetBinding)),
        32 "indexOfBindingToEnable": I32,
        36 "hasOutputBinding": Unsaved(1),
        37 "initializedOffsets": Unsaved(1),
    }
    hkbVariableBindingSetBinding = 40, 0x4d59_2f72 {
        0 "memberPath": Text,
        8 "memberClass": Unsaved(8),
        16 "offsetInObjectPlusOne": Unsaved(4),
        20 "offsetInArrayPlusOne": Unsaved(4),
        24 "rootVariableIndex": Unsaved(4),
        28 "variableIndex": I32,
        32 "bitIndex": I8,
        33 "bindingType": I8,
        34 "memberType": Unsaved(1),
        35 "variableType": Unsaved(1),
        36 "flags": Unsaved(1),
    }
    hkbVariableBounds = 8, 0x9b76_6364 {
        0 "min": Struct(&hkbVariableValue),
        4 "max": Struct(&hkbVariableValue),
    }
    hkbVariableInfo = 6, 0xa5ae_6be2 {
        0 "role": Struct(&hkbRoleAttribute),
        4 "type": I8,
    }
    hkbVariableValue = 4, 0x0b99_bd6a {
        0 "value": I32,
    }
    hkbVariableValueSet: hkReferencedObject = 64, 0xeb5f_7e25 {
        16 "wordVariableValues": Array(&Struct(&hkbVariableValue)),
        32 "quadVariableValues": Array(&Vector),
        48 "variantVariableValues": Array(&Link("hkReferencedObject")),
    }
    hkbWorldFromModelModeData = 8, 0xa3af_8783 {
        0 "poseMatchingBone0": I16,
        2 "poseMatchingBone1": I16,
        4 "poseMatchingBone2": I16,
        6 "mode": I8,
    }
    hkcdDynamicTreeAnisotropicMetric = 1, 0x7bd5_c66f {}
    hkcdDynamicTreeCodec32 = 32, 0x2d65_e9f4 {
        0 "aabb": Struct(&hkAabb),
    }
    hkcdDynamicTreeDefaultDynamicStoragehkcdDynamicTreeCodec32: hkcdDynamicTreeDynamicStorage0hkcdDynamicTreeAnisotropicMetrichkcdDynamicTreeCodec32 = 24, 0x0051_4452 {}
    hkcdDynamicTreeDefaultTree32Storage: hkcdDynamicTreeTreehkcdDynamicTreeDynamicStorage16 = 40, 0xfa3c_88f4 {}
    hkcdDynamicTreeDynamicStorage0hkcdDynamicTreeAnisotropicMetrichkcdDynamicTreeCodec32: hkcdDynamicTreeAnisotropicMetric = 24, 0x0e38_e7e3 {
        0 "nodes": Array(&Struct(&hkcdDynamicTreeCodec32)),
        16 "firstFree": U16,
    }
    hkcdDynamicTreeDynamicStorage16: hkcdDynamicTreeDefaultDynamicStoragehkcdDynamicTreeCodec32 = 24, 0x62b5_79b8 {}
    hkcdDynamicTreeTreehkcdDynamicTreeDynamicStorage16: hkcdDynamicTreeDynamicStorage16 = 40, 0xa4c4_875a {
        24 "numLeaves": U32,
        28 "path": U32,
        32 "root": U16,
    }
    hkcdFourAabb = 96, 0xad9b_b6f1 {
        0 "lx": Vector,
        16 "hx": Vector,
        32 "ly": Vector,
        48 "hy": Vector,
        64 "lz": Vector,
        80 "hz": Vector,
    }
    hkcdSimdTree: hkBaseObject = 24, 0x84c4_3960 {
        8 "nodes": Array(&Struct(&hkcdSimdTreeNode)),
    }
    hkcdSimdTreeNode: hkcdFourAabb = 112, 0xc4e4_06c7 {
        96 "data": Several(4, &U32),
    }
    hkcdStaticMeshTreeBase: hkcdStaticTreeTreehkcdStaticTreeDynamicStorage5 = 112, 0xf885_dcd0 {
        48 "numPrimitiveKeys": I32,
        52 "bitsPerKey": I32,
        56 "maxKeyValue": U32,
        64 "sections": Array(&Struct(&hkcdStaticMeshTreeBaseSection)),
        80 "primitives": Array(&Struct(&hkcdStaticMeshTreeBasePrimitive)),
        96 "sharedVerticesIndex": Array(&U16),
    }
    hkcdStaticMeshTreeBasePrimitive = 4, 0x56da_2f7c {
        0 "indices": Several(4, &U8),
    }
    hkcdStaticMeshTreeBasePrimitiveDataRunBasehknpCompressedMeshShapeTreeDataRunData = 4, 0xad83_6282 {
        0 "value": Struct(&hknpCompressedMeshShapeTreeDataRunData),
        2 "index": U8,
        3 "count": U8,
    }
    hkcdStaticMeshTreeBaseSection: hkcdStaticTreeTreehkcdStaticTreeDynamicStorage4 = 96, 0xfd01_ccd8 {
        48 "codecParms": Several(6, &Real),
        72 "firstPackedVertex": U32,
        76 "sharedVertices": Struct(&hkcdStaticMeshTreeBaseSectionSharedVertices),
        80 "primitives": Struct(&hkcdStaticMeshTreeBaseSectionPrimitives),
        84 "dataRuns": Struct(&hkcdStaticMeshTreeBaseSectionDataRuns),
        88 "numPackedVertices": U8,
        89 "numSharedIndices": U8,
        90 "leafIndex": U16,
        92 "page": U8,
        93 "flags": U8,
        94 "layerData": U8,
        95 "unusedData": U8,
    }
    hkcdStaticMeshTreeBaseSectionDataRuns = 4, 0x2b62_bb35 {
        0 "data": U32,
    }
    hkcdStaticMeshTreeBaseSectionPrimitives = 4, 0x2b62_bb35 {
        0 "data": U32,
    }
    hkcdStaticMeshTreeBaseSectionSharedVertices = 4, 0x2b62_bb35 {
        0 "data": U32,
    }
    hkcdStaticMeshTreehkcdStaticMeshTreeCommonConfigunsignedintunsignedlonglong1121hknpCompressedMeshShapeTreeDataRun: hkcdStaticMeshTreeBase = 160, 0x1da8_5e02 {
        112 "packedVertices": Array(&U32),
        128 "sharedVertices": Array(&U64),
        144 "primitiveDataRuns": Array(&Struct(&hknpCompressedMeshShapeTreeDataRun)),
    }
    hkcdStaticTreeCodec3Axis = 3, 0x4ad2_3f31 {
        0 "xyz": Several(3, &U8),
    }
    hkcdStaticTreeCodec3Axis4: hkcdStaticTreeCodec3Axis = 4, 0xd168_bc2f {
        3 "data": U8,
    }
    hkcdStaticTreeCodec3Axis5: hkcdStaticTreeCodec3Axis = 5, 0x12d6_7453 {
        3 "hiData": U8,
        4 "loData": U8,
    }
    hkcdStaticTreeCodec3Axis6: hkcdStaticTreeCodec3Axis = 6, 0x569b_5d82 {
        3 "hiData": U8,
        4 "loData": U16,
    }
    hkcdStaticTreeDefaultTreeStorage6: hkcdStaticTreeTreehkcdStaticTreeDynamicStorage6 = 48, 0x3373_5476 {}
    hkcdStaticTreeDynamicStorage4: hkcdStaticTreeDynamicStoragehkcdStaticTreeCodec3Axis4 = 16, 0x5cc2_5f90 {}
    hkcdStaticTreeDynamicStorage5: hkcdStaticTreeDynamicStoragehkcdStaticTreeCodec3Axis5 = 16, 0x6bec_5e48 {}
    hkcdStaticTreeDynamicStorage6: hkcdStaticTreeDynamicStoragehkcdStaticTreeCodec3Axis6 = 16, 0xb875_a652 {}
    hkcdStaticTreeDynamicStoragehkcdStaticTreeCodec3Axis4 = 16, 0x27cc_0eb4 {
        0 "nodes": Array(&Struct(&hkcdStaticTreeCodec3Axis4)),
    }
    hkcdStaticTreeDynamicStoragehkcdStaticTreeCodec3Axis5 = 16, 0x0926_c0cf {
        0 "nodes": Array(&Struct(&hkcdStaticTreeCodec3Axis5)),
    }
    hkcdStaticTreeDynamicStoragehkcdStaticTreeCodec3Axis6 = 16, 0xdabf_38d5 {
        0 "nodes": Array(&Struct(&hkcdStaticTreeCodec3Axis6)),
    }
    hkcdStaticTreeTreehkcdStaticTreeDynamicStorage4: hkcdStaticTreeDynamicStorage4 = 48, 0xe603_f6aa {
        16 "domain": Struct(&hkAabb),
    }
    hkcdStaticTreeTreehkcdStaticTreeDynamicStorage5: hkcdStaticTreeDynamicStorage5 = 48, 0x1cfe_2fb6 {
        16 "domain": Struct(&hkAabb),
    }
    hkcdStaticTreeTreehkcdStaticTreeDynamicStorage6: hkcdStaticTreeDynamicStorage6 = 48, 0xcf67_d7ac {
        16 "domain": Struct(&hkAabb),
    }
    hknpBSMaterial: hkReferencedObject = 24, 0xdc3a_0091 {
        16 "uiFilterInfo": U32,
        20 "uiMaterialCRC": U32,
    }
    hknpBSMaterialProperties: hkReferencedObject = 32, 0xa3e4_7a9a {
        16 "MaterialA": Array(&Struct(&hknpBSMaterial)),
    }
    hknpBodyCinfo = 96, 0x6896_f7c9 {
        0 "shape": Link("hknpShape"),
        8 "reservedBodyId": U32,
        12 "motionId": U32,
        16 "qualityId": U8,
        18 "materialId": U16,
        20 "collisionFilterInfo": U32,
        24 "flags": I32,
        28 "collisionLookAheadDistance": Real,
        32 "name": Text,
        40 "userData": U64,
        48 "position": Vector,
        64 "orientation": Quaternion,
        80 "spuFlags": U8,
        88 "localFrame": Link("hkLocalFrame"),
    }
    hknpBreakableConstraintData: hkpWrappedConstraintData = 40, 0xc404_85c7 {
        32 "threshold": Real,
    }
    hknpCapsuleShape: hknpConvexPolytopeShape = 112, 0x60a7_5f4c {
        80 "a": Vector,
        96 "b": Vector,
    }
    hknpCompositeShape: hknpShape = 96, 0x12bb_3bef {
        48 "edgeWeldingMap": Struct(&hknpSparseCompactMapunsignedshort),
        88 "shapeTagCodecInfo": U32,
    }
    hknpCompoundShape: hknpCompositeShape = 192, 0x247d_5e99 {
        96 "instances": Struct(&hkFreeListArrayhknpShapeInstancehkHandleshort32767hknpShapeInstanceIdDiscriminant8hknpShapeInstance),
        128 "aabb": Struct(&hkAabb),
        160 "isMutable": Bool,
        168 "mutationSignals": Unsaved(16),
    }
    hknpCompressedMeshShape: hknpCompositeShape = 160, 0x5f60_d536 {
        96 "data": Link("hknpCompressedMeshShapeData"),
        104 "quadIsFlat": Struct(&hkBitField),
        128 "triangleIsInterior": Struct(&hkBitField),
        152 "numTriangles": Unsaved(4),
        156 "numConvexShapes": Unsaved(4),
    }
    hknpCompressedMeshShapeData: hkReferencedObject = 208, 0xa2bd_fc59 {
        16 "meshTree": Struct(&hknpCompressedMeshShapeTree),
        176 "simdTree": Struct(&hkcdSimdTree),
    }
    hknpCompressedMeshShapeTree: hkcdStaticMeshTreehkcdStaticMeshTreeCommonConfigunsignedintunsignedlonglong1121hknpCompressedMeshShapeTreeDataRun = 160, 0xed06_2659 {}
    hknpCompressedMeshShapeTreeDataRun: hkcdStaticMeshTreeBasePrimitiveDataRunBasehknpCompressedMeshShapeTreeDataRunData = 4, 0xd6df_cdd7 {}
    hknpCompressedMeshShapeTreeDataRunData = 2, 0xc253_682b {
        0 "data": U16,
    }
    hknpConstraintCinfo = 24, 0x67ea_986d {
        0 "constraintData": Link("hkpConstraintData"),
        8 "bodyA": U32,
        12 "bodyB": U32,
        16 "flags": U8,
    }
    hknpConvexPolytopeShape: hknpConvexShape = 80, 0x3ce9_b3e3 {
        64 "planes": NearArray(&Vector),
        68 "faces": NearArray(&Struct(&hknpConvexPolytopeShapeFace)),
        72 "indices": NearArray(&U8),
    }
    hknpConvexPolytopeShapeFace = 4, 0xf3c0_5540 {
        0 "firstIndex": U16,
        2 "numIndices": U8,
        3 "minHalfAngle": U8,
    }
    hknpConvexShape: hknpShape = 64, 0xc8f7_c10d {
        48 "vertices": NearArray(&Vector),
    }
    hknpDecoratorShape: hknpShape = 64, 0x19ac_37e2 {
        48 "coreShape": Link("hknpShape"),
        56 "coreShapeSize": I32,
    }
    hknpDynamicCompoundShape: hknpCompoundShape = 208, 0x4620_d11c {
        192 "boundingVolumeData": Link("hknpDynamicCompoundShapeData"),
    }
    hknpDynamicCompoundShapeData: hkReferencedObject = 56, 0xf33d_c3cc {
        16 "aabbTree": Struct(&hknpDynamicCompoundShapeTree),
    }
    hknpDynamicCompoundShapeTree: hkcdDynamicTreeDefaultTree32Storage = 40, 0x4108_4dbd {}
    hknpMaterial = 80, 0xb7c5_f24e {
        0 "name": Text,
        8 "isExclusive": U32,
        12 "flags": I32,
        16 "triggerType": U8,
        17 "triggerManifoldTolerance": Struct(&hkUFloat8),
        18 "dynamicFriction": Half,
        20 "staticFriction": Half,
        22 "restitution": Half,
        24 "frictionCombinePolicy": U8,
        25 "restitutionCombinePolicy": U8,
        26 "weldingTolerance": Half,
        28 "maxContactImpulse": Real,
        32 "fractionOfClippedImpulseToApply": Real,
        36 "massChangerCategory": U8,
        38 "massChangerHeavyObjectFactor": Half,
        40 "softContactForceFactor": Half,
        42 "softContactDampFactor": Half,
        44 "softContactSeperationVelocity": Struct(&hkUFloat8),
        48 "surfaceVelocity": Link("hknpSurfaceVelocity"),
        56 "disablingCollisionsBetweenCvxCvxDynamicObjectsDistance": Half,
        64 "userData": U64,
        72 "isShared": Bool,
    }
    hknpMotionCinfo = 112, 0x693d_1b16 {
        0 "motionPropertiesId": U16,
        2 "enableDeactivation": Bool,
        4 "inverseMass": Real,
        8 "massFactor": Real,
        12 "maxLinearAccelerationDistancePerStep": Real,
        16 "maxRotationToPreventTunneling": Real,
        32 "inverseInertiaLocal": Vector,
        48 "centerOfMassWorld": Vector,
        64 "orientation": Quaternion,
        80 "linearVelocity": Vector,
        96 "angularVelocity": Vector,
    }
    hknpMotionProperties = 64, 0x5dee_8641 {
        0 "isExclusive": U32,
        4 "flags": U32,
        8 "gravityFactor": Real,
        12 "timeFactor": Real,
        16 "maxLinearSpeed": Real,
        20 "maxAngularSpeed": Real,
        24 "linearDamping": Real,
        28 "angularDamping": Real,
        32 "solverStabilizationSpeedThreshold": Real,
        36 "solverStabilizationSpeedReduction": Real,
        40 "maxDistSqrd": Real,
        44 "maxRotSqrd": Real,
        48 "invBlockSize": Real,
        52 "pathingUpperThreshold": I16,
        54 "pathingLowerThreshold": I16,
        56 "numDeactivationFrequencyPasses": U8,
        57 "deactivationVelocityScaleSquare": U8,
        58 "minimumPathingVelocityScaleSquare": U8,
        59 "spikingVelocityScaleThresholdSquared": U8,
        60 "minimumSpikingVelocityScaleSquared": U8,
    }
    hknpPhysicsSceneData: hkReferencedObject = 40, 0x701c_e72c {
        16 "systemDatas": Array(&Link("hknpPhysicsSystemData")),
        32 "worldCinfo": Link("hknpRefWorldCinfo"),
    }
    hknpPhysicsSystemData: hkReferencedObject = 120, 0xb857_718b {
        16 "materials": Array(&Struct(&hknpMaterial)),
        32 "motionProperties": Array(&Struct(&hknpMotionProperties)),
        48 "motionCinfos": Array(&Struct(&hknpMotionCinfo)),
        64 "bodyCinfos": Array(&Struct(&hknpBodyCinfo)),
        80 "constraintCinfos": Array(&Struct(&hknpConstraintCinfo)),
        96 "referencedObjects": Array(&Link("hkReferencedObject")),
        112 "name": Text,
    }
    hknpRagdollData: hknpPhysicsSystemData = 144, 0xdc8f_20ab {
        120 "skeleton": Link("hkaSkeleton"),
        128 "boneToBodyMap": Array(&I32),
    }
    hknpScaledConvexShape: hknpScaledConvexShapeBase = 112, 0x0f14_e5f2 {
        96 "mutationSignals": Unsaved(16),
    }
    hknpScaledConvexShapeBase: hknpDecoratorShape = 96, 0x1d14_c258 {
        64 "scale": Vector,
        80 "translation": Vector,
    }
    hknpShape: hkReferencedObject = 48, 0xdb52_aabb {
        16 "flags": U16,
        18 "numShapeKeyBits": U8,
        19 "dispatchType": U8,
        20 "convexRadius": Real,
        24 "userData": U64,
        32 "properties": Link("hkRefCountedProperties"),
    }
    hknpShapeInstance = 128, 0x5e3d_ae05 {
        0 "transform": Matrix4,
        64 "scale": Vector,
        80 "shape": Link("hknpShape"),
        88 "shapeTag": U16,
        90 "destructionTag": U16,
        92 "padding": Several(30, &U8),
    }
    hknpShapeMassProperties: hkReferencedObject = 48, 0xe919_1728 {
        16 "compressedMassProperties": Struct(&hkCompressedMassProperties),
    }
    hknpShapeSignals = 16, 0xc18b_f544 {
        0 "shapeMutated": Unsaved(8),
        8 "shapeDestroyed": Unsaved(8),
    }
    hknpSparseCompactMapunsignedshort = 40, 0x4558_127c {
        0 "secondaryKeyMask": U32,
        4 "sencondaryKeyBits": U32,
        8 "primaryKeyToIndex": Array(&U16),
        24 "valueAndSecondaryKeys": Array(&U16),
    }
    hknpSphereShape: hknpConvexShape = 64, 0x741e_9012 {}
    hknpStaticCompoundShape: hknpCompoundShape = 208, 0x4620_d11c {
        192 "boundingVolumeData": Link("hknpStaticCompoundShapeData"),
    }
    hknpStaticCompoundShapeData: hkReferencedObject = 64, 0x4fd8_7fd9 {
        16 "aabbTree": Struct(&hknpStaticCompoundShapeTree),
    }
    hknpStaticCompoundShapeTree: hkcdStaticTreeDefaultTreeStorage6 = 48, 0x357c_cb79 {}
    hkp2dAngConstraintAtom: hkpConstraintAtom = 16, 0xd277_c114 {
        2 "freeRotationAxis": U8,
        3 "padding": Unsaved(12),
    }
    hkp3dAngConstraintAtom: hkpConstraintAtom = 16, 0xed1e_bd41 {
        2 "padding": Unsaved(14),
    }
    hkpAngConstraintAtom: hkpConstraintAtom = 16, 0x34b3_5c3c {
        2 "firstConstrainedAxis": U8,
        3 "numConstrainedAxes": U8,
        4 "padding": Unsaved(12),
    }
    hkpAngFrictionConstraintAtom: hkpConstraintAtom = 16, 0x89f7_0523 {
        2 "isEnabled": U8,
        3 "firstFrictionAxis": U8,
        4 "numFrictionAxes": U8,
        8 "maxFrictionTorque": Real,
        12 "padding": Unsaved(4),
    }
    hkpAngLimitConstraintAtom: hkpConstraintAtom = 16, 0x01c5_a0dd {
        2 "isEnabled": U8,
        3 "limitAxis": U8,
        4 "minAngle": Real,
        8 "maxAngle": Real,
        12 "angularLimitsTauFactor": Real,
    }
    hkpAngMotorConstraintAtom: hkpConstraintAtom = 40, 0x4249_8456 {
        2 "isEnabled": Bool,
        3 "motorAxis": U8,
        4 "initializedOffset": Unsaved(2),
        6 "previousTargetAngleOffset": Unsaved(2),
        8 "correspondingAngLimitSolverResultOffset": Unsaved(2),
        12 "targetAngle": Real,
        16 "motor": Link("hkpConstraintMotor"),
        24 "padding": Unsaved(12),
    }
    hkpBallAndSocketConstraintData: hkpConstraintData = 112, 0xd093_f6ec {
        32 "atoms": Struct(&hkpBallAndSocketConstraintDataAtoms),
    }
    hkpBallAndSocketConstraintDataAtoms = 80, 0xe51e_4bcc {
        0 "pivots": Struct(&hkpSetLocalTranslationsConstraintAtom),
        48 "setupStabilization": Struct(&hkpSetupStabilizationAtom),
        64 "ballSocket": Struct(&hkpBallSocketConstraintAtom),
    }
    hkpBallSocketConstraintAtom: hkpConstraintAtom = 16, 0x6ba8_8f7a {
        2 "solvingMethod": U8,
        3 "bodiesToNotify": U8,
        4 "velocityStabilizationFactor": Struct(&hkUFloat8),
        5 "enableLinearImpulseLimit": Bool,
        8 "breachImpulse": Real,
        12 "inertiaStabilizationFactor": Real,
    }
    hkpConeLimitConstraintAtom: hkpConstraintAtom = 32, 0x159e_a5c9 {
        2 "isEnabled": U8,
        3 "twistAxisInA": U8,
        4 "refAxisInB": U8,
        5 "angleMeasurementMode": U8,
        6 "memOffsetToAngleOffset": U8,
        8 "minAngle": Real,
        12 "maxAngle": Real,
        16 "angularLimitsTauFactor": Real,
        20 "padding": Unsaved(12),
    }
    hkpConstraintAtom = 2, 0xc132_ad1f {
        0 "type": U16,
    }
    hkpConstraintData: hkReferencedObject = 24, 0x5733_9dd7 {
        16 "userData": U64,
    }
    hkpConstraintMotor: hkReferencedObject = 24, 0xc464_ae4d {
        16 "type": I8,
    }
    hkpFixedConstraintData: hkpConstraintData = 224, 0x302a_dc45 {
        32 "atoms": Struct(&hkpFixedConstraintDataAtoms),
    }
    hkpFixedConstraintDataAtoms = 192, 0x269e_f9c5 {
        0 "transforms": Struct(&hkpSetLocalTransformsConstraintAtom),
        144 "setupStabilization": Struct(&hkpSetupStabilizationAtom),
        160 "ballSocket": Struct(&hkpBallSocketConstraintAtom),
        176 "ang": Struct(&hkp3dAngConstraintAtom),
    }
    hkpHingeConstraintData: hkpConstraintData = 224, 0x901a_5ffa {
        32 "atoms": Struct(&hkpHingeConstraintDataAtoms),
    }
    hkpHingeConstraintDataAtoms = 192, 0x1f6f_4807 {
        0 "transforms": Struct(&hkpSetLocalTransformsConstraintAtom),
        144 "setupStabilization": Struct(&hkpSetupStabilizationAtom),
        160 "2dAng": Struct(&hkp2dAngConstraintAtom),
        176 "ballSocket": Struct(&hkpBallSocketConstraintAtom),
    }
    hkpLimitedForceConstraintMotor: hkpConstraintMotor = 32, 0x1098_08fd {
        24 "minForce": Real,
        28 "maxForce": Real,
    }
    hkpLimitedHingeConstraintData: hkpConstraintData = 304, 0x51ea_603a {
        32 "atoms": Struct(&hkpLimitedHingeConstraintDataAtoms),
    }
    hkpLimitedHingeConstraintDataAtoms = 272, 0x2823_1532 {
        0 "transforms": Struct(&hkpSetLocalTransformsConstraintAtom),
        144 "setupStabilization": Struct(&hkpSetupStabilizationAtom),
        160 "angMotor": Struct(&hkpAngMotorConstraintAtom),
        200 "angFriction": Struct(&hkpAngFrictionConstraintAtom),
        216 "angLimit": Struct(&hkpAngLimitConstraintAtom),
        232 "2dAng": Struct(&hkp2dAngConstraintAtom),
        248 "ballSocket": Struct(&hkpBallSocketConstraintAtom),
    }
    hkpLinConstraintAtom: hkpConstraintAtom = 16, 0x2977_6947 {
        2 "axisIndex": U8,
        3 "padding": Unsaved(12),
    }
    hkpLinFrictionConstraintAtom: hkpConstraintAtom = 16, 0x8ecd_cc28 {
        2 "isEnabled": U8,
        3 "frictionAxis": U8,
        4 "maxFrictionForce": Real,
        8 "padding": Unsaved(8),
    }
    hkpLinLimitConstraintAtom: hkpConstraintAtom = 16, 0x5cac_e91d {
        2 "axisIndex": U8,
        4 "min": Real,
        8 "max": Real,
        12 "padding": Unsaved(4),
    }
    hkpLinMotorConstraintAtom: hkpConstraintAtom = 24, 0xdce8_c1bc {
        2 "isEnabled": Bool,
        3 "motorAxis": U8,
        4 "initializedOffset": Unsaved(2),
        6 "previousTargetPositionOffset": Unsaved(2),
        8 "targetPosition": Real,
        16 "motor": Link("hkpConstraintMotor"),
    }
    hkpPositionConstraintMotor: hkpLimitedForceConstraintMotor = 48, 0x143d_d400 {
        32 "tau": Real,
        36 "damping": Real,
        40 "proportionalRecoveryVelocity": Real,
        44 "constantRecoveryVelocity": Real,
    }
    hkpPrismaticConstraintData: hkpConstraintData = 288, 0x62e0_a78e {
        32 "atoms": Struct(&hkpPrismaticConstraintDataAtoms),
    }
    hkpPrismaticConstraintDataAtoms = 256, 0xe617_f094 {
        0 "transforms": Struct(&hkpSetLocalTransformsConstraintAtom),
        144 "motor": Struct(&hkpLinMotorConstraintAtom),
        168 "friction": Struct(&hkpLinFrictionConstraintAtom),
        184 "ang": Struct(&hkpAngConstraintAtom),
        200 "lin0": Struct(&hkpLinConstraintAtom),
        216 "lin1": Struct(&hkpLinConstraintAtom),
        232 "linLimit": Struct(&hkpLinLimitConstraintAtom),
    }
    hkpRagdollConstraintData: hkpConstraintData = 416, 0xb77d_2036 {
        32 "atoms": Struct(&hkpRagdollConstraintDataAtoms),
    }
    hkpRagdollConstraintDataAtoms = 384, 0xe11f_b3ac {
        0 "transforms": Struct(&hkpSetLocalTransformsConstraintAtom),
        144 "setupStabilization": Struct(&hkpSetupStabilizationAtom),
        160 "ragdollMotors": Struct(&hkpRagdollMotorConstraintAtom),
        256 "angFriction": Struct(&hkpAngFrictionConstraintAtom),
        272 "twistLimit": Struct(&hkpTwistLimitConstraintAtom),
        304 "coneLimit": Struct(&hkpConeLimitConstraintAtom),
        336 "planesLimit": Struct(&hkpConeLimitConstraintAtom),
        368 "ballSocket": Struct(&hkpBallSocketConstraintAtom),
    }
    hkpRagdollMotorConstraintAtom: hkpConstraintAtom = 96, 0x9d94_d42c {
        2 "isEnabled": Bool,
        4 "initializedOffset": Unsaved(2),
        6 "previousTargetAnglesOffset": Unsaved(2),
        16 "target_bRca": Matrix3,
        64 "motors": Several(3, &Link("hkpConstraintMotor")),
    }
    hkpSetLocalTransformsConstraintAtom: hkpConstraintAtom = 144, 0x13cd_1821 {
        16 "transformA": Matrix4,
        80 "transformB": Matrix4,
    }
    hkpSetLocalTranslationsConstraintAtom: hkpConstraintAtom = 48, 0x3d4c_316a {
        16 "translationA": Vector,
        32 "translationB": Vector,
    }
    hkpSetupStabilizationAtom: hkpConstraintAtom = 16, 0x870e_e10a {
        2 "enabled": Bool,
        3 "padding": Unsaved(1),
        4 "maxLinImpulse": Real,
        8 "maxAngImpulse": Real,
        12 "maxAngle": Real,
    }
    hkpStiffSpringConstraintAtom: hkpConstraintAtom = 12, 0x1f04_4420 {
        4 "length": Real,
        8 "maxLength": Real,
    }
    hkpStiffSpringConstraintData: hkpConstraintData = 112, 0x6a36_520d {
        32 "atoms": Struct(&hkpStiffSpringConstraintDataAtoms),
    }
    hkpStiffSpringConstraintDataAtoms = 80, 0xd04e_dea9 {
        0 "pivots": Struct(&hkpSetLocalTranslationsConstraintAtom),
        48 "setupStabilization": Struct(&hkpSetupStabilizationAtom),
        64 "spring": Struct(&hkpStiffSpringConstraintAtom),
    }
    hkpTwistLimitConstraintAtom: hkpConstraintAtom = 32, 0xda91_0271 {
        2 "isEnabled": U8,
        3 "twistAxis": U8,
        4 "refAxis": U8,
        8 "minAngle": Real,
        12 "maxAngle": Real,
        16 "angularLimitsTauFactor": Real,
        20 "padding": Unsaved(12),
    }
    hkpWrappedConstraintData: hkpConstraintData = 32, 0x5a93_639c {
        24 "constraintData": Link("hkpConstraintData"),
    }
}
