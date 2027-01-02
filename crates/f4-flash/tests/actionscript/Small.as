package {
    import flash.display.Bitmap;
    import flash.display.Loader;
    import flash.display.MovieClip;
    import flash.events.Event;
    import flash.events.IOErrorEvent;
    import flash.net.URLLoader;
    import flash.net.URLRequest;
    import flash.text.TextField;
    import flash.text.TextFormat;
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
                hide(getChildByName("clip") as MovieClip);
                var field:TextField = new TextField();
                field.text = "$OK";
                ask("text " + field.text);
                ask("stage " + extensions.visibleRect.width + " x " + extensions.visibleRect.height);
                loadMap();
                addEventListener(Event.RENDER, drawn);
                stage.invalidate();
            }
            if (framesSeen == 4) {
                ask("hidden clip in frame " + MovieClip(getChildByName("clip")).currentFrame);
            }
        }

        /** Stops a clip, as movies can want it for all that cannot be seen. */
        private function hide(clip:MovieClip):void {
            clip.visible = false;
            extensions.noInvisibleAdvance = true;
        }

        private function loadMap():void {
            var loader:Loader = new Loader();
            loader.contentLoaderInfo.addEventListener(Event.COMPLETE, function(event:Event):void {
                var map:Bitmap = Bitmap(loader.content);
                var pixel:uint = map.bitmapData.getPixel32(1, 0);
                ask("map " + map.width + " x " + map.height + " with " + pixel.toString(16));
                var plain:TextField = fieldWith("A", false);
                var bold:TextField = fieldWith("B", true);
                ask("text " + plain.textWidth + " and " + bold.textWidth + " wide, " + plain.textHeight + " high");
                loadTwice();
            });
            loader.load(new URLRequest("img://Map"));
        }

        /** Two parts want the same file at the same time. */
        private function loadTwice():void {
            var count:int = 0;
            for (var i:int = 0; i < 2; i++) {
                var loader:URLLoader = new URLLoader();
                loader.addEventListener(Event.COMPLETE, function(event:Event):void {
                    count++;
                    ask("loaded " + count + " times");
                });
                loader.load(new URLRequest("same"));
            }
        }

        private function fieldWith(text:String, isBold:Boolean):TextField {
            var field:TextField = new TextField();
            field.defaultTextFormat = new TextFormat("$Some_Font", 20, 0, isBold);
            field.text = text;
            return field;
        }

        private function drawn(event:Event):void {
            ask("drawn");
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
