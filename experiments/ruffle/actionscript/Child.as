package {
    /** Has private names that its `Parent` has too. */
    public class Child extends Parent {
        private static var shared:String = "child";

        private var kept:String = "child";
        private var number:String = "child";

        private function who():String {
            return "child";
        }

        private function get asked():String {
            return "child";
        }

        /** What the child sees. */
        public function fromChild():Array {
            return [kept, number, who(), this.who(), asked, shared];
        }
    }
}
