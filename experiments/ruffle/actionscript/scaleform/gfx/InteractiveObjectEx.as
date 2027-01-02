package scaleform.gfx {
    import flash.display.InteractiveObject;

    public class InteractiveObjectEx extends DisplayObjectEx {
        public static function setHitTestDisable(thing:InteractiveObject, isDisabled:Boolean):void {
            thing.mouseEnabled = !isDisabled;
        }

        public static function getHitTestDisable(thing:InteractiveObject):Boolean {
            return !thing.mouseEnabled;
        }

        public static function setTopmostLevel(thing:InteractiveObject, isTopmost:Boolean):void {
        }

        public static function getTopmostLevel(thing:InteractiveObject):Boolean {
            return false;
        }
    }
}
