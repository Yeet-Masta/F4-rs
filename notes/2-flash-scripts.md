# 2-flash-scripts (draft, the machine can vanish)
```diff
diff --git a/core/src/avm2/globals/flash/display/display_object.rs b/core/src/avm2/globals/flash/display/display_object.rs
index 682d9ebb5..54745d874 100644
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
@@ -119,8 +123,11 @@ pub fn set_height<'gc>(
 
     if let Some(dobj) = this.as_display_object() {
         let new_height = args.get_f64(0);
-        if new_height >= 0.0 {
-            dobj.set_height(activation.context, new_height);
+        // Scaleform takes a negative size for a positive one, and nothing is mirrored any more then.
+        if !new_height.is_nan() {
+            dobj.set_scale_x(Percent::from_unit(dobj.scale_x().unit().abs()));
+            dobj.set_scale_y(Percent::from_unit(dobj.scale_y().unit().abs()));
+            dobj.set_height(activation.context, new_height.abs());
         }
     }
 
@@ -166,14 +173,15 @@ pub fn set_scale9grid<'gc>(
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
@@ -273,8 +281,11 @@ pub fn set_width<'gc>(
 
     if let Some(dobj) = this.as_display_object() {
         let new_width = args.get_f64(0);
-        if new_width >= 0.0 {
-            dobj.set_width(activation.context, new_width);
+        // Scaleform takes a negative size for a positive one, and nothing is mirrored any more then.
+        if !new_width.is_nan() {
+            dobj.set_scale_x(Percent::from_unit(dobj.scale_x().unit().abs()));
+            dobj.set_scale_y(Percent::from_unit(dobj.scale_y().unit().abs()));
+            dobj.set_width(activation.context, new_width.abs());
         }
     }
 
@@ -345,6 +356,9 @@ pub fn set_filters<'gc>(
     if let Some(dobj) = this.as_display_object() {
         let new_filters = args.try_get_object(0);
 
+        // For Scaleform, the timeline no longer moves an object with filters, also if there are none in the end.
+        dobj.set_transformed_by_script(true);
+
         if let Some(new_filters) = new_filters {
             if let Some(filters_storage) = new_filters.as_array_storage() {
                 let filter_class_object = activation.avm2().classes().bitmapfilter;
@@ -387,6 +401,13 @@ pub fn get_x<'gc>(
     Ok(Value::Undefined)
 }
 
+/// Scaleform puts things at the twip to the left or above, also below zero, and texts at the next one.
+fn place_of(object: DisplayObject<'_>, pixels: f64) -> Twips {
+    let twips = pixels * f64::from(Twips::TWIPS_PER_PIXEL);
+    let is_text = object.as_edit_text().is_some();
+    Twips::new(if is_text { twips.round() } else { twips.floor() } as i32)
+}
+
 /// Implements `x`'s setter.
 pub fn set_x<'gc>(
     _activation: &mut Activation<'_, 'gc>,
@@ -401,7 +422,7 @@ pub fn set_x<'gc>(
         if x.is_nan() {
             return Ok(Value::Undefined);
         }
-        dobj.set_x(Twips::from_pixels(x));
+        dobj.set_x(place_of(dobj, x));
     }
 
     Ok(Value::Undefined)
@@ -436,7 +457,7 @@ pub fn set_y<'gc>(
         if y.is_nan() {
             return Ok(Value::Undefined);
         }
-        dobj.set_y(Twips::from_pixels(y));
+        dobj.set_y(place_of(dobj, y));
     }
 
     Ok(Value::Undefined)
@@ -554,7 +575,7 @@ pub fn get_rotation<'gc>(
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
diff --git a/core/src/avm2/object/event_object.rs b/core/src/avm2/object/event_object.rs
index 0e6f47c5c..51645fbdd 100644
--- a/core/src/avm2/object/event_object.rs
+++ b/core/src/avm2/object/event_object.rs
@@ -3,6 +3,7 @@
 use crate::avm2::Error;
 use crate::avm2::activation::Activation;
 use crate::avm2::events::Event;
+use crate::avm2::function::FunctionArgs;
 use crate::avm2::object::script_object::ScriptObjectData;
 use crate::avm2::object::{ClassObject, Object, ScriptObject, TObject};
 use crate::avm2::value::Value;
@@ -122,10 +123,12 @@ impl<'gc> EventObject<'gc> {
         let local = target.local_mouse_position(activation.context);
 
         let mouse_event_cls = activation.avm2().classes().mouseevent;
-        Self::from_class_and_args(
-            activation,
-            mouse_event_cls,
-            &[
+        let object = Self::extended_mouse_event(activation, target).unwrap_or_else(|| {
+            event_allocator(mouse_event_cls, activation).expect("events can always be made")
+        });
+        let init_result = mouse_event_cls.call_init(
+            object.into(),
+            FunctionArgs::from_slice(&[
                 event_type.into(),
                 // bubbles
                 bubbles.into(),
@@ -153,8 +156,41 @@ impl<'gc> EventObject<'gc> {
                 activation.context.input.is_key_down(button.into()).into(),
                 // delta
                 delta.into(),
-            ],
-        )
+            ]),
+            activation,
+        );
+        // We don't expect Event classes to error in their constructors
+        init_result.unwrap();
+        object.as_event_object().unwrap()
+    }
+
+    /// Scaleform makes events of its own class `MouseEventEx` for the mouse once a movie has set `Extensions.enabled`.
+    /// Movies bring empty classes of both names along. This is the class as `target` has it, without its constructor,
+    /// which would only take the name of the event.
+    fn extended_mouse_event(
+        activation: &mut Activation<'_, 'gc>,
+        target: DisplayObject<'gc>,
+    ) -> Option<Object<'gc>> {
+        let library = activation
+            .context
+            .library
+            .library_for_movie(target.movie())?;
+        let domain = library.try_avm2_domain()?;
+        let mut class = |name| {
+            // Most movies have neither.
+            let name = AvmString::new_utf8(activation.gc(), name);
+            let class = domain.get_defined_value_handling_vector(activation, name);
+            class.ok()?.as_object()?.as_class_object()
+        };
+        let extended = class("scaleform.gfx.MouseEventEx")?;
+        let settings = Value::from(class("scaleform.gfx.Extensions")?);
+        let is_enabled = settings
+            .get_public_property(istr!("enabled"), activation)
+            .ok()?;
+        if !is_enabled.coerce_to_boolean() {
+            return None;
+        }
+        event_allocator(extended, activation).ok()
     }
 
     pub fn mouse_event_down(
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
diff --git a/core/src/context.rs b/core/src/context.rs
index 3583c3852..93a154861 100644
--- a/core/src/context.rs
+++ b/core/src/context.rs
@@ -28,7 +28,7 @@ use crate::focus_tracker::FocusTracker;
 use crate::frame_lifecycle::FramePhase;
 use crate::input::InputManager;
 use crate::library::Library;
-use crate::loader::LoadManager;
+use crate::loader::{LoadBehavior, LoadManager};
 use crate::local_connection::LocalConnections;
 use crate::net_connection::NetConnections;
 use crate::orphan_manager::OrphanManager;
@@ -193,6 +193,9 @@ pub struct UpdateContext<'gc> {
     /// The instant at which the current update started.
     pub update_start: Instant,
 
+    /// How movies are loaded.
+    pub load_behavior: LoadBehavior,
+
     /// The maximum amount of time that can be called before a `Error::ExecutionTimeout`
     /// is raised. This defaults to 15 seconds but can be changed.
     pub max_execution_duration: Duration,
diff --git a/core/src/display_object.rs b/core/src/display_object.rs
index f87acee4e..f38afc2f7 100644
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
@@ -1577,26 +1583,11 @@ pub trait TDisplayObject<'gc>:
     /// This matches Flash's behavior for `mouseX`/`mouseY` on an object with zero scale.
     #[no_dynamic]
     fn local_mouse_position(self, context: &UpdateContext<'gc>) -> Point<Twips> {
-        let stage = context.stage;
-        let pixel_ratio = stage.view_matrix().a;
-        let virtual_to_device = Matrix::scale(pixel_ratio, pixel_ratio);
-
-        // Get mouse pos in global device pixels
-        let global_twips = *context.mouse_position;
-        let global_device_twips = virtual_to_device * global_twips;
-        let global_device_pixels = Matrix::TWIPS_TO_PIXELS * global_device_twips;
-
-        // Make transformation matrix
-        let local_twips_to_global_twips = self.local_to_global_matrix();
-        let twips_to_device_pixels = virtual_to_device * Matrix::TWIPS_TO_PIXELS;
-        let local_twips_to_global_device_pixels =
-            twips_to_device_pixels * local_twips_to_global_twips;
-        let global_device_pixels_to_local_twips = local_twips_to_global_device_pixels
+        // The mouse can be between two pixels.
+        self.local_to_global_matrix()
             .inverse()
-            .unwrap_or(Matrix::IDENTITY);
-
-        // Get local mouse position in twips
-        global_device_pixels_to_local_twips * global_device_pixels
+            .unwrap_or(Matrix::TWIPS_TO_PIXELS)
+            * *context.mouse_position
     }
 
     /// The `x` position in pixels of this display object in local space.
@@ -1656,6 +1647,16 @@ pub trait TDisplayObject<'gc>:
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
@@ -1954,7 +1955,10 @@ pub trait TDisplayObject<'gc>:
         let parent_removed = had_parent && parent.is_none();
 
         if parent_removed {
-            if let Some(int) = self.as_interactive() {
+            // In ActionScript 3, Scaleform keeps it until its next step.
+            if !self.movie().is_action_script_3()
+                && let Some(int) = self.as_interactive()
+            {
                 int.drop_focus(context);
             }
 
@@ -2211,8 +2215,11 @@ pub trait TDisplayObject<'gc>:
             parent.invalidate_cached_bitmap();
         }
 
-        if !value && let Some(int) = self.as_interactive() {
-            // The focus is dropped when it's made invisible.
+        if !value
+            && !self.movie().is_action_script_3()
+            && let Some(int) = self.as_interactive()
+        {
+            // The focus is dropped when it's made invisible. In ActionScript 3, Scaleform keeps it.
             int.drop_focus(context);
         }
     }
diff --git a/core/src/display_object/edit_text.rs b/core/src/display_object/edit_text.rs
index b1d1366f8..f261fef95 100644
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
@@ -2589,12 +2591,6 @@ impl<'gc> EditText<'gc> {
         let layout = self.0.layout.borrow();
 
         let line_index = layout.find_line_index_by_position(position)?;
-        if line_index + 1 < self.scroll() {
-            // Return null for lines above the viewport.
-            // TODO It also should return null for lines below the viewport,
-            //      but the logic is not trivial.
-            return None;
-        }
 
         let line = layout.lines().get(line_index)?;
         // Scaleform gives the place within the line, and not where the line or the field begins.
@@ -2611,11 +2607,12 @@ impl<'gc> EditText<'gc> {
         // Scaleform leaves the vertical alignment out.
         let bounds = Matrix::translate(Twips::ZERO, -self.0.text_top.get()) * bounds;
 
-        // FP does not apply hscroll to char boundaries, so just revert it.
-        // TODO Check if that's fixed in versions newer than 32.
-        let bounds =
-            Matrix::translate(Twips::from_pixels(self.0.hscroll.get()), Twips::ZERO) * bounds;
-        Some(bounds)
+        // And it does not care how far the text is scrolled.
+        let scrolled = Point::new(
+            Twips::from_pixels(self.0.hscroll.get()),
+            self.0.vertical_scroll_offset(),
+        );
+        Some(Matrix::translate(scrolled.x, scrolled.y) * bounds)
     }
 
     fn execute_avm1_asfunction(
@@ -3327,8 +3324,7 @@ impl<'gc> TInteractiveObject<'gc> for EditText<'gc> {
     }
 
     fn is_focusable_by_mouse(self, _context: &mut UpdateContext<'gc>) -> bool {
-        // Scaleform does not give the focus to text that one can only read.
-        self.is_editable() || (!self.movie().is_action_script_3() && self.is_selectable())
+        self.movie().is_action_script_3() || self.is_editable() || self.is_selectable()
     }
 
     fn is_highlightable(self, _context: &mut UpdateContext<'gc>) -> bool {
diff --git a/core/src/display_object/interactive.rs b/core/src/display_object/interactive.rs
index edd918d60..504c6da8f 100644
--- a/core/src/display_object/interactive.rs
+++ b/core/src/display_object/interactive.rs
@@ -437,22 +437,18 @@ pub trait TInteractiveObject<'gc>:
 
                 Avm2::dispatch_event(activation.context, avm2_event, target).into()
             }
-            ClipEvent::ReleaseOutside => {
-                let string_release_outside = istr!("releaseOutside");
-
-                let avm2_event = Avm2EventObject::mouse_event(
+            // Scaleform rolls out before the mouse is out, other than Flash, and tells nobody of a button that was let
+            // go outside. While a button is held, objects are rolled over and out of as well, so that what drags say
+            // in addition is for buttons only.
+            ClipEvent::RollOut { to } => {
+                let string_roll_out = istr!("rollOut");
+                let mut handled = dispatch_roll_events(
                     &mut activation,
-                    string_release_outside,
+                    string_roll_out,
                     self.as_displayobject(),
-                    None,
-                    0,
-                    true,
-                    MouseButton::Left,
+                    to,
                 );
 
-                Avm2::dispatch_event(activation.context, avm2_event, target).into()
-            }
-            ClipEvent::RollOut { to } | ClipEvent::DragOut { to } => {
                 let string_mouse_out = istr!("mouseOut");
 
                 let avm2_event = Avm2EventObject::mouse_event(
@@ -465,19 +461,11 @@ pub trait TInteractiveObject<'gc>:
                     MouseButton::Left,
                 );
 
-                let mut handled = Avm2::dispatch_event(activation.context, avm2_event, target);
-
-                let string_roll_out = istr!("rollOut");
-                handled = dispatch_roll_events(
-                    &mut activation,
-                    string_roll_out,
-                    self.as_displayobject(),
-                    to,
-                ) || handled;
+                handled = Avm2::dispatch_event(activation.context, avm2_event, target) || handled;
 
                 handled.into()
             }
-            ClipEvent::RollOver { from } | ClipEvent::DragOver { from } => {
+            ClipEvent::RollOver { from } => {
                 let string_roll_over = istr!("rollOver");
                 let mut handled = dispatch_roll_events(
                     &mut activation,
diff --git a/core/src/display_object/movie_clip.rs b/core/src/display_object/movie_clip.rs
index 9966c9a9f..82f249eb8 100644
--- a/core/src/display_object/movie_clip.rs
+++ b/core/src/display_object/movie_clip.rs
@@ -187,6 +187,9 @@ pub struct MovieClipData<'gc> {
     /// A DisplayObject (doesn't need to be visible) to use for hit tests instead of this clip.
     hit_area: Lock<Option<DisplayObject<'gc>>>,
 
+    /// The clip that this one is the hit area of.
+    hit_area_of: Lock<Option<MovieClip<'gc>>>,
+
     /// List of tags queued up for the current frame.
     queued_tags: RefCell<HashMap<Depth, QueuedTagList>>,
 
@@ -267,6 +270,7 @@ impl<'gc> MovieClipData<'gc> {
             drop_target: Lock::new(None),
             queued_tags: Default::default(),
             hit_area: Lock::new(None),
+            hit_area_of: Lock::new(None),
             attached_audio: Lock::new(None),
             next_avm1_clip: Lock::new(None),
         }
@@ -2298,7 +2302,18 @@ impl<'gc> MovieClip<'gc> {
     }
 
     pub fn set_hit_area(self, mc: &Mutation<'gc>, hit_area: Option<DisplayObject<'gc>>) {
+        let holder_of = |area: DisplayObject<'gc>, holder| {
+            if let Some(area) = area.as_movie_clip() {
+                unlock!(Gc::write(mc, area.0), MovieClipData, hit_area_of).set(holder);
+            }
+        };
+        if let Some(old) = self.hit_area() {
+            holder_of(old, None);
+        }
         unlock!(Gc::write(mc, self.0), MovieClipData, hit_area).set(hit_area);
+        if let Some(new) = hit_area {
+            holder_of(new, Some(self));
+        }
     }
 
     /// Resolve the AVM1 `hitArea` property for mouse picking, if set.
@@ -2683,7 +2698,10 @@ impl<'gc> TDisplayObject<'gc> for MovieClip<'gc> {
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
@@ -3171,7 +3189,9 @@ impl<'gc> TInteractiveObject<'gc> for MovieClip<'gc> {
             return Avm2MousePick::Miss;
         }
 
-        if self.visible() {
+        // A hit area is found at its own place among the others, hidden or not, and stands for the clip that has it.
+        let holder = self.0.hit_area_of.get();
+        if self.visible() || holder.is_some() {
             let this: InteractiveObject<'gc> = self.into();
             let Some(local_matrix) = self.global_to_local_matrix() else {
                 return Avm2MousePick::Miss;
@@ -3192,6 +3212,21 @@ impl<'gc> TInteractiveObject<'gc> for MovieClip<'gc> {
                 return Avm2MousePick::Miss;
             }
 
+            if let Some(holder) = holder {
+                return if !self.hit_test_shape(context, point, HitTestOptions::SKIP_MASK) {
+                    Avm2MousePick::Miss
+                } else if holder.mouse_enabled() {
+                    Avm2MousePick::Hit(holder.into())
+                } else {
+                    Avm2MousePick::PropagateToParent
+                };
+            }
+
+            // What the clip itself draws does not count then, but the clips in it do.
+            let has_hit_area = self
+                .hit_area()
+                .is_some_and(|area| area.is_on_stage(context));
+
             // Maybe we could skip recursing down at all if !world_bounds.contains(point),
             // but a child button can have an invisible hit area outside the parent's bounds.
             let mut options = HitTestOptions::SKIP_INVISIBLE;
@@ -3224,7 +3259,7 @@ impl<'gc> TInteractiveObject<'gc> for MovieClip<'gc> {
             let non_interactive = self
                 .iter_render_list()
                 .rev()
-                .filter(|child| child.as_interactive().is_none());
+                .filter(|child| !has_hit_area && child.as_interactive().is_none());
 
             for child in interactive.into_iter().chain(non_interactive) {
                 // Mask children are not clickable
@@ -3296,7 +3331,8 @@ impl<'gc> TInteractiveObject<'gc> for MovieClip<'gc> {
             }
 
             // Check drawing, because this selects the current clip, it must have mouse enabled
-            if self.world_bounds(BoundsMode::Engine).contains(point)
+            if !has_hit_area
+                && self.world_bounds(BoundsMode::Engine).contains(point)
                 && let Some(drawing) = self.drawing()
                 && drawing.hit_test(local_matrix * point, &local_matrix)
             {
diff --git a/core/src/focus_tracker.rs b/core/src/focus_tracker.rs
index 02b5888bb..f5830926b 100644
--- a/core/src/focus_tracker.rs
+++ b/core/src/focus_tracker.rs
@@ -97,6 +97,16 @@ impl<'gc> FocusTracker<'gc> {
         self.set_internal(None, context, true);
     }
 
+    /// Takes the focus from something that is no longer on the stage.
+    pub fn drop_removed(&self, context: &mut UpdateContext<'gc>) {
+        if let Some(focus) = self.0.focus.get()
+            && focus.as_displayobject().movie().is_action_script_3()
+            && !focus.as_displayobject().is_on_stage(context)
+        {
+            self.set(None, context);
+        }
+    }
+
     /// Set the focus and acknowledge that this change was caused by a pointer device.
     pub fn set_by_mouse(
         &self,
diff --git a/core/src/font.rs b/core/src/font.rs
index c2c4a27fc..832ba1663 100644
--- a/core/src/font.rs
+++ b/core/src/font.rs
@@ -283,14 +283,16 @@ impl FontMetrics {
     #[must_use]
     pub fn ascent(&self, height: Twips) -> Twips {
         let scale = height.get() as f32 / self.scale;
-        Twips::new((self.ascent as f32 * scale) as i32)
+        Twips::new((self.ascent as f32 * scale).round() as i32)
     }
 
     /// Get the descent from the baseline to the bottom of the glyph at a given height.
     #[must_use]
     pub fn descent(&self, height: Twips) -> Twips {
         let scale = height.get() as f32 / self.scale;
-        Twips::new((self.descent as f32 * scale) as i32)
+        // The height of both is rounded as a whole.
+        let height_of_both = ((self.ascent + self.descent) as f32 * scale).round();
+        Twips::new(height_of_both as i32) - self.ascent(height)
     }
 
     /// Return the leading for this font at a given height.
@@ -298,7 +300,7 @@ impl FontMetrics {
     #[must_use]
     pub fn leading(&self, height: Twips) -> Twips {
         let scale = height.get() as f32 / self.scale;
-        Twips::new((self.leading as f32 * scale) as i32)
+        Twips::new((self.leading as f32 * scale).round() as i32)
     }
 }
 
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
diff --git a/core/src/loader.rs b/core/src/loader.rs
index 80fc363ec..c0a147de3 100644
--- a/core/src/loader.rs
+++ b/core/src/loader.rs
@@ -1847,13 +1847,14 @@ impl<'gc> MovieLoader<'gc> {
 
                 // NOTE: Certain tests specifically expect small files to preload immediately
                 if !from_bytes {
-                    MovieLoader::preload_tick(
-                        handle,
-                        uc,
-                        &mut ExecutionLimit::with_max_ops_and_time(10000, Duration::from_millis(1)),
-                        status,
-                        redirected,
-                    )?;
+                    let mut limit = match uc.load_behavior {
+                        LoadBehavior::Streaming | LoadBehavior::Delayed => {
+                            ExecutionLimit::with_max_ops_and_time(10000, Duration::from_millis(1))
+                        }
+                        // The order in which movies are complete does not depend on how busy the machine is.
+                        LoadBehavior::Blocking => ExecutionLimit::none(),
+                    };
+                    MovieLoader::preload_tick(handle, uc, &mut limit, status, redirected)?;
                 };
 
                 return Ok(());
diff --git a/core/src/player.rs b/core/src/player.rs
index 19d0abfa8..e4cff8b6c 100644
--- a/core/src/player.rs
+++ b/core/src/player.rs
@@ -341,6 +341,9 @@ pub struct Player {
 
     tick_mode: TickMode,
 
+    /// What `TickMode::Pictures` handles in its next tick.
+    waiting_events: Vec<PlayerEvent>,
+
     run_state: RunState,
     needs_render: bool,
 
@@ -560,6 +563,16 @@ impl Player {
             return;
         }
 
+        self.mutate_with_update_context(|context| {
+            let tracker = context.focus_tracker;
+            tracker.drop_removed(context);
+        });
+
+        if self.tick_mode == TickMode::Pictures {
+            self.tick_for_picture(dt);
+            return;
+        }
+
         self.frame_accumulator += dt;
         let frame_duration = self.frame_duration();
 
@@ -567,7 +580,7 @@ impl Player {
         // remainder at the frame boundary and alternate zero and two frames per refresh. Run a frame
         // due within half a tick (at most half a frame) now, so frames advance steadily.
         let early_frame_tolerance = match self.tick_mode {
-            TickMode::Scheduling => FloatDuration::ZERO,
+            TickMode::Scheduling | TickMode::Pictures => FloatDuration::ZERO,
             TickMode::ConstantRate => {
                 FloatDuration::from_millis((dt.min(frame_duration).as_millis() / 2.0).max(0.0))
             }
@@ -617,25 +630,81 @@ impl Player {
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
+            let root = context
+                .stage
+                .root_clip()
+                .and_then(|root| root.as_movie_clip());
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
+        for event in std::mem::take(&mut self.waiting_events) {
+            self.handle_event(event);
+        }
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
@@ -1068,6 +1137,12 @@ impl Player {
         })
     }
 
+    /// The same as [`Self::handle_event`], but in the next tick of `TickMode::Pictures`: after the
+    /// timers and before the frames, as Scaleform does it.
+    pub fn handle_event_in_tick(&mut self, event: PlayerEvent) {
+        self.waiting_events.push(event);
+    }
+
     /// Handle an event sent into the player from the external windowing system
     /// or an HTML element.
     pub fn handle_event(&mut self, event: PlayerEvent) -> bool {
@@ -1523,7 +1598,9 @@ impl Player {
         let needs_render = self.mutate_with_update_context(|context| {
             // Objects may be hovered using Tab,
             // skip mouse hover when it's not necessary.
-            let mut skip_mouse_hover = !is_mouse_moved
+            // In ActionScript 3, Scaleform also notices what comes under a mouse that does not move.
+            let mut skip_mouse_hover = !context.stage.movie().is_action_script_3()
+                && !is_mouse_moved
                 && changed_mouse_buttons.is_empty()
                 && context.mouse_data.hovered.is_some();
 
@@ -1828,12 +1905,15 @@ impl Player {
                             // The new object is rolled over immediately.
                             if let Some(over_object) = context.mouse_data.hovered {
                                 new_cursor = over_object.mouse_cursor(context);
-                                events.push((
-                                    over_object,
-                                    ClipEvent::RollOver {
-                                        from: cur_over_object,
-                                    },
-                                ));
+                                // In ActionScript 3, this has happened while the button was held.
+                                if !context.stage.movie().is_action_script_3() {
+                                    events.push((
+                                        over_object,
+                                        ClipEvent::RollOver {
+                                            from: cur_over_object,
+                                        },
+                                    ));
+                                }
                             } else {
                                 new_cursor = MouseCursor::Arrow;
                             }
@@ -2009,6 +2089,14 @@ impl Player {
 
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
@@ -2022,12 +2110,11 @@ impl Player {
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
@@ -2338,6 +2425,7 @@ impl Player {
                 avm2,
                 external_interface,
                 update_start: Instant::now(),
+                load_behavior: this.load_behavior,
                 max_execution_duration: this.max_execution_duration,
                 focus_tracker: stage.focus_tracker(),
                 times_get_time_called: 0,
@@ -3140,6 +3228,7 @@ impl PlayerBuilder {
                 player_mode: self.player_mode,
                 platform: self.platform,
                 tick_mode: self.tick_mode,
+                waiting_events: Vec::new(),
                 run_state: if self.autoplay {
                     RunState::Playing
                 } else {
@@ -3381,6 +3470,12 @@ pub enum TickMode {
 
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
