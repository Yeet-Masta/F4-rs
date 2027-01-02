package scaleform.gfx {
    import flash.display.InteractiveObject;
    import flash.display.Sprite;
    import flash.display.Stage;

    /** The focus of one player with one controller, which is all that the game has. */
    public final class FocusManager {
        public static var alwaysEnableArrowKeys:Boolean = false;
        public static var disableFocusKeys:Boolean = false;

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

        public static function findFocus(key:String, within:Object = null, isLoop:Boolean = false,
                from:Object = null, hasFocusable:Boolean = false, controller:uint = 0):InteractiveObject {
            return null;
        }

        public static function moveFocus(key:String, from:InteractiveObject = null, hasFocusable:Boolean = false,
                controller:uint = 0):InteractiveObject {
            return null;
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
