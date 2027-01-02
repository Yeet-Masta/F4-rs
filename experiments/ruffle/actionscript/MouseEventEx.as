package scaleform.gfx {
    import flash.events.MouseEvent;

    /** What movies bring along in place of Scaleform's own class, which the game has under this name. */
    public final class MouseEventEx extends MouseEvent {
        public static const LEFT_BUTTON:uint = 0;
        public static const RIGHT_BUTTON:uint = 1;
        public static const MIDDLE_BUTTON:uint = 2;

        public var mouseIdx:uint = 0;
        public var nestingIdx:uint = 0;
        public var buttonIdx:uint = 0;

        public function MouseEventEx(type:String) {
            super(type);
        }
    }
}
