package hudframework {
    /** What HUDFramework wants of each movie that it loads into the HUD. */
    public interface IHUDWidget {
        function processMessage(command:String, words:Array):void;
    }
}
