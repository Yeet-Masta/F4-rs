# 2-flash-scripts (draft, the machine can vanish)
```diff
diff --git a/core/src/avm2/globals/flash/display/display_object.rs b/core/src/avm2/globals/flash/display/display_object.rs
index 682d9ebb5..669c31fc8 100644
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
index 560f0c77c..b64b740a3 100644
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
@@ -113,6 +117,23 @@ pub fn run_all_phases_avm2(context: &mut UpdateContext<'_>) {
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
@@ -152,6 +173,9 @@ pub fn run_inner_goto_frame<'gc>(
         orphan.construct_frame(context);
     });
     stage.construct_frame(context);
+    end_first_frames(context);
+
+    *context.frame_phase = FramePhase::Constructed;
     broadcast_frame_constructed(context);
 
     *context.frame_phase = FramePhase::FrameScripts;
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
index 19d0abfa8..e6dddf058 100644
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
@@ -617,25 +622,65 @@ impl Player {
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
+            self.run_frame();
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
@@ -3381,6 +3426,11 @@ pub enum TickMode {
 
     /// The frontend ticks at a constant rate, e.g. on every display refresh.
     ConstantRate,
+
+    /// The frontend ticks once for each picture that it draws, however long that
+    /// took, as games do with Scaleform: timers run before frames, and no frame
+    /// is left out because others were slow.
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
