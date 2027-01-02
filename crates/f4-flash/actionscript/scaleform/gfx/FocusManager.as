package scaleform.gfx {
    import flash.display.DisplayObjectContainer;
    import flash.display.InteractiveObject;
    import flash.display.Sprite;
    import flash.display.Stage;
    import flash.geom.Point;
    import flash.geom.Rectangle;

    /** The focus of one player with one controller, which is all that the game has. */
    public final class FocusManager {
        public static var alwaysEnableArrowKeys:Boolean = false;
        public static var disableFocusKeys:Boolean = false;

        private static const KEYS:Array = ["up", "down", "left", "right", "tab", "shifttab"];

        private static var screen:Stage;
        private static var modalClip:Sprite;

        /** Called by the program, and not by movies. */
        public static function begin(stage:Stage):void {
            screen = stage;
        }

        public static function get numFocusGroups():uint {
            return 1;
        }

        public static function getFocus(controller:uint = 0):InteractiveObject {
            return screen.focus;
        }

        public static function setFocus(thing:InteractiveObject, controller:uint = 0):void {
            screen.focus = thing;
        }

        /**
         * What would get the focus if somebody pressed a key: `up`, `down`, `left`, `right`, `tab` or `shifttab`.
         *
         * Only what is within a clip counts, if there is one. With `isLoop`, it goes on at the other end if there is nothing
         * in this direction. With `hasFocusable`, things count that the key Tab does not come to.
         */
        public static function findFocus(key:String, within:DisplayObjectContainer = null, isLoop:Boolean = false,
                from:InteractiveObject = null, hasFocusable:Boolean = false, controller:uint = 0):InteractiveObject {
            if (!Extensions.enabled || KEYS.indexOf(key) < 0) {
                return null;
            }
            var start:InteractiveObject = from != null ? from : screen.focus;
            var order:Array = inOrder(within != null ? within : modalClip, hasFocusable);
            var found:InteractiveObject = next(key, start, order, order.indexOf(start));
            if (found != null && found != start) {
                return found;
            }
            return isLoop && order.length > 0 ? firstFrom(key, order) : null;
        }

        /** Gives the focus to what [findFocus] would find, and gives that back. */
        public static function moveFocus(key:String, from:InteractiveObject = null, hasFocusable:Boolean = false,
                controller:uint = 0):InteractiveObject {
            if (!Extensions.enabled) {
                return null;
            }
            var order:Array = inOrder(modalClip, hasFocusable);
            // `from` is only where the way begins. The order begins with what has the focus.
            var start:InteractiveObject = from != null ? from : screen.focus;
            var found:InteractiveObject = next(key, start, order, order.indexOf(screen.focus));
            if (found != null) {
                screen.focus = found;
            }
            return found;
        }

        /** All that can have the focus, in the order of the key Tab. */
        private static function inOrder(within:DisplayObjectContainer, hasFocusable:Boolean):Array {
            var things:Array = [];
            collect(within != null ? within : screen, hasFocusable, things);
            var indexed:Array = things.filter(function(thing:InteractiveObject, place:int, all:Array):Boolean {
                return thing.tabIndex > 0;
            });
            if (indexed.length > 0) {
                // Things without a number do not count as soon as one has one.
                return indexed.sortOn("tabIndex", Array.NUMERIC);
            }
            things.sort(byRows);
            return things;
        }

        /** From top to bottom, and from left to right for what is as high: with its top, its bottom or its middle. */
        private static function byRows(one:InteractiveObject, other:InteractiveObject):Number {
            const AS_HIGH:Number = 1;
            var first:Rectangle = one.getBounds(screen);
            var second:Rectangle = other.getBounds(screen);
            var below:Number = first.y + first.height / 2 - second.y - second.height / 2;
            if (Math.abs(first.y - second.y) <= AS_HIGH || Math.abs(first.bottom - second.bottom) <= AS_HIGH
                    || Math.abs(below) <= AS_HIGH) {
                return first.x + first.width / 2 - second.x - second.width / 2;
            }
            return below;
        }

        private static function collect(within:DisplayObjectContainer, hasFocusable:Boolean, things:Array):void {
            if (!within.tabChildren) {
                return;
            }
            for (var index:int = 0; index < within.numChildren; index++) {
                var thing:InteractiveObject = within.getChildAt(index) as InteractiveObject;
                if (thing == null || !thing.visible) {
                    continue;
                }
                var sprite:Sprite = thing as Sprite;
                if (thing.tabEnabled || thing.tabIndex > 0 || (hasFocusable && sprite != null && sprite.buttonMode)) {
                    things.push(thing);
                }
                if (thing is DisplayObjectContainer) {
                    collect(DisplayObjectContainer(thing), hasFocusable, things);
                }
            }
        }

        private static function next(key:String, start:InteractiveObject, order:Array, place:int):InteractiveObject {
            switch (key) {
                case "tab":
                    return order.length == 0 ? null : order[(place + 1) % order.length];
                case "shifttab":
                    return order.length == 0 ? null : order[(place <= 0 ? order.length : place) - 1];
                case "up":
                case "down":
                case "left":
                case "right":
                    return start == null ? null : beside(key, start, order, place);
            }
            return null;
        }

        /**
         * The nearest thing in a direction. What is straight in front, by at least two pixels of its width, comes before
         * all others.
         */
        private static function beside(key:String, start:InteractiveObject, order:Array, place:int):InteractiveObject {
            const STRAIGHT:Number = 2;
            const THINNEST:Number = 3;
            var origin:Rectangle = ahead(key, start);
            var isForward:Boolean = key == "down" || key == "right";
            var best:InteractiveObject = place < 0 ? null : order[place];
            var bestWay:Point = null;
            var isBestStraight:Boolean = false;
            if (place < 0 && !isForward) {
                place = 0;
            }
            // If the start is not in the order, the last one is left out, as in Scaleform.
            for (var step:int = 1; step < order.length; step++) {
                var index:int = place + (isForward ? step : -step);
                var thing:InteractiveObject = order[(index % order.length + order.length) % order.length];
                var area:Rectangle = ahead(key, thing);
                var shared:Number = Math.min(area.bottom, origin.bottom) - Math.max(area.top, origin.top);
                var isStraight:Boolean = area.right > origin.right && shared >= STRAIGHT;
                var way:Point;
                if (isStraight && !isBestStraight) {
                    best = thing;
                    bestWay = wayTo(origin, area);
                    isBestStraight = true;
                    continue;
                }
                if (isBestStraight && !isStraight || Math.round(area.right - Math.max(area.left, origin.right)) <= THINNEST) {
                    continue;
                }
                way = wayTo(origin, area);
                var isNearer:Boolean = bestWay == null;
                if (!isNearer) {
                    isNearer = isBestStraight
                        ? Math.abs(way.x) < Math.abs(bestWay.x) || way.x == bestWay.x && Math.abs(way.y) < Math.abs(bestWay.y)
                        : way.x * way.x + way.y * way.y < bestWay.x * bestWay.x + bestWay.y * bestWay.y;
                }
                if (isNearer) {
                    best = thing;
                    bestWay = way;
                }
            }
            return best;
        }

        /** The place of a thing on the stage, turned so that the direction of a key goes to the right. */
        private static function ahead(key:String, thing:InteractiveObject):Rectangle {
            var area:Rectangle = thing.getBounds(screen);
            switch (key) {
                case "left":
                    return new Rectangle(-area.right, area.y, area.width, area.height);
                case "down":
                    return new Rectangle(area.y, area.x, area.height, area.width);
                case "up":
                    return new Rectangle(-area.bottom, area.x, area.height, area.width);
                default:
                    return area;
            }
        }

        /** From the middle of the edge in front to the middle of that of another thing. */
        private static function wayTo(origin:Rectangle, area:Rectangle):Point {
            return new Point(Math.floor(Math.max(area.left, origin.right) - origin.right),
                Math.floor(area.y + area.height / 2 - origin.y - origin.height / 2));
        }

        /** The thing nearest to the edge at which a key would come in again. */
        private static function firstFrom(key:String, order:Array):InteractiveObject {
            if (key == "tab" || key == "shifttab") {
                return key == "tab" ? order[0] : order[order.length - 1];
            }
            var first:InteractiveObject = order[0];
            for each (var thing:InteractiveObject in order) {
                if (ahead(key, thing).left < ahead(key, first).left) {
                    first = thing;
                }
            }
            return first;
        }

        public static function setControllerFocusGroup(controller:uint, group:uint):Boolean {
            return group == 0;
        }

        public static function getControllerFocusGroup(controller:uint):uint {
            return 0;
        }

        public static function getControllerMaskByFocusGroup(group:uint):uint {
            return group == 0 ? 1 : 0;
        }

        public static function setFocusGroupMask(thing:InteractiveObject, mask:uint):void {
        }

        public static function getFocusGroupMask(thing:InteractiveObject):uint {
            return 1;
        }

        public static function setModalClip(clip:Sprite, controller:uint = 0):void {
            modalClip = clip;
        }

        public static function getModalClip(controller:uint = 0):Sprite {
            return modalClip;
        }
    }
}
