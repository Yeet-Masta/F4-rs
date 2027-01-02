package {
    import flash.display.MovieClip;

    /** Makes a film for itself when it is made. */
    public class Nest extends MovieClip {
        public function Nest() {
            addChild(new Film());
        }
    }
}
