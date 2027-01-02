package {
    import flash.display.DisplayObject;
    import flash.display.InteractiveObject;
    import flash.display.Loader;
    import flash.display.MovieClip;
    import flash.display.Sprite;
    import flash.events.Event;
    import flash.geom.ColorTransform;
    import flash.geom.Point;
    import flash.geom.Rectangle;
    import flash.net.URLRequest;
    import flash.system.ApplicationDomain;
    import flash.text.TextField;
    import flash.text.TextFormat;
    import flash.utils.Timer;
    import flash.utils.getDefinitionByName;
    import flash.utils.getQualifiedClassName;
    import scaleform.gfx.MouseEventEx;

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

        /**
         * Lets a script set something of a film that its timeline moves. Tells for each property where the film is in
         * the next frames.
         */
        public function setAndMove():Array {
            return [
                ["nothing", null], ["visible", true], ["alpha", 0.5], ["alpha", 1], ["rotation", 10], ["rotation", 0],
                ["scaleX", 2], ["scaleY", 1], ["x", 0], ["y", 0], ["width", 0], ["height", 0], ["filters", null],
                ["filters", []], ["blendMode", "normal"], ["blendMode", "add"], ["cacheAsBitmap", true], ["mask", null],
                ["scrollRect", null], ["mouseEnabled", false], ["tabEnabled", true],
                ["transform", new Sprite().transform], ["colorTransform", new ColorTransform()], ["hitArea", null],
                ["scale9Grid", null], ["buttonMode", true], ["opaqueBackground", null]
            ].map(function(setting:Array, index:int, all:Array):Array {
                var reel:Reel = new Reel();
                addChild(reel);
                var film:MovieClip = reel.first;
                if (setting[0] == "colorTransform") {
                    film.transform.colorTransform = setting[1];
                } else if (setting[0] != "nothing") {
                    film[setting[0]] = setting[1];
                }
                var places:Array = [setting[0]];
                for (var frame:int = 3; frame < 5; frame++) {
                    reel.gotoAndStop(frame);
                    places.push(film.x);
                }
                removeChild(reel);
                return places;
            });
        }

        /** The ends of lines, by the numbers of their letters, as they come back from a field. */
        public function linesBack():Array {
            var field:TextField = new TextField();
            field.multiline = true;
            var numbers:Function = function(text:String):Array {
                return text.split("").map(function(letter:String, index:int, all:Array):int {
                    return letter.charCodeAt(0);
                });
            };
            var found:Array = [];
            for each (var text:String in ["a\nb", "a\rb", "a\r\nb", "a\n\nb", "a\n", "\n\r", "a\r\n\r\nb"]) {
                field.text = text;
                found.push(["text", numbers(field.text), field.length, field.numLines, numbers(field.getLineText(0))]);
                field.appendText(text);
                found.push(["appended", numbers(field.text), field.length, field.numLines]);
                field.htmlText = text;
                found.push(["html", numbers(field.text), field.length, field.numLines, field.getLineOffset(field.numLines - 1)]);
                field.replaceText(0, 1, text);
                found.push(["replaced", numbers(field.text), field.length, field.numLines]);
            }
            field.htmlText = "a<br>b<p>c</p>d";
            found.push(["tags", numbers(field.text), field.length, field.numLines]);
            return found;
        }

        /** Makes films that go to another frame at once: what happens to each of them, in the order of the letters. */
        public function makeAndGo(steps:String):void {
            made = [];
            for (var turn:int = 0; turn < 3; turn++) {
                var clip:MovieClip;
                for each (var step:String in steps.split("")) {
                    switch (step) {
                        case "n":
                            clip = new Film();
                            made.push(clip);
                            break;
                        case "r":
                            clip = new Reel();
                            made.push(clip);
                            break;
                        case "c":
                            MovieClip(clip.getChildAt(0)).gotoAndPlay(2);
                            break;
                        case "d":
                            MovieClip(clip.getChildAt(0)).gotoAndStop(2);
                            break;
                        case "s":
                            clip.addFrameScript(0, clip.stop);
                            break;
                        case "a":
                            addChild(clip);
                            break;
                        case "p":
                            clip.gotoAndPlay(3);
                            break;
                        case "q":
                            clip.gotoAndPlay(5);
                            break;
                    }
                }
            }
        }

        /** Who is seen behind private names that a class shares with the one that it extends. */
        public function privateNames():Array {
            var child:Child = new Child();
            return [child.fromParent(), child.fromChild(), new Parent().fromParent()];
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

        /** What the mouse was over when it last moved. */
        private var hitName:String = "";
        private var scene:Sprite;

        private static function box(name:String, x:int, y:int, width:int, height:int):Sprite {
            var made:Sprite = new Sprite();
            made.name = name;
            made.graphics.beginFill(0x808080);
            made.graphics.drawRect(x, y, width, height);
            made.graphics.endFill();
            return made;
        }

        /**
         * Shows a box that another box catches the mouse for, with a child. Each bit of a number changes something.
         */
        public function makeHitArea(bits:int):void {
            if (scene) {
                removeChild(scene);
            } else {
                stage.addEventListener("mouseMove", function(event:Object):void {
                    hitName = event.target == stage ? "stage" : event.target.name;
                });
            }
            scene = new Sprite();
            scene.name = "scene";
            addChild(scene);
            var below:Sprite = box("below", 0, 0, 300, 300);
            var holder:Sprite = box("holder", 100, 100, 100, 100);
            var child:Sprite = box("child", 150, 50, 100, 100);
            var area:Sprite = box("area", 130, 130, 50, 150);
            scene.addChild(below);
            scene.addChild(holder);
            holder.addChild(child);
            holder.hitArea = area;
            switch (bits & 3) {
                case 0:
                    holder.addChild(area);
                    break;
                case 1:
                    scene.addChild(area);
                    break;
                case 2:
                    scene.addChildAt(area, 0);
            }
            area.visible = (bits & 4) == 0;
            area.mouseEnabled = (bits & 8) == 0;
            holder.mouseEnabled = (bits & 16) == 0;
            holder.mouseChildren = (bits & 32) == 0;
            holder.visible = (bits & 64) == 0;
        }

        /** Gives the name of what the mouse moved over, and forgets it. */
        public function takeHit():String {
            var name:String = hitName;
            hitName = "";
            return name;
        }

        /** Shows a box that remembers what the mouse does to it, and turns the additions of Scaleform on or off. */
        public function watchMouse(isExtended:Boolean):void {
            getDefinitionByName("scaleform.gfx.Extensions").enabled = isExtended;
            var target:Sprite = box("target", 100, 100, 100, 100);
            addChild(target);
            for each (var type:String in ["mouseMove", "mouseDown", "mouseUp", "click", "mouseOver",
                    "mouseOut", "rollOver", "rollOut", "mouseWheel", "releaseOutside"]) {
                target.addEventListener(type, remember);
            }
        }

        /** Shows or hides the box of `watchMouse`. */
        public function showTarget(isShown:Boolean):void {
            getChildByName("target").visible = isShown;
        }

        private var events:Array = [];

        private function remember(event:Event):void {
            var extended:MouseEventEx = event as MouseEventEx;
            events.push(event.type + " " + getQualifiedClassName(event) + (extended ?
                [" ", extended.buttonIdx, extended.mouseIdx, extended.nestingIdx].join(" ") : ""));
        }

        /** Remembers keys too. */
        public function watchKeys():void {
            stage.addEventListener("keyDown", function(event:Object):void {
                events.push("key");
            });
        }

        /** Gives what was remembered, and forgets it. */
        public function takeEvents():Array {
            var taken:Array = events;
            events = [];
            return taken;
        }

        /** Where letters of texts are that can be seen in part, or not at all. */
        public function boundaries():Array {
            var results:Array = [];
            for each (var text:String in ["", "a", "a ", "a\n", "\n", "one two three four five six seven eight nine ten",
                    "one\ntwo\nthree\nfour\nfive\nsix", "Averyveryveryveryveryverylongword and more of that"]) {
                for (var way:int = 0; way < 4; way++) {
                    var field:TextField = new TextField();
                    field.defaultTextFormat = new TextFormat("$MAIN_Font", 20);
                    field.embedFonts = true;
                    field.width = 100;
                    field.height = 50;
                    field.wordWrap = field.multiline = (way & 1) != 0;
                    addChild(field);
                    field.text = text;
                    if (way & 2) {
                        field.scrollV = 2;
                    }
                    for (var index:int = -1; index <= text.length; index++) {
                        var place:Rectangle = field.getCharBoundaries(index);
                        results.push([text.substr(0, 6), way, index, place ?
                            [Math.round(place.x), Math.round(place.y), Math.round(place.width), Math.round(place.height)] : null]);
                    }
                    removeChild(field);
                }
            }
            return results;
        }

        /** What sizes do to a box that is 100 high and wide, and to one that is mirrored. */
        public function sizes():Array {
            var results:Array = [];
            var made:Sprite = box("sized", 0, 0, 100, 100);
            addChild(made);
            for each (var start:Number in [1, -1]) {
                for each (var size:Number in [50, 0, -50, -500, NaN, Infinity]) {
                    made.scaleX = made.scaleY = start;
                    made.height = size;
                    results.push([start, size, made.scaleX, made.scaleY]);
                    made.scaleX = made.scaleY = start;
                    made.width = size;
                    results.push([start, size, made.scaleX, made.scaleY]);
                }
            }
            removeChild(made);
            return results;
        }

        /** How high lines of fonts are. */
        public function heights():Array {
            var results:Array = [];
            for each (var font:String in ["$MAIN_Font", "$Terminal_Font", "$MAIN_Font_Bold", "$HandwrittenFont", "$CONTROLLER_Buttons"]) {
                for (var size:int = 9; size <= 40; size++) {
                    var field:TextField = new TextField();
                    field.defaultTextFormat = new TextFormat(font, size);
                    field.embedFonts = true;
                    field.multiline = true;
                    addChild(field);
                    field.text = "a";
                    var one:Number = field.textHeight;
                    field.text = "a\nb\nc\nd\ne\nf\ng\nh\ni\nj";
                    var line:* = field.getLineMetrics(1);
                    results.push([font, size, one, field.textHeight, line.ascent, line.descent, line.leading, line.height]);
                    removeChild(field);
                }
            }
            return results;
        }

        /** How wide clips are with a box in them, at places between two pixels. */
        public function widths():Array {
            var results:Array = [];
            for each (var scale:Number in [1, 0.75, 1.3, 0.6945]) {
                for (var left:int = -7; left < 400; left += 37) {
                    for (var size:int = 1; size < 9000; size += 283) {
                        var box:Sprite = new Sprite();
                        box.graphics.beginFill(0);
                        box.graphics.drawRect(0, 0, size / 20, 12);
                        box.x = (left + 0.5) / 20;
                        box.scaleX = scale;
                        var clip:Sprite = new Sprite();
                        clip.addChild(box);
                        results.push([scale, size, box.width, clip.width]);
                    }
                }
            }
            return results;
        }

        /** The bounds of clips with a box in them, as what they are in sees them, or what is in them. */
        public function bounds(isInside:Boolean):Array {
            var results:Array = [];
            for each (var scale:Number in [1, 0.75, 1.3, 0.6945, 2.4]) {
                for (var left:int = -307; left < 900; left += 37) {
                    for (var size:int = 1; size < 3000; size += 283) {
                        var box:Sprite = new Sprite();
                        box.graphics.beginFill(0);
                        box.graphics.drawRect(0, 0, size / 20, 12);
                        box.x = left / 20;
                        box.scaleX = scale;
                        var inner:Sprite = new Sprite();
                        inner.addChild(box);
                        inner.x = 3.35;
                        var clip:Sprite = new Sprite();
                        clip.addChild(inner);
                        var all:Array = isInside ? [clip.getBounds(box)] : [box.getBounds(inner), box.getBounds(clip), box.getBounds(box)];
                        for each (var found:Rectangle in all) {
                            results.push([scale, left, size, found.x, found.y, found.width, found.height]);
                        }
                    }
                }
            }
            return results;
        }

        /** Places in a clip as the stage and another clip see them. */
        public function carried():Array {
            var results:Array = [];
            var outer:Sprite = new Sprite();
            var inner:Sprite = new Sprite();
            addChild(outer);
            outer.addChild(inner);
            for each (var scale:Number in [1, 0.75, 1.3, 0.6945, 2.4]) {
                outer.scaleX = outer.scaleY = scale;
                outer.x = 3.35;
                for (var twips:int = -300; twips < 600; twips += 7) {
                    inner.x = twips / 20;
                    inner.y = twips / 20;
                    for each (var place:Number in [0, 0.01, 10.33]) {
                        var global:Point = inner.localToGlobal(new Point(place, place));
                        var local:Point = outer.globalToLocal(global);
                        var own:Point = inner.globalToLocal(new Point(place, place));
                        results.push([scale, twips, place, global.x, global.y, local.x, local.y, own.x, own.y,
                            stage.localToGlobal(new Point(place, place)).x, inner.getBounds(stage).x == inner.getBounds(root).x]);
                    }
                }
            }
            removeChild(outer);
            return results;
        }

        /** How wide and high fields are that fit their letters. */
        public function fitted():Array {
            var results:Array = [];
            for each (var font:String in ["$MAIN_Font", "$Terminal_Font", "$MAIN_Font_Bold", "$HandwrittenFont", "$CONTROLLER_Buttons"]) {
                for (var size:int = 9; size <= 40; size++) {
                    for each (var text:String in ["A", "B", "C", "X", "WORLD MAP", "Lower letters too"]) {
                        var field:TextField = new TextField();
                        field.defaultTextFormat = new TextFormat(font, size);
                        field.embedFonts = true;
                        field.autoSize = "left";
                        addChild(field);
                        field.text = text;
                        results.push([field.width, field.textWidth, field.height, field.textHeight]);
                        removeChild(field);
                    }
                }
            }
            return results;
        }

        /** The bounds of fields that fit their letters, before and after a script reads where they are. */
        public function fieldBounds(align:String):Array {
            var results:Array = [];
            var field:TextField = new TextField();
            field.defaultTextFormat = new TextFormat("$MAIN_Font", 21);
            field.embedFonts = true;
            field.autoSize = align;
            addChild(field);
            for (var twips:int = -300; twips < 600; twips++) {
                field.text = "AB";
                field.x = twips / 20;
                field.y = twips / 20 + 0.037;
                var before:Rectangle = field.getBounds(this);
                field.text = "Long";
                var unread:Rectangle = field.getBounds(this);
                var x:Number = field.x;
                var read:Rectangle = field.getBounds(this);
                field.text = "AB";
                field.getBounds(this);
                field.x = twips / 20;
                results.push([before.x, before.y, before.width, before.height, unread.x, unread.y, unread.width, unread.height, x,
                    read.x, read.y, read.width, read.height, field.x]);
            }
            removeChild(field);
            return results;
        }

        /** Where the mouse is for the stage, and for clips at some places with some scales. */
        public function mouseIn():Array {
            var results:Array = [stage.mouseX, stage.mouseY, mouseX, mouseY];
            var clip:Sprite = new Sprite();
            addChild(clip);
            for each (var place:Number in [0, -46, 12.35]) {
                clip.x = clip.y = place;
                for each (var scale:Number in [1, 1.25, 0.75, 4.3625, 0.6945]) {
                    clip.scaleX = clip.scaleY = scale;
                    results.push(clip.mouseX, clip.mouseY);
                }
            }
            removeChild(clip);
            return results;
        }

        /** Where a field is after something was done to it, which is no new text. */
        public function touched(what:String):Array {
            var results:Array = [];
            var field:TextField = new TextField();
            field.defaultTextFormat = new TextFormat("$MAIN_Font", 21);
            field.embedFonts = true;
            field.width = 90;
            addChild(field);
            field.text = "Some text";
            var changes:Object = {
                nothing: function():void {},
                width: function():void { field.width = field.width == 90 ? 80 : 90; },
                height: function():void { field.height = field.height == 90 ? 80 : 90; },
                sameWidth: function():void { field.width = field.width; },
                sameScale: function():void { field.scaleY = field.scaleY; },
                rotation: function():void { field.rotation = field.rotation; },
                format: function():void { field.setTextFormat(new TextFormat("$MAIN_Font", field.getTextFormat().size == 21 ? 22 : 21)); },
                sameFormat: function():void { field.setTextFormat(field.getTextFormat()); },
                defaultFormat: function():void { field.defaultTextFormat = new TextFormat("$MAIN_Font", field.defaultTextFormat.size == 21 ? 22 : 21); },
                color: function():void { field.textColor = field.textColor + 1; },
                wrap: function():void { field.wordWrap = !field.wordWrap; },
                multiline: function():void { field.multiline = !field.multiline; },
                border: function():void { field.border = !field.border; },
                background: function():void { field.background = !field.background; },
                filters: function():void { field.filters = []; },
                alpha: function():void { field.alpha = 0.5; },
                shrink: function():void { getDefinitionByName("scaleform.gfx.TextFieldEx").setTextAutoSize(field, "shrink"); },
                vertical: function():void { getDefinitionByName("scaleform.gfx.TextFieldEx").setVerticalAlign(field, "center"); },
                append: function():void { field.appendText("a"); },
                replace: function():void { field.replaceText(0, 1, "b"); },
                html: function():void { field.htmlText = "<b>" + twips + "</b>"; },
                measure: function():void { field.textHeight; field.getLineMetrics(0); field.getCharBoundaries(0); field.numLines; },
                selectable: function():void { field.selectable = !field.selectable; },
                type: function():void { field.type = field.type == "input" ? "dynamic" : "input"; },
                align: function():void { var format:TextFormat = field.getTextFormat(); format.align = format.align == "left" ? "right" : "left"; field.setTextFormat(format); },
                embed: function():void { field.embedFonts = true; },
                add: function():void { removeChild(field); addChild(field); }
            };
            for (var twips:int = -140; twips < 100; twips++) {
                field.x; field.y;
                field.x = twips / 20;
                field.y = twips / 20;
                changes[what]();
                results.push([twips, field.x, field.y]);
            }
            removeChild(field);
            return results;
        }

        /** Where fields are that fit their letters, after they have got others: as it is read at once, and again. */
        public function refitted(align:String):Array {
            var results:Array = [];
            var field:TextField = new TextField();
            field.defaultTextFormat = new TextFormat("$MAIN_Font", 21);
            field.embedFonts = true;
            field.autoSize = align;
            field.text = "AB";
            addChild(field);
            for (var twips:int = -300; twips < 600; twips++) {
                field.text = "AB";
                field.x = twips / 20;
                field.y = twips / 20 + 0.037;
                field.text = "BA";
                results.push([twips, field.x, field.y, field.x]);
            }
            for (twips = -140; twips < -130; twips++) {
                field.text = "AB";
                field.x = twips / 20;
                field.y = twips / 20;
                for each (var next:String in ["AC", "Long", "B"]) {
                    field.text = next;
                    results.push([twips, field.x, field.y, field.width]);
                }
                field.y = twips / 20;
                field.text = "C";
                results.push([twips, field.x, field.y, field.width]);
            }
            for each (var text:String in ["A", "Long", "B", "Longer", "C", "The longest"]) {
                field.text = text;
                results.push([field.width, field.x, field.y, field.x]);
            }
            removeChild(field);
            return results;
        }

        /** Where things are after they were put somewhere. */
        public function put():Array {
            var results:Array = [];
            for each (var made:* in [new Sprite(), new TextField()]) {
                addChild(made);
                for each (var x:Number in [0.01, 0.02, 0.024, 0.025, 0.026, 0.03, 0.04, 0.05, 0.06, 0.07, 0.074, 0.075, 0.08, 0.1,
                        25.95, 135.55, 109.6 + 25.95, 100.3, 100.349, 33.33, 1000.77, 0.999, 0.949, 77.7749]) {
                    for each (var sign:int in [1, -1]) {
                        made.x = x * sign;
                        made.y = x * sign;
                        var place:Number = made.x;
                        // To put something where it is can move it.
                        made.x = made.x;
                        made.x = made.x;
                        results.push([made is Sprite, x * sign, place, made.y, made.x]);
                    }
                }
                removeChild(made);
            }
            return results;
        }

        private var turned:Array = [];

        /** Shows boxes of some sizes at some places, which say where the mouse is on them. */
        public function makeTurned():void {
            for each (var scale:Number in [1, 0.6945, 2.4, 0.1234, -1.3]) {
                for each (var angle:Number in [0, 30]) {
                    var outer:Sprite = box("outer", 0, 0, 10, 10);
                    outer.x = 100.35;
                    outer.y = 77.7;
                    outer.scaleX = outer.scaleY = scale;
                    outer.rotation = angle;
                    addChild(outer);
                    turned.push(outer);
                }
            }
        }

        /** Where the mouse is on them. */
        public function miceOnTurned():Array {
            return turned.map(function(made:Sprite, index:int, all:Array):Array {
                return [made.mouseX, made.mouseY];
            });
        }

        /** Which letters are at places of a text. */
        public function lettersAt(font:String, size:Number):Array {
            var results:Array = [];
            var field:TextField = new TextField();
            field.defaultTextFormat = new TextFormat(font, size);
            field.embedFonts = true;
            field.multiline = field.wordWrap = true;
            field.width = 200;
            field.height = 100;
            addChild(field);
            field.text = "0xF4A0 one\ntwo ,;. three four five six seven\n\nnine ten eleven twelve";
            for (var y:Number = -1; y < 155; y += 1.3) {
                if (y > 105 && field.length > 10) {
                    field.text = "ab\ncd";
                }
                for (var x:Number = -3; x < 205; x += 13.7) {
                    results.push([x, y, field.getCharIndexAtPoint(x, y), field.getLineIndexAtPoint(x, y)]);
                }
            }
            removeChild(field);
            return results;
        }

        /** Which sizes boxes have after they were set, whatever their shape and place. */
        public function sizesBack():Array {
            var results:Array = [];
            for each (var start:Number in [0, -3.35, 10.05]) {
                for each (var size:Number in [1, 10, 151, 33.35, 417.95]) {
                    for each (var place:Number in [0, 7.35, 122.45]) {
                        var made:Sprite = new Sprite();
                        var inner:Sprite = box("inner", 3, 5, 100, 100);
                        inner.x = inner.y = start;
                        inner.scaleX = inner.scaleY = size / 77;
                        made.addChild(inner);
                        made.x = made.y = place;
                        addChild(made);
                        for each (var wanted:Number in [505.3, 27.8, 99.95, 1.05, 333.35, 700]) {
                            made.height = wanted;
                            results.push([start, size, place, wanted, made.height]);
                        }
                        removeChild(made);
                    }
                }
            }
            return results;
        }

        /** Loads a picture in front of a box from 100 to 200, and shows only the left and upper part of it. */
        public function makePictured():void {
            makeLined(0, 1, true);
            var loader:Loader = new Loader();
            loader.name = "picture";
            var part:Sprite = box("part", 0, 0, 130, 130);
            scene.addChild(loader);
            scene.addChild(part);
            loader.mask = part;
            loader.load(new URLRequest("img://Trial"));
        }

        /** Asks for a movie and a picture at once. Each tells its name when it is there. */
        public function askForBoth():void {
            events = [];
            for each (var path:String in ["PipboyMessageBox.swf", "img://Trial"]) {
                var loader:Loader = new Loader();
                loader.name = path;
                loader.contentLoaderInfo.addEventListener("complete", function(event:Event):void {
                    events.push(event.target.loader.name);
                });
                loader.load(new URLRequest(path));
            }
        }

        private var content:MovieClip;
        private var contentHolder:Sprite = new Sprite();

        /** Loads the box for questions of the Pip-Boy, and puts what is in it elsewhere. */
        public function loadElsewhere():void {
            var loader:Loader = new Loader();
            loader.contentLoaderInfo.addEventListener("complete", function(event:Event):void {
                content = MovieClip(loader.content);
                contentHolder.addChild(content);
            });
            loader.load(new URLRequest("PipboyMessageBox.swf"));
            addChild(contentHolder);
        }

        /** Unloads the box. Tells what is where before and after that. */
        public function unloadElsewhere():Array {
            var inner:DisplayObject = content.getChildAt(0);
            stage.focus = InteractiveObject(inner);
            var tell:Function = function():Array {
                return [contentHolder.numChildren, content.numChildren, content.parent == contentHolder, inner.parent == content,
                    stage.focus == inner];
            };
            var before:Array = tell();
            content.loaderInfo.loader.unload();
            return [before, tell()];
        }

        private var failed:int = 0;

        /** Asks for a movie that is not there, and then closes the loader or asks for another one that is not there. */
        public function loadAndLeave(isClosed:Boolean):void {
            var loader:Loader = new Loader();
            loader.contentLoaderInfo.addEventListener("ioError", function(event:Event):void {
                failed++;
            });
            loader.load(new URLRequest("NotThere.swf"));
            if (isClosed) {
                loader.close();
            } else {
                loader.load(new URLRequest("NotThereEither.swf"));
            }
        }

        /** How many movies were not there, as scripts have heard. */
        public function countFailed():int {
            return failed;
        }

        /** Which of the changes of a long text, and of how far it is scrolled, tell a script that it was scrolled. */
        public function scrolled():Array {
            var results:Array = [];
            var field:TextField = new TextField();
            field.defaultTextFormat = new TextFormat("$MAIN_Font", 20);
            field.embedFonts = true;
            field.multiline = field.wordWrap = true;
            field.width = field.height = 100;
            addChild(field);
            var heard:int = 0;
            field.addEventListener("scroll", function(event:Event):void {
                heard++;
            });
            var tell:Function = function(what:String):void {
                results.push([what, heard, field.scrollV, field.maxScrollV, field.bottomScrollV]);
                heard = 0;
            };
            var long:String = "a\nb\nc\nd\ne\nf\ng\nh";
            field.text = long;
            tell("text");
            field.scrollV = 3;
            tell("down");
            field.scrollV = 3;
            tell("again");
            field.text = long + "\ni";
            tell("longer");
            field.htmlText = long;
            tell("html");
            field.scrollV = 1;
            tell("up");
            field.scrollV = 100;
            tell("far");
            field.text = "a\nb\nc\nd";
            tell("shorter");
            field.text = "a";
            tell("short");
            field.text = long;
            field.scrollV = 2;
            heard = 0;
            field.appendText("\nj");
            tell("appended");
            field.height = 50;
            tell("lower");
            field.scrollV = 0;
            tell("zero");
            field.scrollV = -5;
            tell("below");
            removeChild(field);
            return results;
        }

        private var page:TextField;

        /** Shows eight lines at the upper left, of which the fourth is cut. */
        public function showPage():void {
            page = new TextField();
            page.defaultTextFormat = new TextFormat("$MAIN_Font", 20);
            page.embedFonts = true;
            page.multiline = true;
            page.width = page.height = 100;
            page.text = "a\nb\nc\nd\ne\nf\ng\nh";
            addChild(page);
        }

        /** The first of its lines that can be seen. */
        public function firstLine():int {
            return page.scrollV;
        }

        private var ticks:int = 0;

        /** Counts how often a timer comes that is due after so many milliseconds. */
        public function startTicking(delay:Number):void {
            var timer:Timer = new Timer(delay);
            timer.addEventListener("timer", function(event:Event):void {
                ticks++;
            });
            timer.start();
        }

        public function countTicks():int {
            return ticks;
        }

        /** Shows a box with a line around it, as thick as is wanted. */
        public function makeLined(thickness:Number, scale:Number, isFilled:Boolean):void {
            if (scene) {
                removeChild(scene);
            } else {
                stage.addEventListener("mouseMove", function(event:Object):void {
                    hitName = event.target == stage ? "stage" : event.target.name;
                });
            }
            scene = new Sprite();
            scene.name = "scene";
            addChild(scene);
            var lined:Sprite = new Sprite();
            lined.name = "lined";
            lined.graphics.lineStyle(thickness);
            if (isFilled) {
                lined.graphics.beginFill(0);
            }
            lined.graphics.drawRect(0, 0, 100, 100);
            lined.x = lined.y = 100;
            lined.scaleX = lined.scaleY = scale;
            scene.addChild(lined);
        }

        /** Shows a box from `left`, in twentieths of a pixel, that is scaled: itself, or as the mask of a larger one. */
        public function makeMask(left:Number, scale:Number, isMask:Boolean):void {
            makeLined(0, 1, true);
            scene.removeChildAt(0);
            var scaled:Sprite = box("scaled", 0, 0, 10, 10);
            scaled.x = scaled.y = left / 20;
            scaled.scaleX = scaled.scaleY = scale;
            if (isMask) {
                var masked:Sprite = box("masked", 0, 0, 400, 400);
                scene.addChild(masked);
                masked.mask = scaled;
            }
            scene.addChild(scaled);
        }

        /** What has the focus after the thing with the focus was hidden, or taken away for a moment. */
        public function focusAfter():Array {
            var results:Array = [];
            for each (var inner:InteractiveObject in [new TextField(), new Sprite()]) {
                inner.name = "inner";
                var outer:Sprite = new Sprite();
                outer.addChild(inner);
                addChild(outer);
                stage.focus = inner;
                inner.visible = false;
                results.push(stage.focus == inner);
                outer.visible = false;
                results.push(stage.focus == inner);
                outer.removeChild(inner);
                results.push(stage.focus == inner);
                outer.addChild(inner);
                results.push(stage.focus == inner);
                removeChild(outer);
                stage.focus = null;
            }
            return results;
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
