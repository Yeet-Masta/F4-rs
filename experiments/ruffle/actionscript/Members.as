package {
    /** Has a variable of each kind that a class can give to its objects. */
    public class Members {
        public var plain:int = 1;
        public const fixed:int = 1;

        public function get onlyRead():int {
            return 1;
        }

        public function set onlySet(value:int):void {
        }

        public function get readFirst():int {
            return 1;
        }

        public function set readFirst(value:int):void {
        }

        public function set setFirst(value:int):void {
        }

        public function get setFirst():int {
            return 1;
        }

        public function get readAnything():* {
            return 1;
        }

        public function set readAnything(value:int):void {
        }

        public function set setAnything(value:int):void {
        }

        public function get setAnything():* {
            return 1;
        }
    }
}
