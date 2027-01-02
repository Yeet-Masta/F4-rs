package {
    /** Has private names that its `Child` has too. */
    public class Parent {
        private static var shared:String = "parent";

        private var kept:String = "parent";
        private var number:int = 1;
        private var closure:Function;

        public function Parent() {
            closure = who;
        }

        private function who():String {
            return "parent";
        }

        private function get asked():String {
            return "parent";
        }

        private function onlyHere():String {
            return "parent";
        }

        /** What the parent sees. */
        public function fromParent():Array {
            return [kept, number, who(), this.who(), closure(), asked, onlyHere(), shared];
        }
    }
}
