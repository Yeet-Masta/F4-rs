package {
    import flash.display.Loader;
    import flash.display.MovieClip;
    import flash.events.Event;
    import flash.events.IOErrorEvent;
    import flash.net.URLLoader;
    import flash.net.URLRequest;
    import flash.utils.getDefinitionByName;

    /** Asks for files whose names say what it has seen. */
    public class Small extends MovieClip {
        private var framesSeen:int = 0;

        /** Found by its name, as the compiler would count on the class that this movie brings along. */
        private var extensions:Class = Class(getDefinitionByName("scaleform.gfx.Extensions"));

        public function Small() {
            addEventListener(Event.ENTER_FRAME, beginFrame);
            ask("scaleform " + extensions.isScaleform);
        }

        private function beginFrame(event:Event):void {
            framesSeen++;
            if (framesSeen == 1) {
                ask("stage " + extensions.visibleRect.width + " x " + extensions.visibleRect.height);
                new Loader().load(new URLRequest("img://Map"));
            }
        }

        private function ask(name:String):void {
            var loader:URLLoader = new URLLoader();
            loader.addEventListener(Event.COMPLETE, function(event:Event):void {
                ask("../got " + loader.data + " in frame " + currentFrame);
            });
            loader.addEventListener(IOErrorEvent.IO_ERROR, function(event:Event):void {
                ask("missing in frame " + currentFrame);
            });
            loader.load(new URLRequest(name));
        }
    }
}
