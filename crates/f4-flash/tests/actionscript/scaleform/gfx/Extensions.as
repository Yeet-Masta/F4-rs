package scaleform.gfx {
    import flash.geom.Rectangle;

    /** Movies for the game bring a class like this along, which does nothing. */
    public final class Extensions {
        public static function get isScaleform():Boolean {
            return false;
        }

        public static function get visibleRect():Rectangle {
            return null;
        }
    }
}
