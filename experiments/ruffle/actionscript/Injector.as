package {
    import flash.display.DisplayObjectContainer;
    import flash.display.Loader;
    import flash.display.Sprite;
    import flash.events.Event;
    import flash.net.URLRequest;
    import flash.system.ApplicationDomain;
    import flash.system.LoaderContext;

    /**
     * Loads HUDFramework into the HUD. The package that we have lacks what does this for players, so that this takes its
     * place, in both players.
     */
    public class Injector extends Sprite {
        private const loader:Loader = new Loader();

        public function Injector() {
            addEventListener(Event.ADDED_TO_STAGE, load);
        }

        private function load(event:Event):void {
            removeEventListener(Event.ADDED_TO_STAGE, load);
            loader.contentLoaderInfo.addEventListener(Event.COMPLETE, show);
            loader.load(new URLRequest("HUDFramework.swf"), new LoaderContext(false, ApplicationDomain.currentDomain));
        }

        private function show(event:Event):void {
            DisplayObjectContainer(stage.getChildAt(0)).addChild(loader.content);
        }
    }
}
