package {
    import flash.display.MovieClip;
    import flash.display.Sprite;
    import flash.events.Event;
    import flash.geom.ColorTransform;
    import flash.geom.Rectangle;
    import flash.system.ApplicationDomain;
    import flash.text.TextField;
    import flash.text.TextFormat;
    import flash.utils.Timer;
    import flash.utils.getDefinitionByName;

    /** Each function tries something that Scaleform does in another way than Flash. */
    public class Trials extends Sprite {
        private static var kept:int = 7;

        private var depth:int = 0;

        /** How deep a function gets that calls itself without end. */
        public function deepest():Array {
            depth = 0;
            try {
                deeper();
            } catch (error:Error) {
                return [depth, error.errorID];
            }
            return [depth, 0];
        }

        private function deeper():void {
            depth++;
            deeper();
        }

        /** The same by way of events, which the player itself sends. */
        public function deepestEvent():Boolean {
            depth = 0;
            addEventListener("again", sendAgain);
            dispatchEvent(new Event("again"));
            removeEventListener("again", sendAgain);
            return depth > 10 && depth < 129;
        }

        private function sendAgain(event:Event):void {
            depth++;
            if (depth < 1000) {
                dispatchEvent(new Event("again"));
            }
        }

        /** A variable of the class, asked of one of its things. */
        public function staticOfThing():* {
            var thing:Object = this;
            return tried(function():* {
                return thing.kept;
            });
        }

        public function nullOfClip():* {
            var clip:MovieClip = new MovieClip();
            return tried(function():* {
                return clip[null];
            });
        }

        public function nullOfSprite():* {
            var sprite:Sprite = new Sprite();
            return tried(function():* {
                return sprite[null];
            });
        }

        public function missingOfSprite():* {
            var sprite:Sprite = new Sprite();
            return tried(function():* {
                return sprite["nothing"];
            });
        }

        public function missingOfNumber():* {
            var number:* = 5;
            return tried(function():* {
                return number["nothing"];
            });
        }

        public function missingOfText():* {
            var text:* = "five";
            return tried(function():* {
                return text["nothing"];
            });
        }

        public function missingOfClass():* {
            var kind:* = Sprite;
            return tried(function():* {
                return kind["nothing"];
            });
        }

        public function missingFunction():* {
            var sprite:Sprite = new Sprite();
            return tried(function():* {
                return sprite["nothing"]();
            });
        }

        public function missingToSet():* {
            var sprite:Sprite = new Sprite();
            return tried(function():* {
                sprite["nothing"] = 5;
                return sprite["nothing"];
            });
        }

        public function missingClassByName():* {
            return tried(function():* {
                return getDefinitionByName("no.such.Thing");
            });
        }

        public function childOfOther():* {
            return tried(function():* {
                return [new Sprite().removeChild(new Sprite()) is Sprite];
            });
        }

        public function placeOfNoChild():* {
            return tried(function():* {
                return new Sprite().getChildIndex(new Sprite());
            });
        }

        public function childAtNoPlace():* {
            return tried(function():* {
                return new Sprite().getChildAt(3);
            });
        }

        public function moveNoChild():* {
            return tried(function():* {
                new Sprite().setChildIndex(new Sprite(), 0);
                return "moved";
            });
        }

        /** Flash puts what the group has found between the parts. */
        public function splitByGroup():Array {
            return "a=b=c".split(new RegExp("(=)"));
        }

        /**
         * Measures a field after each change of its text or its settings: its place, its size, that of the text, and where
         * the first letter and line are.
         */
        public function fields():Array {
            const settings:Class = Class(getDefinitionByName("scaleform.gfx.TextFieldEx"));
            getDefinitionByName("scaleform.gfx.Extensions").enabled = true;
            var results:Array = [];
            for each (var text:String in ["Short", "A text that is a little too long for its field", "Three\nshort\nlines"]) {
                for each (var align:String in ["left", "center", "right"]) {
                    for each (var isWrapped:Boolean in [false, true]) {
                        for each (var change:Array in [["setVerticalAlign", "none"], ["setVerticalAlign", "top"],
                                ["setVerticalAlign", "center"], ["setVerticalAlign", "bottom"],
                                ["setVerticalAutoSize", "top"], ["setVerticalAutoSize", "center"],
                                ["setVerticalAutoSize", "bottom"], ["setVerticalAutoSize", "none"],
                                ["setTextAutoSize", "shrink"], ["setTextAutoSize", "fit"], ["setTextAutoSize", "none"],
                                ["autoSize", "left"], ["autoSize", "right"], ["autoSize", null]]) {
                            var field:TextField = new TextField();
                            addChild(field);
                            field.x = 10;
                            field.y = 100;
                            field.width = 200;
                            field.height = 50;
                            field.multiline = isWrapped;
                            field.wordWrap = isWrapped;
                            field.defaultTextFormat = new TextFormat("$MAIN_Font", 24, 0xFFFFFF, null, null, null, null, null,
                                align);
                            field.text = text;
                            if (change[0] == "autoSize") {
                                field.autoSize = change[1];
                            } else {
                                settings[change[0]](field, change[1]);
                            }
                            var first:Rectangle = field.getCharBoundaries(0);
                            results.push([[text.substr(0, 5), align, isWrapped, change[0], change[1]].join(" "),
                                field.x, field.y, field.width, field.height, field.textWidth, field.textHeight,
                                first.x, first.y, first.width, first.height, field.getLineMetrics(0).x,
                                field.getLineMetrics(0).width, field.getLineMetrics(0).height, field.getLineMetrics(0).ascent,
                                field.getLineMetrics(0).descent, field.getLineMetrics(0).leading,
                                field.getCharBoundaries(3).x, field.getCharBoundaries(text.length - 1) == null, settings.getVerticalAlign(field),
                                settings.getVerticalAutoSize(field), settings.getTextAutoSize(field)]);
                            removeChild(field);
                        }
                    }
                }
            }
            return results;
        }

        /** What is in a format that nobody has set. */
        public function formatOfNewField():Array {
            var format:TextFormat = new TextField().defaultTextFormat;
            return [format.font, format.size, format.color, format.bold, format.italic, format.underline, format.align,
                format.leftMargin, format.rightMargin, format.indent, format.leading, format.letterSpacing, format.kerning];
        }

        /** How wide four letters are with more and less room between them, as a format and as HTML say it. */
        public function spacedLetters():Array {
            var widths:Array = [];
            for each (var spacing:Number in [0, 0.2, 0.5, 0.9, 1, 1.5, 2, -0.6, -1]) {
                var field:TextField = new TextField();
                field.defaultTextFormat = new TextFormat("$MAIN_Font", 24);
                field.text = "Open";
                var format:TextFormat = new TextFormat();
                format.letterSpacing = spacing;
                field.setTextFormat(format);
                widths.push(field.textWidth);
                field.htmlText = "<font face='$MAIN_Font' size='24' letterspacing='" + spacing + "'>Open</font>";
                widths.push(field.textWidth);
            }
            return widths;
        }

        /** Milliseconds since 1970. */
        public function now():Number {
            return new Date().time;
        }

        /** What gets the focus next, from each of some buttons and for each key. */
        public function focusOfButtons():Array {
            const PLACES:Array = [[10, 10, 80, 20], [110, 12, 80, 20], [210, 30, 60, 50], [10, 60, 80, 20], [120, 70, 40, 90],
                [300, 10, 20, 200], [15, 120, 200, 15], [180, 180, 30, 30], [60, 220, 90, 20], [400, 400, 50, 50],
                // In one row, as their tops are as high, and the right one is the first here.
                [700, 300, 20, 20], [600, 300, 40, 120],
                // Near the one at 400, but aside, and far from it, but straight to the left.
                [330, 345, 40, 40], [100, 410, 40, 40]];
            const KEYS:Array = ["up", "down", "left", "right", "tab", "shifttab", "nothing"];
            const manager:Class = Class(getDefinitionByName("scaleform.gfx.FocusManager"));
            getDefinitionByName("scaleform.gfx.Extensions").enabled = true;
            var holder:Sprite = new Sprite();
            addChild(holder);
            var buttons:Array = [];
            for each (var place:Array in PLACES) {
                var button:Sprite = new Sprite();
                button.graphics.beginFill(0xFFFFFF);
                button.graphics.drawRect(0, 0, place[2], place[3]);
                button.x = place[0];
                button.y = place[1];
                button.name = "button" + buttons.length;
                button.buttonMode = true;
                // The game's player would draw a yellow frame, and stops here when that is taken away.
                button.focusRect = false;
                holder.addChild(button);
                buttons.push(button);
            }
            // These do not count.
            buttons[6].visible = false;
            buttons[7].tabEnabled = false;
            var results:Array = [];
            for each (var isNumbered:Boolean in [false, true]) {
                if (isNumbered) {
                    buttons[4].tabIndex = 3;
                    buttons[0].tabIndex = 5;
                    buttons[8].tabIndex = 4;
                }
                for each (var start:Sprite in buttons) {
                    for each (var key:String in KEYS) {
                        for each (var isLoop:Boolean in [false, true]) {
                            var found:Object = manager.findFocus(key, holder, isLoop, start, false, 0);
                            results.push([[isNumbered, start.name, key, isLoop].join(" "), found == null ? null : found.name]);
                        }
                    }
                }
            }
            stage.focus = buttons[3];
            for each (key in KEYS) {
                found = manager.moveFocus(key, null, false, 0);
                results.push(["move " + key, found == null ? null : found.name, stage.focus == null ? null : stage.focus.name]);
            }
            removeChild(holder);
            return results;
        }

        /** Colors that a script has set, and what is left of them. */
        public function colorsBack():Array {
            var sprite:Sprite = new Sprite();
            sprite.transform.colorTransform = new ColorTransform(1 / 1024, 0.3, 2, 0.7, 10, -20, 300, 0);
            var back:ColorTransform = sprite.transform.colorTransform;
            return [back.redMultiplier, back.greenMultiplier, back.blueMultiplier, back.alphaMultiplier,
                back.redOffset, back.greenOffset, back.blueOffset, back.alphaOffset];
        }

        public function missingClass():* {
            return tried(function():* {
                return ApplicationDomain.currentDomain.getDefinition("no.such.Thing");
            });
        }

        /** Turns as they come back after a script has set them. */
        public function turnsBack():Array {
            var clip:Sprite = new Sprite();
            return [0, 90, 180, 181, 270, 310.5, 360, 400, 720, 1000, -90, -180, -181, -270, -400].map(
                function(turn:Number, index:int, all:Array):Array {
                    clip.rotation = turn;
                    var back:Number = clip.rotation;
                    clip.scaleX = 2;
                    return [turn, back, clip.rotation];
                });
        }

        /** Sends a running film to a place that it does not have. */
        public function goNowhere(way:String, place:*):* {
            var clip:Film = new Film();
            made = [clip];
            addChild(clip);
            clip.gotoAndPlay(3);
            return tried(function():* {
                clip[way](place);
                return clip.currentFrame;
            });
        }

        /** An object of a class, whose variables the program reads. */
        public function members():Members {
            return new Members();
        }

        /** What was made at some moment. */
        private var made:Array = [];

        /** Makes a film and a reel at the next moment of a kind: now, or when an event of a name comes. */
        public function makeAt(moment:String):void {
            made = [];
            var make:Function = function(event:Event = null):void {
                if (event) {
                    event.target.removeEventListener(event.type, make);
                }
                made = [new Film(), new Reel(), new Film(), new Nest()];
                // The last two are not shown.
                addChild(made[0]);
                addChild(made[1]);
            };
            switch (moment) {
                case "now":
                    make();
                    return;
                case "timer":
                    var timer:Timer = new Timer(1, 1);
                    timer.addEventListener("timer", make);
                    timer.start();
                    return;
                case "script":
                    var clip:Film = new Film();
                    clip.addFrameScript(2, make);
                    addChild(clip);
                    return;
                case "render":
                    stage.invalidate();
            }
            addEventListener(moment, make);
        }

        /** The frames of what was made, and of the clips in it. */
        public function framesMade():Array {
            return made.map(function(clip:MovieClip, index:int, all:Array):Array {
                return framesOf(clip);
            });
        }

        private static function framesOf(clip:MovieClip):Array {
            var frames:Array = [clip.currentFrame];
            for (var place:int = 0; place < clip.numChildren; place++) {
                frames.push(framesOf(MovieClip(clip.getChildAt(place))));
            }
            return frames;
        }

        private static function tried(action:Function):* {
            try {
                return action();
            } catch (error:Error) {
                return "error " + error.errorID;
            }
        }
    }
}
