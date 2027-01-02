# 2-flash-scripts (draft, the machine can vanish)
```diff
diff --git a/core/src/avm2/globals/flash/display/Loader.as b/core/src/avm2/globals/flash/display/Loader.as
index 2c9bae161..13b35714e 100644
--- a/core/src/avm2/globals/flash/display/Loader.as
+++ b/core/src/avm2/globals/flash/display/Loader.as
@@ -1,5 +1,4 @@
 package flash.display {
-    import __ruffle__.stub_method;
 
     import flash.display.LoaderInfo;
     import flash.display.DisplayObject;
@@ -32,9 +31,7 @@ package flash.display {
         [API("662")]
         public native function unloadAndStop(gc:Boolean = true):void;
 
-        public function close():void {
-            stub_method("flash.display.Loader", "close");
-        }
+        public native function close():void;
 
         override public function addChild(child:DisplayObject):DisplayObject {
             throw new IllegalOperationError("Error #2069: The Loader class does not implement this method.", 2069);
diff --git a/core/src/avm2/globals/flash/display/display_object.rs b/core/src/avm2/globals/flash/display/display_object.rs
index 682d9ebb5..4603bc3d9 100644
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
@@ -387,6 +401,17 @@ pub fn get_x<'gc>(
     Ok(Value::Undefined)
 }
 
+/// Scaleform puts things at the twip to the left or above, also below zero, and texts at the next one.
+fn place_of(object: DisplayObject<'_>, pixels: f64) -> Twips {
+    let twips = pixels * f64::from(Twips::TWIPS_PER_PIXEL);
+    let is_text = object.as_edit_text().is_some();
+    Twips::new(if is_text {
+        twips.round()
+    } else {
+        twips.floor()
+    } as i32)
+}
+
 /// Implements `x`'s setter.
 pub fn set_x<'gc>(
     _activation: &mut Activation<'_, 'gc>,
@@ -401,7 +426,7 @@ pub fn set_x<'gc>(
         if x.is_nan() {
             return Ok(Value::Undefined);
         }
-        dobj.set_x(Twips::from_pixels(x));
+        dobj.set_x(place_of(dobj, x));
     }
 
     Ok(Value::Undefined)
@@ -436,7 +461,7 @@ pub fn set_y<'gc>(
         if y.is_nan() {
             return Ok(Value::Undefined);
         }
-        dobj.set_y(Twips::from_pixels(y));
+        dobj.set_y(place_of(dobj, y));
     }
 
     Ok(Value::Undefined)
@@ -554,7 +579,7 @@ pub fn get_rotation<'gc>(
     let this = this.as_object().unwrap();
 
     if let Some(dobj) = this.as_display_object() {
-        return Ok(f64::from(dobj.rotation()).into());
+        return Ok(f64::from(dobj.unlimited_rotation()).into());
     }
 
     Ok(Value::Undefined)
diff --git a/core/src/avm2/globals/flash/display/loader.rs b/core/src/avm2/globals/flash/display/loader.rs
index d9f22f161..7d767ad5d 100644
--- a/core/src/avm2/globals/flash/display/loader.rs
+++ b/core/src/avm2/globals/flash/display/loader.rs
@@ -84,17 +84,6 @@ pub fn load<'gc>(
         return Err(make_error_2146(activation, "Loader.load"));
     }
 
-    if loader_info.init_event_fired() {
-        // FIXME: When calling load/loadBytes, then calling load/loadBytes again
-        // before the `init` event is fired, the first load is cancelled.
-        avm2_stub_method!(
-            activation,
-            "flash.display.Loader",
-            "load",
-            "reusing a Loader"
-        );
-    }
-
     // Unload the loader, in case something was already loaded.
     loader_info.unload(activation.context);
 
@@ -319,6 +308,26 @@ pub fn load_bytes<'gc>(
     Ok(Value::Undefined)
 }
 
+/// Implements `Loader.close`
+pub fn close<'gc>(
+    activation: &mut Activation<'_, 'gc>,
+    this: Value<'gc>,
+    _args: FunctionArgs<'_, 'gc>,
+) -> Result<Value<'gc>, Error<'gc>> {
+    let loader_info = this
+        .as_object()
+        .unwrap()
+        .get_slot(loader_slots::_CONTENT_LOADER_INFO)
+        .as_object()
+        .unwrap();
+
+    let loader_info = loader_info.as_loader_info_object().unwrap();
+
+    activation.context.load_manager.close(loader_info);
+
+    Ok(Value::Undefined)
+}
+
 pub fn unload<'gc>(
     activation: &mut Activation<'_, 'gc>,
     this: Value<'gc>,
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
index afe76edc3..63a72761f 100644
--- a/core/src/avm2/globals/flash/text/text_field.rs
+++ b/core/src/avm2/globals/flash/text/text_field.rs
@@ -10,10 +10,10 @@ use crate::avm2::value::Value;
 use crate::avm2::{ArrayObject, Avm2StrRepresentable, Error};
 use crate::display_object::{AutoSizeMode, EditText, TextSelection};
 use crate::html::TextFormat;
-use crate::string::AvmString;
+use crate::string::{AvmString, WStr, WString};
 use crate::{avm2_stub_getter, avm2_stub_setter};
 use ruffle_macros::istr;
-use swf::{Color, Point};
+use swf::{Color, Point, Twips};
 
 pub fn text_field_allocator<'gc>(
     class: ClassObject<'gc>,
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
@@ -1601,6 +1606,13 @@ pub fn get_line_index_of_char<'gc>(
     }
 }
 
+/// The point at the nearest twip.
+fn point_of(x: f64, y: f64) -> Point<Twips> {
+    let twips =
+        |pixels: f64| Twips::new((pixels * f64::from(Twips::TWIPS_PER_PIXEL)).round() as i32);
+    Point::new(twips(x), twips(y))
+}
+
 pub fn get_char_index_at_point<'gc>(
     _activation: &mut Activation<'_, 'gc>,
     this: Value<'gc>,
@@ -1615,11 +1627,10 @@ pub fn get_char_index_at_point<'gc>(
         return Ok(Value::Undefined);
     };
 
-    // No idea why FP does this weird 1px translation...
-    let x = args.get_f64(0) + 1.0;
+    let x = args.get_f64(0);
     let y = args.get_f64(1);
 
-    if let Some(index) = this.char_index_at_point(Point::from_pixels(x, y)) {
+    if let Some(index) = this.char_index_at_point(point_of(x, y)) {
         Ok(Value::from_usize_lossy(index))
     } else {
         Ok(Value::Number(-1f64))
@@ -1640,11 +1651,10 @@ pub fn get_line_index_at_point<'gc>(
         return Ok(Value::Undefined);
     };
 
-    // No idea why FP does this weird 1px translation...
-    let x = args.get_f64(0) + 1.0;
+    let x = args.get_f64(0);
     let y = args.get_f64(1);
 
-    if let Some(index) = this.line_index_at_point(Point::from_pixels(x, y)) {
+    if let Some(index) = this.line_index_at_point(point_of(x, y)) {
         Ok(Value::from_usize_lossy(index))
     } else {
         Ok(Value::Number(-1f64))
@@ -1726,7 +1736,7 @@ pub fn get_char_boundaries<'gc>(
         return Ok(Value::Null);
     };
 
-    if bounds.width() == swf::Twips::ZERO {
+    if bounds.width() == Twips::ZERO {
         return Ok(Value::Null);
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
index 3583c3852..89cb87221 100644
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
@@ -144,6 +144,9 @@ pub struct UpdateContext<'gc> {
     /// The location of the mouse when it was last over the player.
     pub mouse_position: &'gc Point<Twips>,
 
+    /// The same position in twips, which can be between two of them.
+    pub exact_mouse_position: [f64; 2],
+
     /// The object being dragged via a `startDrag` action.
     pub drag_object: &'gc mut Option<crate::player::DragObject<'gc>>,
 
@@ -193,6 +196,9 @@ pub struct UpdateContext<'gc> {
     /// The instant at which the current update started.
     pub update_start: Instant,
 
+    /// How movies are loaded.
+    pub load_behavior: LoadBehavior,
+
     /// The maximum amount of time that can be called before a `Error::ExecutionTimeout`
     /// is raised. This defaults to 15 seconds but can be changed.
     pub max_execution_duration: Duration,
diff --git a/core/src/display_object.rs b/core/src/display_object.rs
index f87acee4e..901e5c2f5 100644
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
@@ -1298,6 +1304,67 @@ pub fn apply_standard_mask_and_scroll<'gc, F>(
     }
 }
 
+/// The matrix for lines around shapes if they can be hit. In ActionScript 3, Scaleform looks at fills only.
+fn lines_to_hit<'a>(object: DisplayObject<'_>, local_matrix: &'a Matrix) -> Option<&'a Matrix> {
+    (!object.movie().is_action_script_3()).then_some(local_matrix)
+}
+
+/// A matrix whose place is not in whole twips.
+pub struct ExactMatrix {
+    a: f64,
+    b: f64,
+    c: f64,
+    d: f64,
+    tx: f64,
+    ty: f64,
+}
+
+impl From<Matrix> for ExactMatrix {
+    fn from(matrix: Matrix) -> Self {
+        Self {
+            a: matrix.a.into(),
+            b: matrix.b.into(),
+            c: matrix.c.into(),
+            d: matrix.d.into(),
+            tx: matrix.tx.get().into(),
+            ty: matrix.ty.get().into(),
+        }
+    }
+}
+
+impl ExactMatrix {
+    fn apply(&self, x: Twips, y: Twips) -> [f64; 2] {
+        let [x, y] = [f64::from(x.get()), f64::from(y.get())];
+        [
+            self.a * x + self.c * y + self.tx,
+            self.b * x + self.d * y + self.ty,
+        ]
+    }
+
+    /// What `apply` makes the given place of.
+    fn apply_inverse(&self, [x, y]: [f64; 2]) -> Option<[f64; 2]> {
+        let determinant = self.a * self.d - self.b * self.c;
+        if determinant == 0.0 {
+            return None;
+        }
+        let [x, y] = [x - self.tx, y - self.ty];
+        let place = [self.d * x - self.c * y, self.a * y - self.b * x];
+        Some(place.map(|value| value / determinant))
+    }
+
+    /// The matrix of something in what this one is the matrix of.
+    fn then(&self, inner: &Self) -> Self {
+        Self {
+            a: self.a * inner.a + self.c * inner.b,
+            b: self.b * inner.a + self.d * inner.b,
+            c: self.a * inner.c + self.c * inner.d,
+            d: self.b * inner.c + self.d * inner.d,
+            tx: self.a * inner.tx + self.c * inner.ty + self.tx,
+            ty: self.b * inner.tx + self.d * inner.ty + self.ty,
+        }
+    }
+}
+
 #[enum_trait_object(
     #[derive(Clone, Collect, Debug, Copy)]
     #[collect(no_drop)]
@@ -1438,6 +1505,69 @@ pub trait TDisplayObject<'gc>:
         bounds
     }
 
+    /// The width and height of this object and what is in it, before it is scaled, in pixels. Nothing is rounded, as
+    /// scripts set sizes, read them back and compare, which Scaleform lets come out even.
+    #[no_dynamic]
+    fn unscaled_size(self) -> [f64; 2] {
+        let [x_min, y_min, x_max, y_max] = self.edges(Matrix::IDENTITY).unwrap_or_default();
+        [x_max - x_min, y_max - y_min].map(|size| size / f64::from(Twips::TWIPS_PER_PIXEL))
+    }
+
+    /// The same as it is scaled now, in whole twips.
+    #[no_dynamic]
+    fn scaled_size(self) -> [f64; 2] {
+        let edges = self.edges(self.base().matrix()).unwrap_or_default();
+        let [x_min, y_min, x_max, y_max] = edges;
+        [x_max - x_min, y_max - y_min]
+            .map(|size| Twips::new(size.round_ties_even() as i32).to_pixels())
+    }
+
+    /// The edges from the left, the top, the right and the bottom, in twips, or nothing if there is nothing in it.
+    #[no_dynamic]
+    fn edges(self, matrix: Matrix) -> Option<[f64; 4]> {
+        let mut edges = None;
+        self.add_edges(&ExactMatrix::from(matrix), BoundsMode::Script, &mut edges);
+        edges
+    }
+
+    #[no_dynamic]
+    fn add_edges(self, matrix: &ExactMatrix, mode: BoundsMode, edges: &mut Option<[f64; 4]>) {
+        let mut add = |bounds: Rectangle<Twips>| {
+            if !bounds.is_valid() {
+                return;
+            }
+            for x in [bounds.x_min, bounds.x_max] {
+                for y in [bounds.y_min, bounds.y_max] {
+                    let [x, y] = matrix.apply(x, y);
+                    let [x_min, y_min, x_max, y_max] = edges.unwrap_or([x, y, x, y]);
+                    *edges = Some([x_min.min(x), y_min.min(y), x_max.max(x), y_max.max(y)]);
+                }
+            }
+        };
+        if let Some(scroll_rect) = self.scroll_rect() {
+            add(Rectangle {
+                x_min: Twips::ZERO,
+                y_min: Twips::ZERO,
+                x_max: scroll_rect.width(),
+                y_max: scroll_rect.height(),
+            });
+            return;
+        }
+        if self.as_avm2_button().is_some() {
+            add(self.bounds(mode));
+            return;
+        }
+        add(self.self_bounds(mode));
+        for child in self
+            .as_container()
+            .iter()
+            .flat_map(|container| container.iter_render_list())
+        {
+            let matrix = matrix.then(&ExactMatrix::from(child.base().matrix()));
+            child.add_edges(&matrix, mode, edges);
+        }
+    }
+
     /// Gets the **render bounds** of this object and all its children.
     /// This differs from the bounds that are exposed to Flash, in two main ways:
     /// - It may be larger if filters are applied which will increase the size of what's shown
@@ -1577,26 +1707,52 @@ pub trait TDisplayObject<'gc>:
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
+        // Only the result is in whole twips.
+        let Some([x, y]) = self.exact_local_mouse(context) else {
+            return Matrix::TWIPS_TO_PIXELS * *context.mouse_position;
+        };
+        Point::new(Twips::new(x.round() as i32), Twips::new(y.round() as i32))
+    }
 
-        // Make transformation matrix
-        let local_twips_to_global_twips = self.local_to_global_matrix();
-        let twips_to_device_pixels = virtual_to_device * Matrix::TWIPS_TO_PIXELS;
-        let local_twips_to_global_device_pixels =
-            twips_to_device_pixels * local_twips_to_global_twips;
-        let global_device_pixels_to_local_twips = local_twips_to_global_device_pixels
-            .inverse()
-            .unwrap_or(Matrix::IDENTITY);
+    /// The mouse in twips of this object, which can be between two of them, or nothing if the object has no size.
+    #[no_dynamic]
+    fn exact_local_mouse(self, context: &UpdateContext<'gc>) -> Option<[f64; 2]> {
+        let mut matrix = ExactMatrix::from(self.base().matrix());
+        let mut node = self.parent().filter(|_| self.scroll_rect().is_none());
+        while let Some(parent) = node
+            && parent.as_stage().is_none()
+        {
+            if parent.scroll_rect().is_some() {
+                node = None;
+                break;
+            }
+            matrix = ExactMatrix::from(parent.base().matrix()).then(&matrix);
+            node = parent.parent();
+        }
+        if node.is_none() {
+            // Something is scrolled, or not shown.
+            matrix = ExactMatrix::from(self.local_to_global_matrix());
+        }
+        matrix.apply_inverse(context.exact_mouse_position)
+    }
 
-        // Get local mouse position in twips
-        global_device_pixels_to_local_twips * global_device_pixels
+    /// A place on the stage in whole twips of this object, for finding out whether the object is there. Everything in the
+    /// object lies at whole twips. So if it is the place of the mouse, the next one to the left and above is taken, and
+    /// what ends or begins at a twip does so for a mouse between two of them as well.
+    #[no_dynamic]
+    fn place_to_hit(
+        self,
+        context: &UpdateContext<'gc>,
+        global: Point<Twips>,
+    ) -> Option<Point<Twips>> {
+        if global != *context.mouse_position || !self.movie().is_action_script_3() {
+            return self.global_to_local(global);
+        }
+        let [x, y] = self.exact_local_mouse(context)?;
+        Some(Point::new(
+            Twips::new(x.floor() as i32),
+            Twips::new(y.floor() as i32),
+        ))
     }
 
     /// The `x` position in pixels of this display object in local space.
@@ -1656,6 +1812,16 @@ pub trait TDisplayObject<'gc>:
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
@@ -1731,7 +1897,7 @@ pub trait TDisplayObject<'gc>:
     /// Gets the pixel width of the AABB containing this display object in local space.
     /// Returned by the ActionScript `_width`/`width` properties.
     fn width(self) -> f64 {
-        self.local_bounds(BoundsMode::Script).width().to_pixels()
+        self.scaled_size()[0]
     }
 
     /// Sets the pixel width of this display object in local space.
@@ -1739,9 +1905,7 @@ pub trait TDisplayObject<'gc>:
     /// Set by the ActionScript `_width`/`width` properties.
     /// This does odd things on rotated clips to match the behavior of Flash.
     fn set_width(self, _context: &mut UpdateContext<'gc>, value: f64) {
-        let object_bounds = self.bounds(BoundsMode::Script);
-        let object_width = object_bounds.width().to_pixels();
-        let object_height = object_bounds.height().to_pixels();
+        let [object_width, object_height] = self.unscaled_size();
         let aspect_ratio = object_height / object_width;
 
         let (target_scale_x, target_scale_y) = if object_width != 0.0 {
@@ -1779,16 +1943,14 @@ pub trait TDisplayObject<'gc>:
     /// Gets the pixel height of the AABB containing this display object in local space.
     /// Returned by the ActionScript `_height`/`height` properties.
     fn height(self) -> f64 {
-        self.local_bounds(BoundsMode::Script).height().to_pixels()
+        self.scaled_size()[1]
     }
 
     /// Sets the pixel height of this display object in local space.
     /// Set by the ActionScript `_height`/`height` properties.
     /// This does odd things on rotated clips to match the behavior of Flash.
     fn set_height(self, _context: &mut UpdateContext<'gc>, value: f64) {
-        let object_bounds = self.bounds(BoundsMode::Script);
-        let object_width = object_bounds.width().to_pixels();
-        let object_height = object_bounds.height().to_pixels();
+        let [object_width, object_height] = self.unscaled_size();
         let aspect_ratio = object_width / object_height;
 
         let (target_scale_x, target_scale_y) = if object_height != 0.0 {
@@ -1954,7 +2116,10 @@ pub trait TDisplayObject<'gc>:
         let parent_removed = had_parent && parent.is_none();
 
         if parent_removed {
-            if let Some(int) = self.as_interactive() {
+            // In ActionScript 3, Scaleform keeps it until its next step.
+            if !self.movie().is_action_script_3()
+                && let Some(int) = self.as_interactive()
+            {
                 int.drop_focus(context);
             }
 
@@ -2211,8 +2376,11 @@ pub trait TDisplayObject<'gc>:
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
index b1d1366f8..148636d76 100644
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
@@ -2481,22 +2483,29 @@ impl<'gc> EditText<'gc> {
     /// It returns `None` when there's no line at the given position,
     /// with the exception that positions below the last line will
     /// return the index of the last line.
+    /// Returns the line that is at the given height. Scaleform asks neither whether it can be seen
+    /// nor whether it is as wide, and it forgets the gutter.
     pub fn line_index_at_point(self, position: Point<Twips>) -> Option<usize> {
-        // Check bounds
-        let bounds = self.0.bounds.get().grow(-Self::GUTTER);
-        if !bounds.contains(position) {
+        if position.y < Twips::ZERO {
             return None;
         }
+        self.line_index_at_height(position.y + Self::GUTTER)
+    }
 
-        let position = self.local_to_layout(position)?;
-
-        Some(
-            self.0
-                .layout
-                .borrow()
-                .find_line_index_by_y(position.y)
-                .unwrap_or_else(|i| i),
-        )
+    /// `height` is counted from the top of the field, wherever the movie has put that.
+    fn line_index_at_height(self, height: Twips) -> Option<usize> {
+        // As for the places of letters, the vertical alignment is left out.
+        let top = self.0.bounds.get().y_min + self.0.text_top.get();
+        let position = self.local_to_layout(Point::new(Twips::ZERO, height + top))?;
+        let layout = self.0.layout.borrow();
+        let last = layout.lines().last()?;
+        if position.y >= last.bounds().extent_y() + last.leading() {
+            return None;
+        }
+        let index = layout
+            .find_line_index_by_y(position.y)
+            .unwrap_or_else(|index| index);
+        Some(index)
     }
 
     /// Returns the index of the character that is at the given position.
@@ -2509,7 +2518,10 @@ impl<'gc> EditText<'gc> {
     ///  3. Positions with `y` below the last line will behave
     ///     the same way as at the last line.
     pub fn char_index_at_point(self, position: Point<Twips>) -> Option<usize> {
-        let line_index = self.line_index_at_point(position)?;
+        if position.y < Self::GUTTER || position.x > self.0.bounds.get().width() {
+            return None;
+        }
+        let line_index = self.line_index_at_height(position.y)?;
 
         let layout = self.0.layout.borrow();
         let line = &layout.lines()[line_index];
@@ -2527,8 +2539,16 @@ impl<'gc> EditText<'gc> {
             return Some(line.start());
         }
 
+        // A space at which the line was broken is not there for Scaleform.
+        let spans = self.0.text_spans.borrow();
+        let text = spans.text();
+        let is_broken = line.end() < text.len()
+            && line.end() > line.start()
+            && text.at(line.end() - 1) == u16::from(b' ');
+        let end = line.end() - usize::from(is_broken);
+
         // TODO Use binary search here when possible
-        for ch in line.start()..line.end() {
+        for ch in line.start()..end {
             let bounds = line.char_x_bounds(ch);
             let Some((a, b)) = bounds else {
                 continue;
@@ -2589,12 +2609,6 @@ impl<'gc> EditText<'gc> {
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
@@ -2611,11 +2625,12 @@ impl<'gc> EditText<'gc> {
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
@@ -2778,6 +2793,28 @@ impl<'gc> TDisplayObject<'gc> for EditText<'gc> {
         self.set_object(Some(to.into()), context.gc());
     }
 
+    fn hit_test_shape(
+        self,
+        context: &mut UpdateContext<'gc>,
+        point: Point<Twips>,
+        options: HitTestOptions,
+    ) -> bool {
+        if options.contains(HitTestOptions::SKIP_INVISIBLE) && !self.visible() {
+            return false;
+        }
+        if point != *context.mouse_position || !self.movie().is_action_script_3() {
+            return self.hit_test_bounds(point);
+        }
+        // The mouse can be between two twips.
+        let bounds = self.self_bounds(BoundsMode::Engine);
+        let is_within = |place: f64, min: Twips, max: Twips| {
+            (f64::from(min.get())..=f64::from(max.get())).contains(&place)
+        };
+        self.exact_local_mouse(context).is_some_and(|[x, y]| {
+            is_within(x, bounds.x_min, bounds.x_max) && is_within(y, bounds.y_min, bounds.y_max)
+        })
+    }
+
     fn self_bounds(self, _mode: BoundsMode) -> Rectangle<Twips> {
         self.apply_autosize_bounds();
 
@@ -3327,8 +3364,7 @@ impl<'gc> TInteractiveObject<'gc> for EditText<'gc> {
     }
 
     fn is_focusable_by_mouse(self, _context: &mut UpdateContext<'gc>) -> bool {
-        // Scaleform does not give the focus to text that one can only read.
-        self.is_editable() || (!self.movie().is_action_script_3() && self.is_selectable())
+        self.movie().is_action_script_3() || self.is_editable() || self.is_selectable()
     }
 
     fn is_highlightable(self, _context: &mut UpdateContext<'gc>) -> bool {
diff --git a/core/src/display_object/graphic.rs b/core/src/display_object/graphic.rs
index 63694f877..e9d2bff05 100644
--- a/core/src/display_object/graphic.rs
+++ b/core/src/display_object/graphic.rs
@@ -4,7 +4,9 @@ use crate::avm2::{
     StageObject as Avm2StageObject,
 };
 use crate::context::{RenderContext, UpdateContext};
-use crate::display_object::{BoundsMode, DisplayObjectBase, HitTestOptions, TDisplayObject};
+use crate::display_object::{
+    BoundsMode, DisplayObjectBase, HitTestOptions, TDisplayObject, lines_to_hit,
+};
 use crate::drawing::Drawing;
 use crate::library::MovieLibrarySource;
 use crate::tag_utils::SwfMovie;
@@ -266,25 +268,34 @@ impl<'gc> TDisplayObject<'gc> for Graphic<'gc> {
 
     fn hit_test_shape(
         self,
-        _context: &mut UpdateContext<'gc>,
+        context: &mut UpdateContext<'gc>,
         point: Point<Twips>,
         options: HitTestOptions,
     ) -> bool {
+        if options.contains(HitTestOptions::SKIP_INVISIBLE) && !self.visible() {
+            return false;
+        }
         // Transform point to local coordinates and test.
-        if (!options.contains(HitTestOptions::SKIP_INVISIBLE) || self.visible())
-            && self.world_bounds(BoundsMode::Engine).contains(point)
+        if let Some(point) = self.place_to_hit(context, point)
+            && self.self_bounds(BoundsMode::Engine).contains(point)
         {
             let Some(local_matrix) = self.global_to_local_matrix() else {
                 return false;
             };
-            let point = local_matrix * point;
             if let Some(drawing) = self.0.drawing.get() {
-                if drawing.borrow().hit_test(point, &local_matrix) {
+                if drawing
+                    .borrow()
+                    .hit_test(point, lines_to_hit(self.into(), &local_matrix))
+                {
                     return true;
                 }
             } else {
                 let shape = &self.0.shared.get().shape;
-                return ruffle_render::shape_utils::shape_hit_test(shape, point, &local_matrix);
+                return ruffle_render::shape_utils::shape_hit_test(
+                    shape,
+                    point,
+                    lines_to_hit(self.into(), &local_matrix),
+                );
             }
         }
 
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
diff --git a/core/src/display_object/loader_display.rs b/core/src/display_object/loader_display.rs
index 449bed8a7..d602b26a2 100644
--- a/core/src/display_object/loader_display.rs
+++ b/core/src/display_object/loader_display.rs
@@ -173,6 +173,12 @@ impl<'gc> TInteractiveObject<'gc> for LoaderDisplay<'gc> {
         options.set(HitTestOptions::SKIP_MASK, self.maskee().is_none());
 
         if self.visible() {
+            if let Some(masker) = self.masker()
+                && !masker.hit_test_shape(context, point, HitTestOptions::empty())
+            {
+                return Avm2MousePick::Miss;
+            }
+
             if !self.global_in_scroll_rect(point) {
                 return Avm2MousePick::Miss;
             }
diff --git a/core/src/display_object/morph_shape.rs b/core/src/display_object/morph_shape.rs
index 9b0920f7f..ba49fc81a 100644
--- a/core/src/display_object/morph_shape.rs
+++ b/core/src/display_object/morph_shape.rs
@@ -1,7 +1,9 @@
 use crate::avm1::Object as Avm1Object;
 use crate::avm2::StageObject as Avm2StageObject;
 use crate::context::{RenderContext, UpdateContext};
-use crate::display_object::{BoundsMode, DisplayObjectBase, HitTestOptions, TDisplayObject};
+use crate::display_object::{
+    BoundsMode, DisplayObjectBase, HitTestOptions, TDisplayObject, lines_to_hit,
+};
 use crate::fixed16_math::Fixed16Ext;
 use crate::library::MovieLibrarySource;
 use crate::tag_utils::SwfMovie;
@@ -186,7 +188,7 @@ impl<'gc> TDisplayObject<'gc> for MorphShape<'gc> {
                 return ruffle_render::shape_utils::shape_hit_test(
                     &frame.shape,
                     local_matrix * point,
-                    &local_matrix,
+                    lines_to_hit(self.into(), &local_matrix),
                 );
             } else {
                 tracing::warn!("Missing ratio for morph shape");
diff --git a/core/src/display_object/movie_clip.rs b/core/src/display_object/movie_clip.rs
index 9966c9a9f..e31fde172 100644
--- a/core/src/display_object/movie_clip.rs
+++ b/core/src/display_object/movie_clip.rs
@@ -28,7 +28,7 @@ use crate::display_object::interactive::{
 use crate::display_object::{
     Avm1Button, Avm1TextFieldBinding, Avm2Button, BoundsMode, Depth, DisplayObject,
     DisplayObjectBase, DisplayObjectPtr, EditText, Graphic, HitTestOptions, MorphShape,
-    TDisplayObject, Text, Video,
+    TDisplayObject, Text, Video, lines_to_hit,
 };
 use crate::drawing::Drawing;
 use crate::events::{ButtonKeyCode, ClipEvent, ClipEventResult};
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
@@ -2762,9 +2780,9 @@ impl<'gc> TDisplayObject<'gc> for MovieClip<'gc> {
                 }
             }
 
-            let point = local_matrix * point;
-            if let Some(drawing) = self.drawing()
-                && drawing.hit_test(point, &local_matrix)
+            if let Some(point) = self.place_to_hit(context, point)
+                && let Some(drawing) = self.drawing()
+                && drawing.hit_test(point, lines_to_hit(self.into(), &local_matrix))
             {
                 return true;
             }
@@ -3151,7 +3169,10 @@ impl<'gc> TInteractiveObject<'gc> for MovieClip<'gc> {
             if self.mouse_enabled()
                 && check_non_interactive
                 && let Some(drawing) = self.drawing()
-                && drawing.hit_test(local_matrix * point, &local_matrix)
+                && drawing.hit_test(
+                    local_matrix * point,
+                    lines_to_hit(self.into(), &local_matrix),
+                )
             {
                 return Some(this);
             }
@@ -3171,7 +3192,9 @@ impl<'gc> TInteractiveObject<'gc> for MovieClip<'gc> {
             return Avm2MousePick::Miss;
         }
 
-        if self.visible() {
+        // A hit area is found at its own place among the others, hidden or not, and stands for the clip that has it.
+        let holder = self.0.hit_area_of.get();
+        if self.visible() || holder.is_some() {
             let this: InteractiveObject<'gc> = self.into();
             let Some(local_matrix) = self.global_to_local_matrix() else {
                 return Avm2MousePick::Miss;
@@ -3192,6 +3215,21 @@ impl<'gc> TInteractiveObject<'gc> for MovieClip<'gc> {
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
@@ -3224,7 +3262,7 @@ impl<'gc> TInteractiveObject<'gc> for MovieClip<'gc> {
             let non_interactive = self
                 .iter_render_list()
                 .rev()
-                .filter(|child| child.as_interactive().is_none());
+                .filter(|child| !has_hit_area && child.as_interactive().is_none());
 
             for child in interactive.into_iter().chain(non_interactive) {
                 // Mask children are not clickable
@@ -3296,9 +3334,10 @@ impl<'gc> TInteractiveObject<'gc> for MovieClip<'gc> {
             }
 
             // Check drawing, because this selects the current clip, it must have mouse enabled
-            if self.world_bounds(BoundsMode::Engine).contains(point)
+            if !has_hit_area
+                && let Some(point) = self.place_to_hit(context, point)
                 && let Some(drawing) = self.drawing()
-                && drawing.hit_test(local_matrix * point, &local_matrix)
+                && drawing.hit_test(point, lines_to_hit(self.into(), &local_matrix))
             {
                 return if self.mouse_enabled() {
                     Avm2MousePick::Hit(self.into())
diff --git a/core/src/drawing.rs b/core/src/drawing.rs
index ec9aee850..a619861de 100644
--- a/core/src/drawing.rs
+++ b/core/src/drawing.rs
@@ -282,10 +282,11 @@ impl Drawing {
         }
     }
 
+    /// Lines count only if there is a matrix, by which they are at least a pixel wide.
     pub fn hit_test(
         &self,
         point: Point<Twips>,
-        local_matrix: &ruffle_render::matrix::Matrix,
+        lines: Option<&ruffle_render::matrix::Matrix>,
     ) -> bool {
         use ruffle_render::shape_utils;
         for path in &self.paths {
@@ -296,12 +297,14 @@ impl Drawing {
                     }
                 }
                 DrawingPath::Line(line) => {
-                    if shape_utils::draw_command_stroke_hit_test(
-                        &line.commands,
-                        line.style.width(),
-                        point,
-                        local_matrix,
-                    ) {
+                    if let Some(local_matrix) = lines
+                        && shape_utils::draw_command_stroke_hit_test(
+                            &line.commands,
+                            line.style.width(),
+                            point,
+                            local_matrix,
+                        )
+                    {
                         return true;
                     }
                 }
@@ -315,6 +318,10 @@ impl Drawing {
             return true;
         }
 
+        let Some(local_matrix) = lines else {
+            return false;
+        };
+
         for line in &self.pending_lines {
             if shape_utils::draw_command_stroke_hit_test(
                 &line.commands,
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
 
diff --git a/core/src/font/glyph.rs b/core/src/font/glyph.rs
index 1f560e641..e7eb17aed 100644
--- a/core/src/font/glyph.rs
+++ b/core/src/font/glyph.rs
@@ -68,9 +68,9 @@ impl GlyphShape {
                 let mut glyph = glyph.borrow_mut();
                 let (shape, _) = glyph.shape();
                 shape.shape_bounds.contains(point)
-                    && ruffle_render::shape_utils::shape_hit_test(shape, point, local_matrix)
+                    && ruffle_render::shape_utils::shape_hit_test(shape, point, Some(local_matrix))
             }
-            GlyphShape::Drawing(drawing) => drawing.hit_test(point, local_matrix),
+            GlyphShape::Drawing(drawing) => drawing.hit_test(point, Some(local_matrix)),
             GlyphShape::AtlasGlyph(_) => {
                 // TODO Implement this.
                 true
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
diff --git a/core/src/html/layout.rs b/core/src/html/layout.rs
index 2019696bc..c8b402096 100644
--- a/core/src/html/layout.rs
+++ b/core/src/html/layout.rs
@@ -967,22 +967,16 @@ impl<'gc> Layout<'gc> {
             return Err(0);
         }
 
-        let result = self.lines.binary_search_by(|probe| {
-            let bounds = probe.bounds();
-            if bounds.extent_y() + probe.leading() <= y {
-                Ordering::Less
-            } else if y < bounds.offset_y() {
-                Ordering::Greater
-            } else {
-                Ordering::Equal
-            }
-        });
-        let line = result.unwrap_or_else(|i| i);
-        let max_line = lines_len.saturating_sub(1);
-        if line <= max_line {
-            Ok(line)
+        // All that is between two lines belongs to the upper one.
+        let below = self
+            .lines
+            .partition_point(|line| line.bounds().offset_y() <= y);
+        let index = below.saturating_sub(1);
+        let line = &self.lines[index];
+        if below == lines_len && line.bounds().extent_y() + line.leading() <= y {
+            Err(index)
         } else {
-            Err(max_line)
+            Ok(index)
         }
     }
 
diff --git a/core/src/loader.rs b/core/src/loader.rs
index 80fc363ec..8218fc006 100644
--- a/core/src/loader.rs
+++ b/core/src/loader.rs
@@ -41,7 +41,7 @@ use crate::tag_utils::{SwfMovie, SwfMovieData};
 use crate::vminterface::Instantiator;
 use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
 use encoding_rs::{UTF_8, WINDOWS_1252};
-use gc_arena::Collect;
+use gc_arena::{Collect, Gc};
 use indexmap::IndexMap;
 use memchr::memmem;
 use ruffle_common::tag_utils::LoadBytesInfo;
@@ -267,6 +267,15 @@ impl<'gc> LoadManager<'gc> {
             .any(|loader| DisplayObject::ptr_eq(loader.target_clip, clip))
     }
 
+    /// Forgets what an AVM2 `Loader` has asked for and not got yet, so that no event comes of it.
+    pub fn close(&mut self, closed: LoaderInfoObject<'gc>) {
+        self.0.retain(|_, loader| {
+            let is_closed = matches!(loader.vm_data, MovieLoaderVMData::Avm2 { loader_info, .. }
+                if Gc::ptr_eq(loader_info.0, closed.0));
+            !(is_closed && loader.loader_status == LoaderStatus::Pending)
+        });
+    }
+
     /// Checks if the target clip on the given handle's loader
     /// has been `avm1_removed()`. If so, it will set the `loader_status`
     /// to `Failed` and return `true`.
@@ -1847,13 +1856,14 @@ impl<'gc> MovieLoader<'gc> {
 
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
@@ -2300,8 +2310,10 @@ impl<'gc> MovieLoader<'gc> {
             }
         }
 
-        let loader = uc.load_manager.get_loader_mut(handle).unwrap();
-        loader.loader_status = LoaderStatus::Failed;
+        // A script that heard of the error can have closed the loader.
+        if let Some(loader) = uc.load_manager.get_loader_mut(handle) {
+            loader.loader_status = LoaderStatus::Failed;
+        }
 
         Ok(())
     }
diff --git a/core/src/player.rs b/core/src/player.rs
index 19d0abfa8..886302918 100644
--- a/core/src/player.rs
+++ b/core/src/player.rs
@@ -341,6 +341,9 @@ pub struct Player {
 
     tick_mode: TickMode,
 
+    /// What `TickMode::Pictures` handles in its next tick.
+    waiting_events: Vec<PlayerEvent>,
+
     run_state: RunState,
     needs_render: bool,
 
@@ -382,6 +385,9 @@ pub struct Player {
     mouse_in_stage: bool,
     mouse_position: Point<Twips>,
 
+    /// The same position in twips, which can be between two of them.
+    exact_mouse_position: [f64; 2],
+
     /// The current mouse cursor icon.
     mouse_cursor: MouseCursor,
     mouse_cursor_needs_check: bool,
@@ -560,6 +566,16 @@ impl Player {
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
 
@@ -567,7 +583,7 @@ impl Player {
         // remainder at the frame boundary and alternate zero and two frames per refresh. Run a frame
         // due within half a tick (at most half a frame) now, so frames advance steadily.
         let early_frame_tolerance = match self.tick_mode {
-            TickMode::Scheduling => FloatDuration::ZERO,
+            TickMode::Scheduling | TickMode::Pictures => FloatDuration::ZERO,
             TickMode::ConstantRate => {
                 FloatDuration::from_millis((dt.min(frame_duration).as_millis() / 2.0).max(0.0))
             }
@@ -617,25 +633,83 @@ impl Player {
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
+        // Something else can have come under a mouse that did not move.
+        self.update_mouse_state(EnumSet::empty(), false, &mut false);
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
@@ -1068,6 +1142,12 @@ impl Player {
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
@@ -1358,6 +1438,13 @@ impl Player {
                 self.mutate_with_update_context(|context| context.stage.inverse_view_matrix());
             let prev_mouse_position = self.mouse_position;
             self.mouse_position = inverse_view_matrix * Point::from_pixels(x, y);
+            let twips = f64::from(Twips::TWIPS_PER_PIXEL);
+            let [x, y] = [x * twips, y * twips];
+            let Matrix { a, b, c, d, .. } = inverse_view_matrix;
+            let [a, b, c, d] = [a, b, c, d].map(f64::from);
+            let [tx, ty] =
+                [inverse_view_matrix.tx, inverse_view_matrix.ty].map(|t| f64::from(t.get()));
+            self.exact_mouse_position = [a * x + c * y + tx, b * x + d * y + ty];
 
             // Update the dragged object here to keep it constantly in sync with the mouse position.
             self.mutate_with_update_context(|context| {
@@ -1377,6 +1464,10 @@ impl Player {
         }
 
         if let InputEvent::MouseWheel { delta } = &event {
+            // What was under the mouse in the last step can be gone.
+            if self.tick_mode == TickMode::Pictures {
+                self.update_mouse_state(EnumSet::empty(), false, &mut player_event_handled);
+            }
             self.mutate_with_update_context(|context| {
                 let target = if let Some(over_object) = context.mouse_data.hovered {
                     if over_object.as_displayobject().movie().is_action_script_3()
@@ -1523,7 +1614,9 @@ impl Player {
         let needs_render = self.mutate_with_update_context(|context| {
             // Objects may be hovered using Tab,
             // skip mouse hover when it's not necessary.
-            let mut skip_mouse_hover = !is_mouse_moved
+            // In ActionScript 3, Scaleform also notices what comes under a mouse that does not move.
+            let mut skip_mouse_hover = !context.stage.movie().is_action_script_3()
+                && !is_mouse_moved
                 && changed_mouse_buttons.is_empty()
                 && context.mouse_data.hovered.is_some();
 
@@ -1828,12 +1921,15 @@ impl Player {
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
@@ -2009,6 +2105,14 @@ impl Player {
 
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
@@ -2022,12 +2126,11 @@ impl Player {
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
@@ -2318,6 +2421,7 @@ impl Player {
                 mouse_data,
                 input: &this.input,
                 mouse_position: &this.mouse_position,
+                exact_mouse_position: this.exact_mouse_position,
                 drag_object,
                 player: this.self_reference.clone(),
                 load_manager,
@@ -2338,6 +2442,7 @@ impl Player {
                 avm2,
                 external_interface,
                 update_start: Instant::now(),
+                load_behavior: this.load_behavior,
                 max_execution_duration: this.max_execution_duration,
                 focus_tracker: stage.focus_tracker(),
                 times_get_time_called: 0,
@@ -2420,7 +2525,10 @@ impl Player {
         self.mutate_with_update_context(|context| {
             Self::update_drag(context);
         });
-        self.update_mouse_state(EnumSet::empty(), false, &mut false);
+        // Scaleform does it once in each of its steps, see `tick_for_picture`.
+        if self.tick_mode != TickMode::Pictures {
+            self.update_mouse_state(EnumSet::empty(), false, &mut false);
+        }
 
         // GC
         self.gc_arena.borrow_mut().collect_debt();
@@ -3124,6 +3232,7 @@ impl PlayerBuilder {
                 input: InputManager::new(self.gamepad_button_mapping),
                 mouse_in_stage: true,
                 mouse_position: Point::ZERO,
+                exact_mouse_position: [0.0; 2],
                 mouse_cursor: MouseCursor::Arrow,
                 mouse_cursor_needs_check: false,
 
@@ -3140,6 +3249,7 @@ impl PlayerBuilder {
                 player_mode: self.player_mode,
                 platform: self.platform,
                 tick_mode: self.tick_mode,
+                waiting_events: Vec::new(),
                 run_state: if self.autoplay {
                     RunState::Playing
                 } else {
@@ -3381,6 +3491,12 @@ pub enum TickMode {
 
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
 
diff --git a/render/src/shape_utils.rs b/render/src/shape_utils.rs
index 2e12258b9..24947565e 100644
--- a/render/src/shape_utils.rs
+++ b/render/src/shape_utils.rs
@@ -601,10 +601,11 @@ impl<'a> ShapeConverter<'a> {
 
 /// Test whether the given point in object space is contained within the contour of the given shape.
 /// local_matrix is used to calculate the proper stroke widths.
+/// Lines count only if there is a matrix, by which they are at least a pixel wide.
 pub fn shape_hit_test(
     shape: &swf::Shape,
     test_point: swf::Point<Twips>,
-    local_matrix: &Matrix,
+    lines: Option<&Matrix>,
 ) -> bool {
     let mut cursor = swf::Point::ZERO;
     let fill_rule = FillRule::from_flags(shape.flags);
@@ -613,7 +614,7 @@ pub fn shape_hit_test(
     let mut has_fill_style0 = false;
     let mut has_fill_style1 = false;
 
-    let min_width = stroke_minimum_width(local_matrix);
+    let min_width = lines.map(stroke_minimum_width);
     let mut stroke_width = None;
     let mut line_styles = &shape.styles.line_styles;
 
@@ -643,7 +644,9 @@ pub fn shape_hit_test(
                 if let Some(i) = style_change.line_style {
                     stroke_width = if i > 0 {
                         // Flash renders strokes with a 1px minimum width.
-                        if let Some(line_style) = line_styles.get(i as usize - 1) {
+                        if let Some(min_width) = min_width
+                            && let Some(line_style) = line_styles.get(i as usize - 1)
+                        {
                             let width = line_style.width().get() as f64;
                             let scaled_width = 0.5 * width.max(min_width);
                             Some((scaled_width, scaled_width * scaled_width))
```
