package scaleform.gfx {
    import flash.display.DisplayObject;

    /** Hints for the renderer, which change nothing that a script sees. */
    public class DisplayObjectEx {
        public static function disableBatching(thing:DisplayObject, isDisabled:Boolean):void {
        }

        public static function isBatchingDisabled(thing:DisplayObject):Boolean {
            return false;
        }

        public static function setRendererString(thing:DisplayObject, text:String):void {
        }

        public static function getRendererString(thing:DisplayObject):String {
            return null;
        }

        public static function setRendererFloat(thing:DisplayObject, number:Number):void {
        }

        public static function getRendererFloat(thing:DisplayObject):Number {
            return NaN;
        }
    }
}
