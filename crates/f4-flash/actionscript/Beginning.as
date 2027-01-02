package {
    import flash.display.Sprite;
    import flash.events.Event;

    import scaleform.gfx.Extensions;
    import scaleform.gfx.FocusManager;

    /** Sits in the first frame of every movie, tells Scaleform's classes what the stage is, and leaves it at once. */
    public class Beginning extends Sprite {
        private static var isOver:Boolean = false;

        public function Beginning() {
            if (stage != null) {
                begin(null);
            } else {
                addEventListener(Event.ADDED_TO_STAGE, begin);
            }
        }

        private function begin(event:Event):void {
            removeEventListener(Event.ADDED_TO_STAGE, begin);
            // A timeline that starts again puts another one here.
            if (!isOver) {
                isOver = true;
                Extensions.begin(stage);
                FocusManager.begin(stage);
            }
            if (parent != null) {
                parent.removeChild(this);
            }
        }
    }
}
