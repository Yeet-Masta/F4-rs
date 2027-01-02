package {
    import flash.display.MovieClip;
    import flash.text.TextField;

    import hudframework.IHUDWidget;

    /** A movie of our own for HUDFramework. It shows what it is told, and moves a part of the HUD away. */
    public class Widget extends MovieClip implements IHUDWidget {
        public var told:TextField = new TextField();

        public function Widget() {
            told.name = "told";
            addChild(told);
        }

        public function processMessage(command:String, words:Array):void {
            trace("[Widget] " + command + ": " + words.join(", "));
            switch (command) {
                case "1":
                    told.text = words.join(" ");
                    break;
                case "3":
                    trace("[Widget] frames of the mark: " + new Mark().totalFrames);
                    break;
                case "2":
                    stage.getChildAt(0)["BottomCenterGroup_mc"].CompassWidget_mc.y += Number(words[0]);
                    break;
            }
        }
    }
}
