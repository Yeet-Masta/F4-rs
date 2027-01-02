# 2-flash-scripts (draft, the machine can vanish)
```diff
diff --git a/core/src/avm2/globals/flash/display/display_object.rs b/core/src/avm2/globals/flash/display/display_object.rs
index 682d9ebb5..3bcb7aa20 100644
--- a/core/src/avm2/globals/flash/display/display_object.rs
+++ b/core/src/avm2/globals/flash/display/display_object.rs
@@ -22,6 +22,7 @@ use crate::context::UpdateContext;
 use crate::display_object::ExtendedBlendMode;
 use crate::display_object::{BoundsMode, DisplayObject, HitTestOptions, TDisplayObject};
 use crate::ecma_conversions::{f64_to_wrapping_i32, round_to_even};
+use crate::frame_lifecycle::FramePhase;
 use crate::string::AvmString;
 use crate::types::{Degrees, Percent};
 use crate::vminterface::Instantiator;
@@ -53,7 +54,10 @@ pub fn initialize_for_allocator<'gc>(
     // and consequently are observed to have their currentFrame lag one
     // frame behind objects placed by the timeline (even if they were
     // both placed in the same frame to begin with).
-    dobj.base().set_skip_next_enter_frame(true);
+    // In Scaleform, this does not hold for what the constructors of objects
+    // from the timeline create, as the frame has not ended yet.
+    let is_late = *context.frame_phase != FramePhase::Construct;
+    dobj.base().set_skip_next_enter_frame(is_late);
     dobj.on_construction_complete(context);
 
     obj
@@ -166,14 +170,15 @@ pub fn set_scale9grid<'gc>(
     let this = this.as_object().unwrap();
 
     if let Some(dobj) = this.as_display_object() {
-        // Even a null or refused grid stops the timeline from changing the object.
-        dobj.set_transformed_by_script(true);
-
+        // For Scaleform, a null grid does not stop the timeline from changing the object.
         let Some(rect) = args.try_get_object(0) else {
             dobj.set_scaling_grid(Rectangle::default());
             return Ok(Value::Undefined);
         };
 
+        // Even a refused grid does.
+        dobj.set_transformed_by_script(true);
+
         let [x, y, width, height] = [
             rectangle_slots::X,
             rectangle_slots::Y,
@@ -345,6 +350,9 @@ pub fn set_filters<'gc>(
     if let Some(dobj) = this.as_display_object() {
         let new_filters = args.try_get_object(0);
 
+        // For Scaleform, the timeline no longer moves an object with filters, also if there are none in the end.
+        dobj.set_transformed_by_script(true);
+
         if let Some(new_filters) = new_filters {
             if let Some(filters_storage) = new_filters.as_array_storage() {
                 let filter_class_object = activation.avm2().classes().bitmapfilter;
@@ -554,7 +562,7 @@ pub fn get_rotation<'gc>(
     let this = this.as_object().unwrap();
 
     if let Some(dobj) = this.as_display_object() {
-        return Ok(f64::from(dobj.rotation()).into());
+        return Ok(f64::from(dobj.unlimited_rotation()).into());
     }
 
     Ok(Value::Undefined)
diff --git a/core/src/avm2/globals/flash/display/movie_clip.rs b/core/src/avm2/globals/flash/display/movie_clip.rs
index faafe9aa6..84414e46d 100644
--- a/core/src/avm2/globals/flash/display/movie_clip.rs
+++ b/core/src/avm2/globals/flash/display/movie_clip.rs
@@ -407,9 +407,7 @@ pub fn goto_frame<'gc>(
     .unwrap_or(0) as i32;
 
     let frame = match frame_or_label.normalize() {
-        Value::Integer(i) => i + scene,
-        frame_or_label => {
-            let frame_or_label = frame_or_label.coerce_to_string(activation)?;
+        Value::String(frame_or_label) => {
             let frame = crate::avm2::value::string_to_int(&frame_or_label, 10, true);
             if !frame.is_nan() {
                 (frame as i32)
@@ -417,16 +415,18 @@ pub fn goto_frame<'gc>(
                     .wrapping_add(scene)
                     .saturating_add(1)
             } else {
-                // Scaleform reports nothing if there is no such frame.
+                // Scaleform goes to the last frame if there is none of this name.
                 let in_scene = scene_str.is_none_or(|scene| {
                     mc.frame_exists_within_scene(&frame_or_label, &scene, activation.context)
                 });
                 match mc.frame_label_to_number(&frame_or_label, activation.context) {
                     Some(frame) if in_scene => frame as i32,
-                    _ => return Ok(()),
+                    _ => mc.header_frames().into(),
                 }
             }
         }
+        // For Scaleform, only text can be a label.
+        frame => frame.coerce_to_i32(activation)?.wrapping_add(scene),
     };
 
     if frame == 0 && mc.is_executing_avm2_frame_script() {
diff --git a/core/src/avm2/globals/flash/text/text_field.rs b/core/src/avm2/globals/flash/text/text_field.rs
index afe76edc3..a70e8722d 100644
--- a/core/src/avm2/globals/flash/text/text_field.rs
+++ b/core/src/avm2/globals/flash/text/text_field.rs
@@ -10,7 +10,7 @@ use crate::avm2::value::Value;
 use crate::avm2::{ArrayObject, Avm2StrRepresentable, Error};
 use crate::display_object::{AutoSizeMode, EditText, TextSelection};
 use crate::html::TextFormat;
-use crate::string::AvmString;
+use crate::string::{AvmString, WStr, WString};
 use crate::{avm2_stub_getter, avm2_stub_setter};
 use ruffle_macros::istr;
 use swf::{Color, Point};
@@ -547,7 +547,7 @@ pub fn set_text<'gc>(
     {
         let text = args.get_string_non_null(activation, 0, "text")?;
 
-        this.set_text(&text, activation.context);
+        this.set_text(&with_returns(text), activation.context);
     }
 
     Ok(Value::Undefined)
@@ -722,6 +722,11 @@ pub fn set_word_wrap<'gc>(
     Ok(Value::Undefined)
 }
 
+/// Scaleform ends lines with carriage returns, whatever a script gives it.
+fn with_returns(text: AvmString<'_>) -> WString {
+    text.replace(b'\n', WStr::from_units(b"\r"))
+}
+
 pub fn append_text<'gc>(
     activation: &mut Activation<'_, 'gc>,
     this: Value<'gc>,
@@ -739,7 +744,7 @@ pub fn append_text<'gc>(
         this.replace_text(
             existing_length,
             existing_length,
-            &new_text,
+            &with_returns(new_text),
             activation.context,
         );
     }
@@ -843,7 +848,7 @@ pub fn replace_text<'gc>(
         this.replace_text(
             begin_index as usize,
             end_index as usize,
-            &value,
+            &with_returns(value),
             activation.context,
         );
     }
diff --git a/core/src/avm2/namespace.rs b/core/src/avm2/namespace.rs
index 7529ef77e..6a302645f 100644
--- a/core/src/avm2/namespace.rs
+++ b/core/src/avm2/namespace.rs
@@ -263,6 +263,15 @@ impl<'gc> Namespace<'gc> {
         matches!(self.0.as_deref(), Some(NamespaceData::Private(_)))
     }
 
+    /// Whether both are private and have the same name, which tells them apart
+    /// for Flash, but not for Scaleform.
+    pub fn is_same_private_name(self, other: Self) -> bool {
+        match (self.0.as_deref(), other.0.as_deref()) {
+            (Some(NamespaceData::Private(a)), Some(NamespaceData::Private(b))) => a == b,
+            _ => false,
+        }
+    }
+
     /// Whether this is for the protected names of a class, but not for static ones.
     pub fn is_protected(self) -> bool {
         matches!(self.0.as_deref(), Some(NamespaceData::Protected(_)))
diff --git a/core/src/avm2/property_map.rs b/core/src/avm2/property_map.rs
index 187c93741..a35bde727 100644
--- a/core/src/avm2/property_map.rs
+++ b/core/src/avm2/property_map.rs
@@ -112,6 +112,15 @@ impl<'gc, V> PropertyMap<'gc, V> {
             .any(|v| v.iter().any(|(n, _)| n.matches_ns(name.namespace())))
     }
 
+    /// All entries with this local name, in any namespace.
+    pub fn iter_local_name(
+        &self,
+        local_name: AvmString<'gc>,
+    ) -> impl Iterator<Item = (Namespace<'gc>, &V)> {
+        let bucket = self.0.get(&local_name).into_iter().flatten();
+        bucket.map(|(ns, v)| (*ns, v))
+    }
+
     pub fn iter(&self) -> impl Iterator<Item = (AvmString<'gc>, Namespace<'gc>, &V)> {
         self.0
             .iter()
diff --git a/core/src/avm2/vtable.rs b/core/src/avm2/vtable.rs
index 26cbab19e..ba6b66f07 100644
--- a/core/src/avm2/vtable.rs
+++ b/core/src/avm2/vtable.rs
@@ -530,6 +530,28 @@ impl<'gc> VTable<'gc> {
             }
         }
 
+        // For Scaleform, private namespaces of the same name are one, so that a
+        // private method of a class takes the place of that of its superclass.
+        for trait_data in defining_class_def.traits() {
+            let name = trait_data.name();
+            let part = |property: &Property| match (trait_data.kind(), property) {
+                (TraitKind::Method { .. }, Property::Method { disp_id }) => Some(*disp_id),
+                (TraitKind::Getter { .. }, Property::Virtual { get, .. }) => *get,
+                (TraitKind::Setter { .. }, Property::Virtual { set, .. }) => *set,
+                _ => None,
+            };
+            let Some(own) = resolved_traits.get(name).and_then(part) else {
+                continue;
+            };
+            for (namespace, property) in resolved_traits.iter_local_name(name.local_name()) {
+                if namespace.is_same_private_name(name.namespace())
+                    && let Some(hidden) = part(property)
+                {
+                    method_table[hidden] = method_table[own].clone();
+                }
+            }
+        }
+
         // Append the new slots to the slot table now.
         for slot in new_slots {
             if let Some(slot) = slot {
diff --git a/core/src/display_object.rs b/core/src/display_object.rs
index f87acee4e..a819828fe 100644
--- a/core/src/display_object.rs
+++ b/core/src/display_object.rs
@@ -532,6 +532,12 @@ impl<'gc> DisplayObjectBase<'gc> {
         }
     }
 
+    /// The rotation as it was set last, which can be more than a full turn.
+    fn unlimited_rotation(&self) -> Degrees {
+        self.cache_scale_rotation();
+        self.rotation.get()
+    }
+
     fn rotation(&self) -> Degrees {
         self.cache_scale_rotation();
         // Normalize into the range of [-180, 180].
@@ -1656,6 +1662,16 @@ pub trait TDisplayObject<'gc>:
         }
     }
 
+    /// The rotation in degrees this display object in local space, as it was set last.
+    /// Returned by the `rotation` ActionScript property, as Scaleform does not
+    /// limit it to half a turn to each side.
+    #[no_dynamic]
+    fn unlimited_rotation(self) -> Degrees {
+        let degrees = self.base().unlimited_rotation();
+        self.set_scale_rotation_cached();
+        degrees
+    }
+
     /// The rotation in degrees this display object in local space.
     /// Returned by the `_rotation`/`rotation` ActionScript properties.
     #[no_dynamic]
diff --git a/core/src/display_object/edit_text.rs b/core/src/display_object/edit_text.rs
index b1d1366f8..c99d4af42 100644
--- a/core/src/display_object/edit_text.rs
+++ b/core/src/display_object/edit_text.rs
@@ -322,7 +322,9 @@ impl<'gc> EditText<'gc> {
                 swf_movie.version(),
             )
         } else {
-            FormatSpans::from_text(text.into_owned(), default_format)
+            // Scaleform ends lines with carriage returns.
+            let text = text.replace(b'\n', WStr::from_units(b"\r"));
+            FormatSpans::from_text(text, default_format)
         };
 
         if swf_tag.is_password() {
@@ -3327,8 +3329,7 @@ impl<'gc> TInteractiveObject<'gc> for EditText<'gc> {
     }
 
     fn is_focusable_by_mouse(self, _context: &mut UpdateContext<'gc>) -> bool {
-        // Scaleform does not give the focus to text that one can only read.
-        self.is_editable() || (!self.movie().is_action_script_3() && self.is_selectable())
+        self.movie().is_action_script_3() || self.is_editable() || self.is_selectable()
     }
 
     fn is_highlightable(self, _context: &mut UpdateContext<'gc>) -> bool {
diff --git a/core/src/display_object/movie_clip.rs b/core/src/display_object/movie_clip.rs
index 9966c9a9f..5a81fae43 100644
--- a/core/src/display_object/movie_clip.rs
+++ b/core/src/display_object/movie_clip.rs
@@ -2683,7 +2683,10 @@ impl<'gc> TDisplayObject<'gc> for MovieClip<'gc> {
             }
         }
 
-        if *context.frame_phase == FramePhase::Construct {
+        if matches!(
+            *context.frame_phase,
+            FramePhase::Construct | FramePhase::Constructed
+        ) {
             // Check for frame-scripts before starting the frame-script phase,
             // to differentiate the pre-existing scripts from those introduced during frame-script phase.
             self.check_has_pending_script();
diff --git a/core/src/frame_lifecycle.rs b/core/src/frame_lifecycle.rs
index 560f0c77c..6330b8f3c 100644
--- a/core/src/frame_lifecycle.rs
+++ b/core/src/frame_lifecycle.rs
@@ -13,15 +13,15 @@
 
 use crate::avm2::{Avm2, EventObject};
 use crate::context::UpdateContext;
-use crate::display_object::{DisplayObject, MovieClip, TDisplayObject};
+use crate::display_object::{DisplayObject, MovieClip, TDisplayObject, TDisplayObjectContainer};
 use crate::loader::LoadManager;
 use crate::orphan_manager::OrphanManager;
 use tracing::instrument;
 
 /// Which phase of the frame we're currently in.
 ///
-/// AVM2 frames exist in one of four phases: `Enter`, `Construct`,
-/// `FrameScripts`, or `Exit`. An additional `Idle` phase covers rendering and
+/// AVM2 frames exist in one of five phases: `Enter`, `Construct`,
+/// `Constructed`, `FrameScripts`, or `Exit`. An additional `Idle` phase covers rendering and
 /// event processing.
 #[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
 pub enum FramePhase {
@@ -39,10 +39,12 @@ pub enum FramePhase {
     ///
     /// All `PlaceObject` tags should execute at this time.
     ///
-    /// Once we construct the frame, we fire `frameConstructed` on the
-    /// broadcast list.
     Construct,
 
+    /// All children are constructed, and we fire `frameConstructed` on the
+    /// broadcast list.
+    Constructed,
+
     /// We're running all queued frame scripts.
     ///
     /// Frame scripts are the AS3 equivalent of old-style `DoAction` tags. They
@@ -88,6 +90,8 @@ pub fn run_all_phases_avm2(context: &mut UpdateContext<'_>) {
         orphan.construct_frame(context);
     });
     stage.construct_frame(context);
+
+    *context.frame_phase = FramePhase::Constructed;
     broadcast_frame_constructed(context);
 
     *context.frame_phase = FramePhase::FrameScripts;
@@ -99,6 +103,8 @@ pub fn run_all_phases_avm2(context: &mut UpdateContext<'_>) {
 
     *context.frame_phase = FramePhase::Exit;
     broadcast_frame_exited(context);
+    // Scaleform does not do this when a clip goes to another frame.
+    LoadManager::run_exit_frame(context);
 
     // The correct time to run context3DCreated events seems to be here
     stage.check_requested_context3ds(context);
@@ -113,6 +119,23 @@ pub fn run_all_phases_avm2(context: &mut UpdateContext<'_>) {
     *context.frame_phase = FramePhase::Idle;
 }
 
+/// Lets all movie clips go on with the next `enterFrame`, also those that
+/// ActionScript created since the last one.
+///
+/// Scaleform looks at the whole stage for frame scripts when any clip goes to
+/// another frame, and this ends the first frame of new clips.
+fn end_first_frames<'gc>(context: &mut UpdateContext<'gc>) {
+    fn end_first_frame(dobj: DisplayObject<'_>) {
+        dobj.base().set_skip_next_enter_frame(false);
+        if let Some(container) = dobj.as_container() {
+            container.iter_render_list().for_each(end_first_frame);
+        }
+    }
+
+    OrphanManager::each_orphan_obj(context, |orphan, _| end_first_frame(orphan));
+    end_first_frame(context.stage.into());
+}
+
 /// Like `run_all_phases_avm2`, but specialized for the "nested frame" triggered
 /// by a goto. This is different enough to not be worth combining into a single
 /// method with extra parameters.
@@ -152,6 +175,9 @@ pub fn run_inner_goto_frame<'gc>(
         orphan.construct_frame(context);
     });
     stage.construct_frame(context);
+    end_first_frames(context);
+
+    *context.frame_phase = FramePhase::Constructed;
     broadcast_frame_constructed(context);
 
     *context.frame_phase = FramePhase::FrameScripts;
@@ -196,8 +222,6 @@ pub fn broadcast_frame_exited(context: &mut UpdateContext) {
     let exit_frame_evt = EventObject::bare_default_event(context, "exitFrame");
     let dobject_constr = context.avm2.classes().display_object;
     Avm2::broadcast_event(context, exit_frame_evt, dobject_constr);
-
-    LoadManager::run_exit_frame(context);
 }
 
 /// Empty the `context.frame_script_cleanup_queue` by running frame scripts for
@@ -226,7 +250,11 @@ pub fn catchup_display_object_to_frame<'gc>(
         FramePhase::Enter => {
             dobj.enter_frame(context);
         }
-        FramePhase::Construct | FramePhase::FrameScripts | FramePhase::Exit | FramePhase::Idle => {
+        FramePhase::Construct
+        | FramePhase::Constructed
+        | FramePhase::FrameScripts
+        | FramePhase::Exit
+        | FramePhase::Idle => {
             dobj.enter_frame(context);
             dobj.construct_frame(context);
         }
diff --git a/core/src/player.rs b/core/src/player.rs
index 19d0abfa8..445b70465 100644
--- a/core/src/player.rs
+++ b/core/src/player.rs
@@ -560,6 +560,11 @@ impl Player {
             return;
         }
 
+        if self.tick_mode == TickMode::Pictures {
+            self.tick_for_picture(dt);
+            return;
+        }
+
         self.frame_accumulator += dt;
         let frame_duration = self.frame_duration();
 
@@ -567,7 +572,7 @@ impl Player {
         // remainder at the frame boundary and alternate zero and two frames per refresh. Run a frame
         // due within half a tick (at most half a frame) now, so frames advance steadily.
         let early_frame_tolerance = match self.tick_mode {
-            TickMode::Scheduling => FloatDuration::ZERO,
+            TickMode::Scheduling | TickMode::Pictures => FloatDuration::ZERO,
             TickMode::ConstantRate => {
                 FloatDuration::from_millis((dt.min(frame_duration).as_millis() / 2.0).max(0.0))
             }
@@ -617,25 +622,75 @@ impl Player {
             self.frame_accumulator = FloatDuration::ZERO;
         }
 
-        // Adjust playback speed for next frame to stay in sync with timeline audio tracks ("stream" sounds).
-        let cur_frame_offset = self.frame_accumulator.as_millis();
-        let audio_skew = self.mutate_with_update_context(|context| {
-            context
-                .audio_manager
-                .audio_skew_time(context.audio, cur_frame_offset)
+        self.sync_frames_with_audio();
+
+        self.update_sockets();
+        self.update_net_connections();
+        self.update_workers();
+        self.update_timers(dt);
+        self.update(|context| {
+            StreamManager::tick(context, dt);
         });
-        self.frame_accumulator += FloatDuration::from_secs(audio_skew);
+        self.audio.tick();
+    }
+
+    /// The same for `TickMode::Pictures`.
+    fn tick_for_picture(&mut self, dt: FloatDuration) {
+        /// How many frames Scaleform runs in one of its steps, if it is behind.
+        const MAX_FRAMES: u32 = 3;
+
+        let is_loaded = self.mutate_with_update_context(|context| {
+            let root = context.stage.root_clip().and_then(|root| root.as_movie_clip());
+            root.is_none_or(|root| root.loaded_bytes() as i32 >= root.total_bytes())
+        });
+        // Other movies wait until the end of the step.
+        if !is_loaded && !self.preload_for_frame() {
+            return;
+        }
 
         self.update_sockets();
         self.update_net_connections();
         self.update_workers();
         self.update_timers(dt);
+
+        // Scaleform adds up time with 32 bits. Where the end of a step is the end of a frame, such as
+        // for each fourth of 24 frames a second, its errors decide whether the frame still runs.
+        let seconds = |time: FloatDuration| (time.as_millis() / 1000.0) as f32;
+        let frame_time = (1.0 / self.frame_rate) as f32;
+        let mut behind = seconds(self.frame_accumulator) + seconds(dt);
+        let mut frame = 0;
+        while frame < MAX_FRAMES && behind >= frame_time {
+            self.run_loaded_frame();
+            behind -= frame_time;
+            frame += 1;
+
+            if self.run_state == RunState::Stepping {
+                self.set_run_state(RunState::Suspended);
+                break;
+            }
+        }
+        self.time_offset = 0;
+        self.frame_accumulator = FloatDuration::from_secs(f64::from(behind));
+        self.preload_for_frame();
+        self.sync_frames_with_audio();
+
         self.update(|context| {
             StreamManager::tick(context, dt);
         });
         self.audio.tick();
     }
 
+    /// Adjust playback speed for next frame to stay in sync with timeline audio tracks ("stream" sounds).
+    fn sync_frames_with_audio(&mut self) {
+        let cur_frame_offset = self.frame_accumulator.as_millis();
+        let audio_skew = self.mutate_with_update_context(|context| {
+            context
+                .audio_manager
+                .audio_skew_time(context.audio, cur_frame_offset)
+        });
+        self.frame_accumulator += FloatDuration::from_secs(audio_skew);
+    }
+
     pub fn time_til_next_timer(&self) -> Option<f64> {
         self.time_til_next_timer
     }
@@ -2009,6 +2064,14 @@ impl Player {
 
     #[instrument(level = "debug", skip_all)]
     pub fn run_frame(&mut self) {
+        if self.preload_for_frame() {
+            self.run_loaded_frame();
+        }
+    }
+
+    /// Goes on with what is being loaded, for as long as a frame may take. Returns
+    /// whether a frame can run now.
+    fn preload_for_frame(&mut self) -> bool {
         let frame_time = self.frame_time(750_000_000.0);
         let frame_time = Duration::from_nanos(frame_time as u64);
         let (mut execution_limit, may_execute_while_streaming) = match self.load_behavior {
@@ -2022,12 +2085,11 @@ impl Player {
             ),
             LoadBehavior::Blocking => (ExecutionLimit::none(), false),
         };
-        let preload_finished = self.preload(&mut execution_limit);
-
-        if !preload_finished && !may_execute_while_streaming {
-            return;
-        }
+        self.preload(&mut execution_limit) || may_execute_while_streaming
+    }
 
+    /// Runs a frame without loading anything.
+    fn run_loaded_frame(&mut self) {
         self.update(|context| {
             // TODO: Is this order correct?
             run_all_phases_avm2(context);
@@ -3381,6 +3443,12 @@ pub enum TickMode {
 
     /// The frontend ticks at a constant rate, e.g. on every display refresh.
     ConstantRate,
+
+    /// The frontend ticks once for each picture that it draws, however long that
+    /// took, as games do with Scaleform: timers run before frames, no frame is
+    /// left out because others were slow, and movies that are loaded begin after
+    /// the frames.
+    Pictures,
 }
 
 #[cfg(test)]
diff --git a/core/src/timer.rs b/core/src/timer.rs
index 95d695dc9..7b894fd25 100644
--- a/core/src/timer.rs
+++ b/core/src/timer.rs
@@ -81,10 +81,13 @@ impl<'gc> Timers<'gc> {
     pub fn get_timer(&mut self) -> Duration {
         match &mut self.clock {
             Clock::Real { start_time } => Instant::now().duration_since(*start_time),
-            Clock::Ticks { read_time } => {
-                *read_time += Duration::from_micros(1);
+            Clock::Ticks { reads } => {
+                /// Scripts that read it less often between two ticks do not wait for it to change.
+                const READS_BEFORE_WAITING: u64 = 1000;
 
-                (self.current_time - TimerTimestamp::ZERO) + *read_time
+                *reads += 1;
+                let waited = Duration::from_micros(reads.saturating_sub(READS_BEFORE_WAITING));
+                (self.current_time - TimerTimestamp::ZERO) + waited
             }
         }
     }
@@ -92,6 +95,10 @@ impl<'gc> Timers<'gc> {
     /// Ticks all timers and runs necessary callbacks.
     pub fn update_timers(context: &mut UpdateContext<'gc>, dt: FloatDuration) -> Option<f64> {
         context.timers.current_time += dt.to_std();
+        if let Clock::Ticks { reads } = &mut context.timers.clock {
+            // What reads pretended to take is a part of this time.
+            *reads = 0;
+        }
 
         if context.timers.is_empty() {
             return None;
@@ -274,9 +281,7 @@ impl<'gc> Timers<'gc> {
                 TimerClock::Real => Clock::Real {
                     start_time: Instant::now(),
                 },
-                TimerClock::Ticks => Clock::Ticks {
-                    read_time: Duration::ZERO,
-                },
+                TimerClock::Ticks => Clock::Ticks { reads: 0 },
             },
         }
     }
@@ -412,8 +417,9 @@ pub enum TimerClock {
     /// The real time.
     Real,
 
-    /// The time that the player has been ticked for, plus a microsecond for
-    /// each read, so that busy loops waiting for it to change end.
+    /// The time that the player has been ticked for. After a thousand reads
+    /// without a tick, each of them adds a microsecond, so that busy loops
+    /// waiting for it to change end.
     Ticks,
 }
 
@@ -425,8 +431,8 @@ enum Clock {
     },
 
     Ticks {
-        /// The time that reads of `getTimer()` pretend to have taken.
-        read_time: Duration,
+        /// How often `getTimer()` was read since the last tick.
+        reads: u64,
     },
 }
 
```
