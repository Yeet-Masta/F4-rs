# 2-flash-movie: menus talk with the game through Ruffle (M8.2, slice 2)

Work in progress. `f4-flash` needs the patch below in our Ruffle, and does not compile without it.

## Patch for our Ruffle

```diff
From 1f59646bf2eaaca436bfbddd8686082b25add91d Mon Sep 17 00:00:00 2001
From: Yeet-Masta <noreply@anthropic.com>
Date: Sat, 2 Jan 2027 05:55:13 +0000
Subject: [PATCH] Let programs work with the objects of a movie, and answer its
 calls

The new module host gives a program values, objects that stay the same, and functions. A program is lent to the player for as long as something runs, so it need not live as long as the player. Errors that end a script go to LogBackend::avm_error.

Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>
---
 core/src/avm2.rs                              |   1 +
 core/src/avm2/globals/__ruffle__.rs           |  24 ++
 core/src/avm2/globals/__ruffle__/scaleform.as |   9 +
 .../globals/flash/display/display_object.rs   |   8 +-
 core/src/backend/log.rs                       |   3 +
 core/src/display_object.rs                    |   7 +-
 core/src/display_object/movie_clip.rs         |  13 +-
 core/src/external.rs                          |   9 +
 core/src/host.rs                              | 372 ++++++++++++++++++
 core/src/lib.rs                               |   1 +
 10 files changed, 439 insertions(+), 8 deletions(-)
 create mode 100644 core/src/host.rs

diff --git a/core/src/avm2.rs b/core/src/avm2.rs
index 6a9c1f33c..6b0b0627a 100644
--- a/core/src/avm2.rs
+++ b/core/src/avm2.rs
@@ -713,6 +713,7 @@ impl<'gc> Avm2<'gc> {
         // This will print the properly formatted error
         let stringified = error.to_string(activation);
         tracing::error!("{}: {}", extra_info, stringified);
+        activation.context.log.avm_error(&stringified);
 
         // TODO: push the error onto `loaderInfo.uncaughtErrorEvents`
     }
diff --git a/core/src/avm2/globals/__ruffle__.rs b/core/src/avm2/globals/__ruffle__.rs
index d2502867d..8f1808ffe 100644
--- a/core/src/avm2/globals/__ruffle__.rs
+++ b/core/src/avm2/globals/__ruffle__.rs
@@ -5,6 +5,7 @@ use crate::avm2::function::FunctionArgs;
 use crate::avm2::parameters::ParametersExt;
 use crate::avm2::value::Value;
 use crate::display_object::{EditText, TextAutoSize, VerticalAlign};
+use crate::host;
 use crate::string::WStr;
 use crate::stub::Stub;
 use std::borrow::Cow;
@@ -170,3 +171,26 @@ fn text_field<'gc>(
         .and_then(|field| field.as_edit_text());
     Ok(field.expect("The type of the parameter is TextField"))
 }
+
+/// Implements `__ruffle__.callHost`.
+pub fn call_host<'gc>(
+    activation: &mut Activation<'_, 'gc>,
+    _this: Value<'gc>,
+    args: FunctionArgs<'_, 'gc>,
+) -> Result<Value<'gc>, Error<'gc>> {
+    let name = args.get_string(activation, 0);
+    let name = name.to_utf8_lossy();
+    let values: Vec<_> = args
+        .get_object(activation, 1, "values")?
+        .as_array_storage()
+        .expect("The type of the parameter is Array")
+        .iter()
+        .map(|value| value.unwrap_or(Value::Undefined))
+        .collect();
+    let result = host::call(activation, &name, &values);
+    if result.is_none() {
+        let message = format!("{name} was called while nobody was there to answer");
+        activation.context.log.avm_error(&message);
+    }
+    Ok(result.unwrap_or(Value::Undefined))
+}
diff --git a/core/src/avm2/globals/__ruffle__/scaleform.as b/core/src/avm2/globals/__ruffle__/scaleform.as
index 2260268cf..b3c62bf4f 100644
--- a/core/src/avm2/globals/__ruffle__/scaleform.as
+++ b/core/src/avm2/globals/__ruffle__/scaleform.as
@@ -4,4 +4,13 @@ package __ruffle__ {
     // Settings of Scaleform's `TextFieldEx`, by the names that it has for them.
     public native function setTextFieldEx(field:TextField, setting:String, value:String):void;
     public native function getTextFieldEx(field:TextField, setting:String):String;
+
+    // A function of the program that runs the movie.
+    public function hostFunction(name:String):Function {
+        return function(...values):* {
+            return callHost(name, values);
+        };
+    }
+
+    public native function callHost(name:String, values:Array):*;
 }
diff --git a/core/src/avm2/globals/flash/display/display_object.rs b/core/src/avm2/globals/flash/display/display_object.rs
index 682d9ebb5..499d0dfde 100644
--- a/core/src/avm2/globals/flash/display/display_object.rs
+++ b/core/src/avm2/globals/flash/display/display_object.rs
@@ -238,8 +238,8 @@ pub fn set_scale_y<'gc>(
 
     if let Some(dobj) = this.as_display_object() {
         let new_scale = args.get_f64(0);
-        // Scaleform ignores what is not a number.
-        if new_scale.is_nan() {
+        // Scaleform ignores what is not a number, and what is infinite.
+        if !new_scale.is_finite() {
             return Ok(Value::Undefined);
         }
         dobj.set_scale_y(Percent::from_unit(new_scale));
@@ -306,8 +306,8 @@ pub fn set_scale_x<'gc>(
 
     if let Some(dobj) = this.as_display_object() {
         let new_scale = args.get_f64(0);
-        // Scaleform ignores what is not a number.
-        if new_scale.is_nan() {
+        // Scaleform ignores what is not a number, and what is infinite.
+        if !new_scale.is_finite() {
             return Ok(Value::Undefined);
         }
         dobj.set_scale_x(Percent::from_unit(new_scale));
diff --git a/core/src/backend/log.rs b/core/src/backend/log.rs
index 1e9a5b0ef..8fb1ba3d4 100644
--- a/core/src/backend/log.rs
+++ b/core/src/backend/log.rs
@@ -2,6 +2,9 @@ pub trait LogBackend {
     fn avm_trace(&self, message: &str);
 
     fn avm_warning(&self, message: &str);
+
+    /// An error ended a script, and no script was ready for it.
+    fn avm_error(&self, _message: &str) {}
 }
 
 /// Logging backend that just reroutes traces to the log crate
diff --git a/core/src/display_object.rs b/core/src/display_object.rs
index f87acee4e..59d9395e6 100644
--- a/core/src/display_object.rs
+++ b/core/src/display_object.rs
@@ -1431,7 +1431,12 @@ pub trait TDisplayObject<'gc>:
         if let Some(ctr) = self.as_container() {
             for child in ctr.iter_render_list() {
                 let matrix = *matrix * child.base().matrix();
-                bounds = bounds.union(&child.bounds_with_transform(&matrix, mode));
+                let child = child.bounds_with_transform(&matrix, mode);
+                // For scripts of Scaleform, what has no width or no height takes no room in what it is in.
+                let has_area = child.width() != Twips::ZERO && child.height() != Twips::ZERO;
+                if has_area || !matches!(mode, BoundsMode::Script) {
+                    bounds = bounds.union(&child);
+                }
             }
         }
 
diff --git a/core/src/display_object/movie_clip.rs b/core/src/display_object/movie_clip.rs
index 9966c9a9f..0724242d9 100644
--- a/core/src/display_object/movie_clip.rs
+++ b/core/src/display_object/movie_clip.rs
@@ -1275,13 +1275,20 @@ impl<'gc> MovieClip<'gc> {
         _context: &UpdateContext<'gc>,
     ) -> Option<FrameNumber> {
         // In AVM1, frame labels are case insensitive (ASCII).
-        // They are case sensitive in AVM2.
+        // They are case sensitive in AVM2, but not for Scaleform.
         if self.movie().is_action_script_3() {
-            self.0
-                .shared_cell()
+            let shared = self.0.shared_cell();
+            shared
                 .frame_labels_map
                 .get(frame_label)
                 .copied()
+                .or_else(|| {
+                    shared
+                        .frame_labels
+                        .iter()
+                        .find(|(_, label)| label.eq_ignore_case(frame_label))
+                        .map(|(frame, _)| *frame)
+                })
         } else {
             let label = frame_label.to_ascii_lowercase();
             self.0.shared_cell().frame_labels_map.get(&label).copied()
diff --git a/core/src/external.rs b/core/src/external.rs
index f8bfb786e..424185bb1 100644
--- a/core/src/external.rs
+++ b/core/src/external.rs
@@ -9,6 +9,7 @@ use crate::avm2::object::{
 };
 use crate::avm2::{Avm2, FunctionArgs, Value as Avm2Value};
 use crate::context::UpdateContext;
+use crate::host::HostSlot;
 use crate::string::AvmString;
 use gc_arena::Collect;
 use std::borrow::Cow;
@@ -370,6 +371,8 @@ pub struct ExternalInterface<'gc> {
     callbacks: BTreeMap<String, Callback<'gc>>,
     #[collect(require_static)]
     fs_commands: Box<dyn FsCommandProvider>,
+    #[collect(require_static)]
+    host: HostSlot,
 }
 
 impl<'gc> ExternalInterface<'gc> {
@@ -381,9 +384,15 @@ impl<'gc> ExternalInterface<'gc> {
             provider: provider.map(Rc::from),
             callbacks: Default::default(),
             fs_commands,
+            host: HostSlot::default(),
         }
     }
 
+    /// Whoever answers what scripts call, while something runs.
+    pub(crate) fn host(&self) -> &HostSlot {
+        &self.host
+    }
+
     pub fn set_provider(&mut self, provider: Option<Box<dyn ExternalInterfaceProvider>>) {
         self.provider = provider.map(Rc::from);
     }
diff --git a/core/src/host.rs b/core/src/host.rs
new file mode 100644
index 000000000..2c2431fe5
--- /dev/null
+++ b/core/src/host.rs
@@ -0,0 +1,372 @@
+//! Lets the program that runs a movie work with the objects of its scripts, and answer what the scripts call.
+//!
+//! This goes beyond [`external`](crate::external), which copies all values and is made for a page around the movie. Here
+//! objects stay the same objects, and the program only has to be there while it does something with the player.
+//!
+//! What is not there is [`Value::Undefined`], as in Scaleform, and errors of scripts go to
+//! [`LogBackend::avm_error`](crate::backend::log::LogBackend::avm_error). Movies with ActionScript 1 or 2 have nothing.
+
+use crate::avm2::object::{ArrayObject, Object, StageObject, TObject};
+use crate::avm2::{Activation, Avm2, Error, FunctionArgs, Multiname, QName, Value as Avm2Value};
+use crate::context::UpdateContext;
+use crate::display_object::{TDisplayObject, TDisplayObjectContainer};
+use crate::player::Player;
+use crate::string::AvmString;
+use gc_arena::{DynamicRoot, Gc, Rootable};
+use std::cell::Cell;
+use std::fmt;
+use std::mem;
+use std::ptr::NonNull;
+use std::rc::Rc;
+
+/// A value of ActionScript 3.
+#[derive(Clone, Debug)]
+pub enum Value {
+    Undefined,
+    Null,
+    Bool(bool),
+    Integer(i32),
+    Number(f64),
+    String(String),
+    Object(ObjectHandle),
+}
+
+/// Keeps an object of a movie, for as long as there is this or a clone of it.
+#[derive(Clone)]
+pub struct ObjectHandle {
+    root: DynamicRoot<Rootable![Object<'_>]>,
+    address: usize,
+}
+
+impl ObjectHandle {
+    fn new<'gc>(context: &UpdateContext<'gc>, object: Object<'gc>) -> Self {
+        let root = context
+            .dynamic_root
+            .stash(context.gc(), Gc::new(context.gc(), object));
+        Self {
+            root,
+            address: object.as_ptr() as usize,
+        }
+    }
+
+    fn fetch<'gc>(&self, context: &UpdateContext<'gc>) -> Object<'gc> {
+        *context.dynamic_root.fetch(&self.root)
+    }
+
+    /// Two handles of the same movie have the same address if they keep the same object. Another object can only get it
+    /// once nothing keeps this one.
+    pub fn address(&self) -> usize {
+        self.address
+    }
+}
+
+impl fmt::Debug for ObjectHandle {
+    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
+        write!(formatter, "ObjectHandle({:#x})", self.address)
+    }
+}
+
+/// Answers what a movie calls.
+pub trait Host {
+    /// A script calls a function that [`function`] has made. The movie waits for the result, and the program can work
+    /// with it in the meantime.
+    fn call(
+        &mut self,
+        context: &mut UpdateContext<'_>,
+        function: &str,
+        arguments: Vec<Value>,
+    ) -> Value;
+}
+
+/// Where the player has the host while something runs.
+#[derive(Clone, Default)]
+pub struct HostSlot(Rc<Cell<Option<NonNull<dyn Host>>>>);
+
+/// Puts back what was in a slot.
+struct Restore<'a> {
+    slot: &'a HostSlot,
+    before: Option<NonNull<dyn Host>>,
+}
+
+impl Drop for Restore<'_> {
+    fn drop(&mut self) {
+        self.slot.0.set(self.before);
+    }
+}
+
+impl HostSlot {
+    /// Lets `host` answer all that the movie calls while `action` runs.
+    pub fn lend<R>(&self, host: &mut dyn Host, action: impl FnOnce() -> R) -> R {
+        let host = NonNull::from(host);
+        // SAFETY: Only the lifetime changes. `Restore` takes the pointer out before this function ends, also if `action`
+        // panics, and `host` is borrowed until then.
+        let host = unsafe { mem::transmute::<NonNull<dyn Host + '_>, NonNull<dyn Host>>(host) };
+        let _restore = Restore {
+            slot: self,
+            before: self.0.replace(Some(host)),
+        };
+        action()
+    }
+
+    /// Does something with the host, if there is one. It is not in the slot while it works, so nobody else has it.
+    fn with<R>(&self, action: impl FnOnce(&mut dyn Host) -> R) -> Option<R> {
+        let mut host = self.0.take()?;
+        let _restore = Restore {
+            slot: self,
+            before: Some(host),
+        };
+        // SAFETY: `lend` has put it there and not ended yet, as it would have taken it out. It has borrowed the host for
+        // this time, and the slot is empty until `action` ends, so that this is the only reference.
+        Some(action(unsafe { host.as_mut() }))
+    }
+}
+
+/// Lets `host` answer in the middle of a call, as [`HostSlot::lend`] does.
+pub fn with_host<'gc, R>(
+    context: &mut UpdateContext<'gc>,
+    host: &mut dyn Host,
+    action: impl FnOnce(&mut UpdateContext<'gc>) -> R,
+) -> R {
+    let slot = context.external_interface.host().clone();
+    slot.lend(host, || action(context))
+}
+
+impl Player {
+    /// Where to [lend](HostSlot::lend) a [`Host`] to, so that it answers all that the movie calls.
+    pub fn host_slot(&mut self) -> HostSlot {
+        self.mutate_with_update_context(|context| context.external_interface.host().clone())
+    }
+}
+
+/// Calls the host for a script. Gives nothing if there is none.
+pub(crate) fn call<'gc>(
+    activation: &mut Activation<'_, 'gc>,
+    function: &str,
+    arguments: &[Avm2Value<'gc>],
+) -> Option<Avm2Value<'gc>> {
+    let slot = activation.context.external_interface.host().clone();
+    let arguments = arguments
+        .iter()
+        .map(|argument| from_avm2(activation.context, *argument))
+        .collect();
+    let result = slot.with(|host| host.call(activation.context, function, arguments))?;
+    Some(into_avm2(activation.context, &result))
+}
+
+fn from_avm2<'gc>(context: &UpdateContext<'gc>, value: Avm2Value<'gc>) -> Value {
+    match value {
+        Avm2Value::Undefined => Value::Undefined,
+        Avm2Value::Null => Value::Null,
+        Avm2Value::Bool(value) => Value::Bool(value),
+        Avm2Value::Integer(value) => Value::Integer(value),
+        Avm2Value::Number(value) => Value::Number(value),
+        Avm2Value::String(value) => Value::String(value.to_utf8_lossy().into_owned()),
+        Avm2Value::Object(value) => Value::Object(ObjectHandle::new(context, value)),
+    }
+}
+
+fn into_avm2<'gc>(context: &UpdateContext<'gc>, value: &Value) -> Avm2Value<'gc> {
+    match value {
+        Value::Undefined => Avm2Value::Undefined,
+        Value::Null => Avm2Value::Null,
+        Value::Bool(value) => Avm2Value::Bool(*value),
+        Value::Integer(value) => Avm2Value::Integer(*value),
+        Value::Number(value) => Avm2Value::Number(*value),
+        Value::String(value) => AvmString::new_utf8(context.gc(), value).into(),
+        Value::Object(value) => value.fetch(context).into(),
+    }
+}
+
+/// Runs something in the domain of the movie. An error of a script is reported, and there is no value then.
+fn run<'gc>(
+    context: &mut UpdateContext<'gc>,
+    action: impl FnOnce(&mut Activation<'_, 'gc>) -> Result<Avm2Value<'gc>, Error<'gc>>,
+) -> Value {
+    let library = context.library.library_for_movie(*context.root_swf);
+    let Some(domain) = library.and_then(|library| library.try_avm2_domain()) else {
+        return Value::Undefined;
+    };
+    let mut activation = Activation::from_domain(context, domain);
+    match action(&mut activation) {
+        Ok(value) => from_avm2(activation.context, value),
+        Err(error) => {
+            Avm2::uncaught_error(&mut activation, None, error, "Error in a call of the host");
+            Value::Undefined
+        }
+    }
+}
+
+fn public_name<'gc>(activation: &mut Activation<'_, 'gc>, name: AvmString<'gc>) -> Multiname<'gc> {
+    Multiname::new(activation.avm2().find_public_namespace(), name)
+}
+
+/// The thing of this name within another one that is shown.
+fn child<'gc>(object: Object<'gc>, name: AvmString<'gc>) -> Option<StageObject<'gc>> {
+    object
+        .as_display_object()?
+        .as_container()?
+        .child_by_name(&name, true)?
+        .object2()
+}
+
+fn is_container(object: Object<'_>) -> bool {
+    object
+        .as_display_object()
+        .is_some_and(|shown| shown.as_container().is_some())
+}
+
+/// A variable of an object, or what is shown in it under this name.
+fn read<'gc>(
+    activation: &mut Activation<'_, 'gc>,
+    object: Object<'gc>,
+    name: AvmString<'gc>,
+) -> Result<Avm2Value<'gc>, Error<'gc>> {
+    let multiname = public_name(activation, name);
+    let has_property = object.has_property(&multiname);
+    let found = if has_property || object.as_display_object().is_none() {
+        Avm2Value::from(object).get_property(&multiname, activation)
+    } else {
+        Ok(Avm2Value::Undefined)
+    };
+    match found {
+        Ok(value) if has_property => Ok(value),
+        // Scaleform says nothing of errors here.
+        _ if is_container(object) => {
+            Ok(child(object, name).map_or(Avm2Value::Undefined, Avm2Value::from))
+        }
+        found => found,
+    }
+}
+
+/// What is at a path of names with dots between them. It begins at the stage, or at the movie itself if the first name is
+/// `root`, `_root` or `_level0`. A path can also be the name of a class.
+pub fn variable(context: &mut UpdateContext<'_>, path: &str) -> Value {
+    run(context, |activation| {
+        let name = AvmString::new_utf8(activation.gc(), path);
+        let domain = activation.caller_domain().expect("`run` sets it");
+        if !path.is_empty() && domain.has_defined_value_handling_vector(activation, name) {
+            return domain.get_defined_value_handling_vector(activation, name);
+        }
+
+        let stage = activation.context.stage;
+        let mut names = path.split('.').peekable();
+        let is_root = names
+            .next_if(|name| matches!(*name, "root" | "_root" | "_level0"))
+            .is_some();
+        if !is_root {
+            names.next_if(|name| *name == "stage");
+        }
+        let mut names: Vec<_> = names.collect();
+        // A dot at the end says nothing, and two in a row have a name between them that nothing has.
+        names.pop_if(|name| name.is_empty());
+        let start = if is_root {
+            stage.root_clip().and_then(|root| root.object2())
+        } else {
+            stage.object2()
+        };
+        let mut found = start.map_or(Avm2Value::Undefined, Avm2Value::from);
+        for name in names {
+            let Some(object) = found.as_object() else {
+                // Scaleform gives `null` for what would be within something that is no object.
+                return Ok(Avm2Value::Null);
+            };
+            let name = AvmString::new_utf8(activation.gc(), name);
+            found = read(activation, object, name)?;
+            if matches!(found, Avm2Value::Undefined) && is_container(object) {
+                break;
+            }
+        }
+        Ok(found)
+    })
+}
+
+/// A variable of an object, or what is shown in it under this name.
+pub fn member(context: &mut UpdateContext<'_>, object: &ObjectHandle, name: &str) -> Value {
+    let object = object.clone();
+    run(context, |activation| {
+        let object = object.fetch(activation.context);
+        let name = AvmString::new_utf8(activation.gc(), name);
+        read(activation, object, name)
+    })
+}
+
+/// Sets a variable of an object. Nothing happens if something of this name is shown in it, or if it cannot have one.
+pub fn set_member(
+    context: &mut UpdateContext<'_>,
+    object: &ObjectHandle,
+    name: &str,
+    value: &Value,
+) {
+    run(context, |activation| {
+        let object = object.fetch(activation.context);
+        let name = AvmString::new_utf8(activation.gc(), name);
+        if child(object, name).is_none() {
+            let value = into_avm2(activation.context, value);
+            let name = public_name(activation, name);
+            Avm2Value::from(object).set_property(&name, value, activation)?;
+        }
+        Ok(Avm2Value::Undefined)
+    });
+}
+
+/// Makes an object of a class, by its name with its package, such as `flash.geom.Point` or `Vector.<int>`.
+pub fn construct(context: &mut UpdateContext<'_>, class: &str, arguments: &[Value]) -> Value {
+    run(context, |activation| {
+        let name = AvmString::new_utf8(activation.gc(), class);
+        let domain = activation.caller_domain().expect("`run` sets it");
+        let class = domain.get_defined_value_handling_vector(activation, name)?;
+        let arguments = all_into_avm2(activation.context, arguments);
+        class.construct(activation, FunctionArgs::from_slice(&arguments))
+    })
+}
+
+/// Makes an array.
+pub fn array(context: &mut UpdateContext<'_>, values: &[Value]) -> Value {
+    run(context, |activation| {
+        let values = all_into_avm2(activation.context, values);
+        Ok(ArrayObject::from_slice(activation.context, &values).into())
+    })
+}
+
+/// Makes a function that calls the [`Host`] by this name.
+pub fn function(context: &mut UpdateContext<'_>, name: &str) -> Value {
+    run(context, |activation| {
+        let maker = AvmString::new_utf8(activation.gc(), "__ruffle__::hostFunction");
+        let maker = QName::from_qualified_name(maker, activation.context);
+        let domain = activation.avm2().stage_domain();
+        let maker = domain.get_defined_value(activation, maker)?;
+        let name = AvmString::new_utf8(activation.gc(), name).into();
+        maker.call(
+            activation,
+            Avm2Value::Null,
+            FunctionArgs::from_slice(&[name]),
+        )
+    })
+}
+
+/// Calls a function of an object. Nothing happens if it has none of this name.
+pub fn invoke(
+    context: &mut UpdateContext<'_>,
+    object: &ObjectHandle,
+    function: &str,
+    arguments: &[Value],
+) -> Value {
+    run(context, |activation| {
+        let object = object.fetch(activation.context);
+        let name = AvmString::new_utf8(activation.gc(), function);
+        let name = public_name(activation, name);
+        if !object.has_property(&name) {
+            return Ok(Avm2Value::Undefined);
+        }
+        let arguments = all_into_avm2(activation.context, arguments);
+        let arguments = FunctionArgs::from_slice(&arguments);
+        Avm2Value::from(object).call_property(&name, arguments, activation)
+    })
+}
+
+fn all_into_avm2<'gc>(context: &UpdateContext<'gc>, values: &[Value]) -> Vec<Avm2Value<'gc>> {
+    values
+        .iter()
+        .map(|value| into_avm2(context, value))
+        .collect()
+}
diff --git a/core/src/lib.rs b/core/src/lib.rs
index 8853f65e0..34d0db289 100644
--- a/core/src/lib.rs
+++ b/core/src/lib.rs
@@ -29,6 +29,7 @@ pub mod focus_tracker;
 pub mod font;
 mod frame_lifecycle;
 pub mod fte;
+pub mod host;
 mod html;
 mod input;
 mod library;
-- 
2.43.0

```
