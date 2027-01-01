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
            ExternalInterface.addCallback("offer", offer);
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

        /** Gives an object a function that calls the game. */
        private function offer(path:String, name:String):Boolean {
            var found:Array = find(path);
            if (found.length == 0 || found[0] === null || found[0] === undefined) {
                return false;
            }
            found[0][name] = function(...values):* {
                return decode(ExternalInterface.call("game", name, values.map(encoded)));
            };
            return true;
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
            for each (var declared:XML in description.variable + description.accessor.(@access != "writeonly")) {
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
