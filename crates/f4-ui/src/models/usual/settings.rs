//! What the settings say about the stages.

use f4_core::settings;

settings! {
    /// Where the glass with menus is.
    pub struct Glass {
        /// To the right.
        right: f32 = Ini("fUIFlatModel_TranslateX:Interface", 0.0),
        /// How far away.
        away: f32 = Ini("fUIFlatModel_TranslateY:Interface", 350.0),
        /// Up.
        up: f32 = Ini("fUIFlatModel_TranslateZ:Interface", 0.0),
        /// That of containers: to the right.
        container_right: f32 = Ini("fUIHUDGlass_TranslateX:Interface", 0.0),
        /// That of containers: how far away.
        container_away: f32 = Ini("fUIHUDGlass_TranslateY:Interface", 350.0),
        /// That of containers: up.
        container_up: f32 = Ini("fUIHUDGlass_TranslateZ:Interface", 0.0),
    }

    /// The three lamps for items.
    pub struct ItemLights {
        /// Where the first one is: to the right.
        x: f32 = Ini("fInventoryMenuLightX:Interface", -300.0),
        /// Where the first one is: away from the camera.
        y: f32 = Ini("fInventoryMenuLightY:Interface", 600.0),
        /// Where the first one is: up.
        z: f32 = Ini("fInventoryMenuLightZ:Interface", 460.0),
        /// How red the first one is.
        red: f32 = Ini("fInventoryLightDiffuseColorR:Interface", 0.641),
        /// How green the first one is.
        green: f32 = Ini("fInventoryLightDiffuseColorG:Interface", 0.758),
        /// How blue the first one is.
        blue: f32 = Ini("fInventoryLightDiffuseColorB:Interface", 0.785),
        /// How far the first one reaches.
        radius: f32 = Ini("fInventoryLightRadius:Interface", 2_400.0),
        /// How bright the first one is.
        brightness: f32 = Ini("fInventoryLightDimmerValue:Interface", 7.0),
        /// Where the second one is: to the right.
        x_2: f32 = Ini("fInventoryMenuLight2X:Interface", 500.0),
        /// Where the second one is: away from the camera.
        y_2: f32 = Ini("fInventoryMenuLight2Y:Interface", -250.0),
        /// Where the second one is: up.
        z_2: f32 = Ini("fInventoryMenuLight2Z:Interface", 400.0),
        /// How red the second one is.
        red_2: f32 = Ini("fInventoryLight2DiffuseColorR:Interface", 1.0),
        /// How green the second one is.
        green_2: f32 = Ini("fInventoryLight2DiffuseColorG:Interface", 1.0),
        /// How blue the second one is.
        blue_2: f32 = Ini("fInventoryLight2DiffuseColorB:Interface", 1.0),
        /// How far the second one reaches.
        radius_2: f32 = Ini("fInventoryLight2Radius:Interface", 2_000.0),
        /// How bright the second one is.
        brightness_2: f32 = Ini("fInventoryLight2DimmerValue:Interface", 2.25),
        /// Where the third one is: to the right.
        x_3: f32 = Ini("fInventoryMenuLight3X:Interface", -650.0),
        /// Where the third one is: away from the camera.
        y_3: f32 = Ini("fInventoryMenuLight3Y:Interface", -512.0),
        /// Where the third one is: up.
        z_3: f32 = Ini("fInventoryMenuLight3Z:Interface", -300.0),
        /// How red the third one is.
        red_3: f32 = Ini("fInventoryLight3DiffuseColorR:Interface", 0.71),
        /// How green the third one is.
        green_3: f32 = Ini("fInventoryLight3DiffuseColorG:Interface", 0.67),
        /// How blue the third one is.
        blue_3: f32 = Ini("fInventoryLight3DiffuseColorB:Interface", 0.63),
        /// How far the third one reaches.
        radius_3: f32 = Ini("fInventoryLight3Radius:Interface", 1_800.0),
        /// How bright the third one is.
        brightness_3: f32 = Ini("fInventoryLight3DimmerValue:Interface", 2.5),
    }

    /// The three cones of light for things that are shown while the game loads.
    pub struct LoadingLights {
        /// How far each reaches. There are settings for the other two, which the game does not use.
        radius: f32 = Ini("fLoadingMenuSceneLightRadius:Interface", 5_000.0),
        /// Where the first one is: to the right.
        x: f32 = Ini("fLoadingMenuSceneLightX:Interface", -1_800.0),
        /// Where the first one is: away from the camera.
        y: f32 = Ini("fLoadingMenuSceneLightY:Interface", 1_000.0),
        /// Where the first one is: up.
        z: f32 = Ini("fLoadingMenuSceneLightZ:Interface", 1_500.0),
        /// How red the first one is.
        red: f32 = Ini("fLoadingMenuSceneLightDiffuseColorR:Interface", 1.0),
        /// How green the first one is.
        green: f32 = Ini("fLoadingMenuSceneLightDiffuseColorG:Interface", 1.0),
        /// How blue the first one is.
        blue: f32 = Ini("fLoadingMenuSceneLightDiffuseColorB:Interface", 0.9),
        /// How bright the first one is.
        brightness: f32 = Ini("fLoadingMenuSceneLightDimmerValue:Interface", 8.5),
        /// How wide the cone of the first one is, in degrees.
        width: f32 = Ini("fLoadingMenuSceneLightSpotFOV:Interface", 10.0),
        /// Where the second one is: to the right.
        x_2: f32 = Ini("fLoadingMenuSceneLight2X:Interface", 1_450.0),
        /// Where the second one is: away from the camera.
        y_2: f32 = Ini("fLoadingMenuSceneLight2Y:Interface", 2_400.0),
        /// Where the second one is: up.
        z_2: f32 = Ini("fLoadingMenuSceneLight2Z:Interface", 1_700.0),
        /// How red the second one is.
        red_2: f32 = Ini("fLoadingMenuSceneLight2DiffuseColorR:Interface", 0.64),
        /// How green the second one is.
        green_2: f32 = Ini("fLoadingMenuSceneLight2DiffuseColorG:Interface", 0.78),
        /// How blue the second one is.
        blue_2: f32 = Ini("fLoadingMenuSceneLight2DiffuseColorB:Interface", 0.74),
        /// How bright the second one is.
        brightness_2: f32 = Ini("fLoadingMenuSceneLight2DimmerValue:Interface", 12.0),
        /// How wide the cone of the second one is, in degrees.
        width_2: f32 = Ini("fLoadingMenuSceneLight2SpotFOV:Interface", 10.0),
        /// Where the third one is: to the right.
        x_3: f32 = Ini("fLoadingMenuSceneLight3X:Interface", 400.0),
        /// Where the third one is: away from the camera.
        y_3: f32 = Ini("fLoadingMenuSceneLight3Y:Interface", -800.0),
        /// Where the third one is: up.
        z_3: f32 = Ini("fLoadingMenuSceneLight3Z:Interface", 220.0),
        /// How red the third one is.
        red_3: f32 = Ini("fLoadingMenuSceneLight3DiffuseColorR:Interface", 0.8),
        /// How green the third one is.
        green_3: f32 = Ini("fLoadingMenuSceneLight3DiffuseColorG:Interface", 0.82),
        /// How blue the third one is.
        blue_3: f32 = Ini("fLoadingMenuSceneLight3DiffuseColorB:Interface", 0.74),
        /// How bright the third one is.
        brightness_3: f32 = Ini("fLoadingMenuSceneLight3DimmerValue:Interface", 1.2),
        /// How wide the cone of the third one is, in degrees.
        width_3: f32 = Ini("fLoadingMenuSceneLight3SpotFOV:Interface", 10.0),
    }

    /// The lamp for a lock that is picked.
    pub struct LockLight {
        /// Where it is: to the right.
        x: f32 = Ini("fLockpickMenuLightPosX:Interface", 30.0),
        /// Where it is: away from the camera.
        y: f32 = Ini("fLockpickMenuLightPosY:Interface", -25.0),
        /// Where it is: up.
        z: f32 = Ini("fLockpickMenuLightPosZ:Interface", 100.0),
        /// How red it is.
        red: f32 = Ini("fLockpickMenuLightDiffuseX:Interface", 0.95),
        /// How green it is.
        green: f32 = Ini("fLockpickMenuLightDiffuseY:Interface", 0.984),
        /// How blue it is.
        blue: f32 = Ini("fLockpickMenuLightDiffuseZ:Interface", 0.9),
        /// How far it reaches.
        radius: f32 = Ini("fLockpickMenuLightRadius:Interface", 480.0),
        /// How bright it is.
        brightness: f32 = Ini("fLockpickingBrightness:Interface", 2.5),
    }

    /// The lamp for books.
    pub struct BookLight {
        /// Where it is: to the right.
        x: f32 = Ini("fBookMenuLightPosX:Interface", 0.0),
        /// Where it is: away from the camera.
        y: f32 = Ini("fBookMenuLightPosY:Interface", 0.0),
        /// Where it is: up.
        z: f32 = Ini("fBookMenuLightPosZ:Interface", 80.0),
        /// How red it is.
        red: f32 = Ini("fBookMenuLightDiffuseX:Interface", 1.0),
        /// How green it is.
        green: f32 = Ini("fBookMenuLightDiffuseY:Interface", 1.0),
        /// How blue it is.
        blue: f32 = Ini("fBookMenuLightDiffuseZ:Interface", 1.0),
        /// How far it reaches.
        radius: f32 = Ini("fBookMenuLightSpecularX:Interface", 650.0),
        /// How bright it is.
        brightness: f32 = Ini("fBookMenuLightDimmerVal:Interface", 1.33),
    }

    /// How bright the screen of the Pip-Boy is.
    pub struct Monitor {
        /// Light on it.
        reflected: f32 = Ini("fPipboyScreenDiffuseIntensity:Display", 0.15),
        /// Its own light.
        own: f32 = Ini("fPipboyScreenEmitIntensity:Display", 1.25),
        /// Light on that in power armor.
        reflected_in_power_armor: f32 = Ini("fPipboyScreenDiffuseIntensityPA:Display", 1.0),
        /// Own light of that in power armor.
        own_in_power_armor: f32 = Ini("fPipboyScreenEmitIntensityPA:Display", 3.0),
    }

    /// How things look that one can build.
    pub struct WorkshopLook {
        /// How much fits into the picture, see [`View::width`](super::View::width).
        width: f32 = Ini("fWorkshopMenuItem3DCameraFOR:Interface", 53.0),
        /// How far away the glass is.
        away: f32 = Ini("fWorkshopMenuItemGlassPosition:Interface", 570.0),
        /// Where the light comes from, as the heading of a compass in degrees.
        sun_heading: f32 = Ini("fWorkshopDirectionalLightXYAngle:Interface", -80.0),
        /// How high it comes from, in degrees.
        sun_height: f32 = Ini("fWorkshopDirectionalLightZAngle:Interface", -20.0),
        /// How red it is.
        sun_red: f32 = Ini("fWorkshopDirectionalLightColorR:Interface", 0.7),
        /// How green it is.
        sun_green: f32 = Ini("fWorkshopDirectionalLightColorG:Interface", 0.7),
        /// How blue it is.
        sun_blue: f32 = Ini("fWorkshopDirectionalLightColorB:Interface", 0.65),
        /// How bright it is.
        sun_brightness: f32 = Ini("fWorkshopDirectionalLIghtDimmer:Interface", 3.0),
    }

    /// Where items are shown.
    pub struct Places {
        /// On the arm: to the right, as part of the screen.
        arm_right: f32 = Ini("fPipboy3DItemScreenPosX:Interface", 0.72),
        /// On the arm: down.
        arm_down: f32 = Ini("fPipboy3DItemScreenPosY:Interface", 0.35),
        /// On the arm: how large.
        arm_scale: f32 = Ini("fPipboy3DItemScreenScale:Interface", 0.6),
        /// In power armor: to the right, as part of the screen.
        cockpit_right: f32 = Ini("fPipboy3DItemScreenPosX:Interface", 0.7),
        /// In power armor: down.
        cockpit_down: f32 = Ini("fPipboy3DItemScreenPosY:Interface", 0.4),
        /// In power armor: how large.
        cockpit_scale: f32 = Ini("fPipboy3DItemScreenScale:Interface", 0.5),
        /// In a container: to the right, as part of the picture.
        container_right: f32 = Ini("fContainer3DItemScreenPosX:Interface", 0.5),
        /// In a container: down.
        container_down: f32 = Ini("fContainer3DItemScreenPosY:Interface", 0.35),
        /// At a workbench: to the right.
        bench_right: f32 = Ini("fExamine3DScreenPositionX:Interface", 0.5),
        /// At a workbench: down.
        bench_down: f32 = Ini("fExamine3DScreenPositionY:Interface", 0.35),
        /// At a workbench: how many times nearer than usual.
        bench_nearness: f32 = Ini("fWorkbenchItemScreenScale:Interface", 1.5),
        /// At a workbench, while one looks at it closely: to the right.
        inspected_right: f32 = Ini("fInspect3DScreenPositionX:Interface", 0.5),
        /// The same: down.
        inspected_down: f32 = Ini("fInspect3DScreenPositionY:Interface", 0.5),
        /// The same: how many times nearer than usual.
        inspected_nearness: f32 = Ini("fInspectItemScreenScale:Interface", 1.5),
    }
}
