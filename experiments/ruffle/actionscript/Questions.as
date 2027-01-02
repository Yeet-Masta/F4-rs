package {
    import flash.display.DisplayObject;
    import flash.display.DisplayObjectContainer;
    import flash.display.MovieClip;
    import flash.display.Sprite;
    import flash.display.Stage;
    import flash.events.Event;
    import flash.external.ExternalInterface;
    import flash.text.TextField;
    import flash.utils.describeType;
    import flash.utils.getDefinitionByName;

    import scaleform.gfx.Extensions;
    import scaleform.gfx.FocusManager;

    /**
     * Sits in the first frame of a movie, answers the questions of the program, and leaves the screen at once.
     *
     * The program and this class exchange values as lists that begin with the name of their kind, as the interface of the
     * player knows neither things on the screen nor functions. `values.rs` has the other half.
     */
    public class Questions extends Sprite {
        /** How many objects within each other are looked at. */
        private static const DEEPEST:int = 5;

        /**
         * The classes of the menus that have the function for setting a variable before the one for reading it. Nothing
         * here tells their order.
         */
        private static const SET_FIRST:Array = ["ListInfoObject", "Members"];

        /** Stands for a child that the player does not give out. */
        private static const MISSING:Array = ["(missing)", "", false, [0, 0, 0, 0, 0, 0], null, -1, []];

        /** All answers and questions end when this is lost, as the player does not keep what is not shown. */
        private static var asked:Questions;

        private var screen:Stage;

        public function Questions() {
            if (asked != null) {
                // A timeline that starts again puts another one here.
                addEventListener(Event.ADDED_TO_STAGE, leave);
                return;
            }
            asked = this;
            ExternalInterface.addCallback("shown", shown);
            ExternalInterface.addCallback("variable", variable);
            ExternalInterface.addCallback("set", setVariable);
            ExternalInterface.addCallback("call", callFunction);
            ExternalInterface.addCallback("act", act);
            if (stage != null) {
                begin(null);
            } else {
                addEventListener(Event.ADDED_TO_STAGE, begin);
            }
        }

        private function begin(event:Event):void {
            screen = stage;
            Extensions.begin(screen);
            FocusManager.begin(screen);
            var extender:* = ExternalInterface.call("extender");
            if (extender != null) {
                extend(extender);
            }
            leave(event);
        }

        private function leave(event:Event):void {
            removeEventListener(Event.ADDED_TO_STAGE, begin);
            removeEventListener(Event.ADDED_TO_STAGE, leave);
            if (parent != null) {
                parent.removeChild(this);
            }
        }

        /** What is at a path of names, as a list with it, or an empty one if there is nothing. */
        private function find(path:String):Array {
            var names:Array = path.split(".");
            var first:String = names.shift();
            var found:* = first == "_root" ? screen.getChildAt(0) : screen.getChildByName(first);
            if (found == null) {
                return [];
            }
            return follow(found, names);
        }

        private static function follow(found:*, names:Array):Array {
            for each (var name:String in names) {
                if (!has(found, name)) {
                    return [];
                }
                found = found[name];
            }
            return [found];
        }

        private static function has(object:*, name:String):Boolean {
            return object !== null && object !== undefined && name in Object(object);
        }

        private function variable(path:String):Array {
            try {
                return find(path).map(encoded);
            } catch (error:Error) {
                complain(error);
            }
            return [];
        }

        private function setVariable(path:String, name:String, value:Array):Boolean {
            try {
                var found:Array = find(path);
                if (found.length == 0 || found[0] === null || found[0] === undefined) {
                    return false;
                }
                found[0][name] = decode(value);
                return true;
            } catch (error:Error) {
                complain(error);
            }
            return false;
        }

        private function callFunction(path:String, name:String, values:Array):Array {
            try {
                var found:Array = find(path);
                if (found.length == 0 || !has(found[0], name)) {
                    return [];
                }
                return [encode(found[0][name].apply(found[0], values.map(decoded)), 0)];
            } catch (error:Error) {
                complain(error);
            }
            return [];
        }

        /** What the game has kept from its calls, by the names that it gave. */
        private const kept:Object = {};

        /** Does what the game wants, and gives an error as text if it cannot be done. */
        private function act(action:Array):String {
            return perform(action, []);
        }

        private function perform(action:Array, values:Array):String {
            try {
                var found:Array = target(action[1], values);
                if (found.length == 0 || found[0] === null || found[0] === undefined) {
                    return "there is no object at " + action[1];
                }
                var object:* = found[0];
                switch (action[0]) {
                    case "keep":
                        kept[action[2]] = object;
                        break;
                    case "set":
                        for each (var variable:Array in action[2]) {
                            object[variable[0]] = decode(variable[1]);
                        }
                        break;
                    case "fill":
                        object.length = 0;
                        for each (var item:Array in action[2]) {
                            object.push(decode(item));
                        }
                        break;
                    case "call":
                        object[action[2]].apply(object, action[3].map(decoded));
                        break;
                }
                return null;
            } catch (error:Error) {
                return error.toString();
            }
            return null;
        }

        /** An object as the game names it: where the way to it begins, and the names on the way. */
        private function target(way:Array, values:Array):Array {
            if (way[0] == "movie") {
                return find(way[2]);
            }
            var start:* = way[0] == "argument" ? values[way[1]] : kept[way[1]];
            return follow(start, way[2] == "" ? [] : way[2].split("."));
        }

        /**
         * Puts the object of a script extender at the root, and tells the movie of it. In the game, this comes before the
         * first frame. Here it comes with it, and still before any file that the movie asks for.
         */
        private function extend(value:Array):void {
            const CREATED:String = "onF4SEObjCreated";
            try {
                var root:* = screen.getChildAt(0);
                var extender:* = decode(value);
                root["f4se"] = extender;
                if (has(root, CREATED)) {
                    root[CREATED](extender);
                }
                for (var index:int = 0; index < root.numChildren; index++) {
                    var child:* = root.getChildAt(index);
                    if (has(child, CREATED)) {
                        child[CREATED](extender);
                    }
                }
                root.dispatchEvent(new Event("F4SE::Initialized", true, false));
            } catch (error:Error) {
                ExternalInterface.call("failure", "extend", error.toString());
            }
        }

        /** A function that calls the game, which does something and then gives a result. */
        private static function gameFunction(name:String):Function {
            return function(...values):* {
                var answer:Array = ExternalInterface.call("game", name, values.map(encoded));
                for each (var action:Array in answer[0]) {
                    var failure:String = asked.perform(action, values);
                    if (failure != null) {
                        ExternalInterface.call("failure", name, failure);
                    }
                }
                return decode(answer[1]);
            };
        }

        /** A new object. Classes of ActionScript take their arguments one by one only. */
        private static function make(name:String, values:Array):* {
            const kind:Class = Class(getDefinitionByName(name));
            switch (values.length) {
                case 0:
                    return new kind();
                case 1:
                    return new kind(values[0]);
                case 2:
                    return new kind(values[0], values[1]);
                case 3:
                    return new kind(values[0], values[1], values[2]);
                default:
                    throw new ArgumentError("no class here needs so much: " + name);
            }
        }

        private static function complain(error:Error):void {
            ExternalInterface.call("error", error.toString());
        }

        private static function encoded(value:*, index:int, list:Array):Array {
            return encode(value, 0);
        }

        private static function decoded(value:*, index:int, list:Array):* {
            return decode(value);
        }

        private static function encode(value:*, depth:int):Array {
            if (value === undefined) {
                return ["nothing"];
            }
            if (value === null) {
                return ["null"];
            }
            if (value is Boolean) {
                return ["bool", value];
            }
            if (value is Number) {
                return ["number", value];
            }
            if (value is String) {
                return ["text", value];
            }
            if (value is Function) {
                return ["function"];
            }
            if (value is DisplayObject) {
                return ["shown", DisplayObject(value).name];
            }
            if (depth == DEEPEST) {
                return ["deep"];
            }
            if (value is Array) {
                var items:Array = [];
                for each (var item:* in value) {
                    items.push(encode(item, depth + 1));
                }
                return ["list", items];
            }
            return ["object", membersOf(value, depth + 1)];
        }

        private static function membersOf(object:*, depth:int):Array {
            var members:Array = [];
            for (var name:String in object) {
                members.push([name, encode(object[name], depth)]);
            }
            var description:XML = describeType(object);
            // The game does not list what can be set and read if its class has the function for setting first.
            var isSetFirst:Boolean = SET_FIRST.indexOf(String(description.@name)) >= 0;
            var accessors:XMLList = description.accessor.(@access == "readonly" || (@access == "readwrite" && !isSetFirst));
            for each (var declared:XML in description.variable + description.constant + accessors) {
                members.push([String(declared.@name), encode(object[declared.@name], depth)]);
            }
            return members;
        }

        private static function decode(value:*):* {
            switch (value[0]) {
                case "nothing":
                    return undefined;
                case "null":
                    return null;
                case "gameFunction":
                    return gameFunction(value[1]);
                case "new":
                    return make(value[1], value[2].map(decoded));
                case "list":
                    return value[1].map(decoded);
                case "object":
                    var object:Object = {};
                    for each (var member:Array in value[1]) {
                        object[member[0]] = decode(member[1]);
                    }
                    return object;
                default:
                    return value[1];
            }
        }

        private function shown():Array {
            return look(screen);
        }

        /** In the order of `values::shown`. */
        private static function look(thing:DisplayObject):Array {
            var children:Array = [];
            var container:DisplayObjectContainer = thing as DisplayObjectContainer;
            if (container != null) {
                for (var index:int = 0; index < container.numChildren; index++) {
                    var child:DisplayObject = container.getChildAt(index);
                    // Flash gives nothing for some things, and our list has to show that.
                    children.push(child == null ? MISSING : look(child));
                }
            }
            var clip:MovieClip = thing as MovieClip;
            var field:TextField = thing as TextField;
            var isStage:Boolean = thing is Stage;
            return [
                isStage ? null : thing.name,
                thing.toString(),
                isStage || thing.visible,
                [thing.x, thing.y, thing.scaleX, thing.scaleY, thing.rotation, thing.alpha],
                field == null ? null : field.text,
                clip == null ? -1 : clip.currentFrame,
                children
            ];
        }
    }
}
