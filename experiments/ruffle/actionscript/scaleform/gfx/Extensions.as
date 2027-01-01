package scaleform.gfx {
    import flash.display.DisplayObject;
    import flash.display.InteractiveObject;
    import flash.display.Stage;
    import flash.events.Event;
    import flash.external.ExternalInterface;
    import flash.geom.Point;
    import flash.geom.Rectangle;

    /** What Scaleform says about itself, and its general settings. Movies bring an empty class of this name along. */
    public final class Extensions {
        public static const EDGEAA_INHERIT:uint = 0;
        public static const EDGEAA_ON:uint = 1;
        public static const EDGEAA_OFF:uint = 2;
        public static const EDGEAA_DISABLE:uint = 3;

        public static var enabled:Boolean = false;
        public static var isGFxPlayer:Boolean = true;
        /** A function that is called with everything that comes onto the screen. */
        public static var CLIK_addedToStageCallback:Function;
        public static var gfxProcessSound:Function;

        private static var screen:Stage;
        private static var isInvisibleStopped:Boolean = false;

        /** Called by the program, and not by movies. */
        public static function begin(stage:Stage):void {
            screen = stage;
            screen.addEventListener(Event.ADDED_TO_STAGE, tellClik, true);
        }

        private static function tellClik(event:Event):void {
            if (CLIK_addedToStageCallback != null) {
                CLIK_addedToStageCallback(event.target);
            }
        }

        /** Whether clips that cannot be seen stop. */
        public static function get noInvisibleAdvance():Boolean {
            return isInvisibleStopped;
        }

        public static function set noInvisibleAdvance(isStopped:Boolean):void {
            isInvisibleStopped = isStopped;
            ExternalInterface.call("setNoInvisibleAdvance", isStopped);
        }

        public static function get isScaleform():Boolean {
            return true;
        }

        public static function get numControllers():uint {
            return 1;
        }

        public static function get visibleRect():Rectangle {
            return new Rectangle(0, 0, screen.stageWidth, screen.stageHeight);
        }

        public static function getTopMostEntity(x:Number, y:Number, testAll:Boolean = true):DisplayObject {
            var below:Array = screen.getObjectsUnderPoint(new Point(x, y));
            while (below.length > 0) {
                var thing:DisplayObject = below.pop();
                while (thing != null && !(thing is InteractiveObject)) {
                    thing = thing.parent;
                }
                if (thing != null && (testAll || thing.hasEventListener("click"))) {
                    return thing;
                }
            }
            return null;
        }

        public static function getMouseTopMostEntity(testAll:Boolean = true, mouseIndex:uint = 0):DisplayObject {
            return getTopMostEntity(screen.mouseX, screen.mouseY, testAll);
        }

        public static function setEdgeAAMode(thing:DisplayObject, mode:uint):void {
        }

        public static function getEdgeAAMode(thing:DisplayObject):uint {
            return EDGEAA_INHERIT;
        }

        public static function setIMEEnabled(field:Object, isEnabled:Boolean):void {
        }

        public static function setMouseCursorType(cursor:String, mouseIndex:uint = 0):void {
        }

        public static function getMouseCursorType(mouseIndex:uint = 0):String {
            return "";
        }
    }
}
