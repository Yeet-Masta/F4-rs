package scaleform.gfx {
    import __ruffle__.getTextFieldEx;
    import __ruffle__.setTextFieldEx;

    import flash.text.TextField;
    import flash.utils.Dictionary;

    /**
     * What Scaleform adds to text fields. The player does what the first three pairs of functions say. The other settings
     * are kept and given back, and nothing else comes of them.
     */
    public final class TextFieldEx extends InteractiveObjectEx {
        public static const VALIGN_NONE:String = "none";
        public static const VALIGN_TOP:String = "top";
        public static const VALIGN_CENTER:String = "center";
        public static const VALIGN_BOTTOM:String = "bottom";
        public static const TEXTAUTOSZ_NONE:String = "none";
        public static const TEXTAUTOSZ_SHRINK:String = "shrink";
        public static const TEXTAUTOSZ_FIT:String = "fit";
        public static const VAUTOSIZE_NONE:String = "none";
        public static const VAUTOSIZE_TOP:String = "top";
        public static const VAUTOSIZE_CENTER:String = "center";
        public static const VAUTOSIZE_BOTTOM:String = "bottom";

        /** The settings of each field, by their names. */
        private static var settings:Dictionary = new Dictionary(true);

        private static function keep(field:TextField, name:String, value:*):void {
            if (settings[field] == undefined) {
                settings[field] = {};
            }
            settings[field][name] = value;
        }

        /** Changes something in the player. As in Scaleform, movies have to allow it first. */
        private static function change(field:TextField, setting:String, value:String):void {
            if (Extensions.enabled) {
                setTextFieldEx(field, setting, value);
            }
        }

        private static function kept(field:TextField, name:String, otherwise:*):* {
            var own:Object = settings[field];
            return own != null && name in own ? own[name] : otherwise;
        }

        public static function appendHtml(field:TextField, html:String):void {
            var added:TextField = new TextField();
            added.defaultTextFormat = field.defaultTextFormat;
            added.multiline = true;
            added.htmlText = html;
            var start:int = field.length;
            var text:String = added.text;
            field.appendText(text);
            for (var index:int = 0; index < text.length; index++) {
                field.setTextFormat(added.getTextFormat(index, index + 1), start + index, start + index + 1);
            }
        }

        public static function setIMEEnabled(field:TextField, isEnabled:Boolean):void {
        }

        public static function setImageSubstitutions(field:TextField, substitutions:Object):void {
        }

        public static function updateImageSubstitution(field:TextField, id:String, image:Object):void {
        }

        public static function setVerticalAlign(field:TextField, value:String):void {
            change(field, "verticalAlign", value);
        }

        public static function getVerticalAlign(field:TextField):String {
            return getTextFieldEx(field, "verticalAlign");
        }

        public static function setVerticalAutoSize(field:TextField, value:String):void {
            change(field, "verticalAutoSize", value);
        }

        public static function getVerticalAutoSize(field:TextField):String {
            return getTextFieldEx(field, "verticalAutoSize");
        }

        public static function setTextAutoSize(field:TextField, value:String):void {
            change(field, "textAutoSize", value);
        }

        public static function getTextAutoSize(field:TextField):String {
            return getTextFieldEx(field, "textAutoSize");
        }

        public static function setNoTranslate(field:TextField, value:Boolean):void {
            keep(field, "NoTranslate", value);
        }

        public static function getNoTranslate(field:TextField):Boolean {
            return kept(field, "NoTranslate", false);
        }

        public static function setBidirectionalTextEnabled(field:TextField, value:Boolean):void {
            keep(field, "BidirectionalTextEnabled", value);
        }

        public static function getBidirectionalTextEnabled(field:TextField):Boolean {
            return kept(field, "BidirectionalTextEnabled", false);
        }

        public static function setSelectionTextColor(field:TextField, value:uint):void {
            keep(field, "SelectionTextColor", value);
        }

        public static function getSelectionTextColor(field:TextField):uint {
            return kept(field, "SelectionTextColor", 0xFFFFFFFF);
        }

        public static function setSelectionBkgColor(field:TextField, value:uint):void {
            keep(field, "SelectionBkgColor", value);
        }

        public static function getSelectionBkgColor(field:TextField):uint {
            return kept(field, "SelectionBkgColor", 0xFF000000);
        }

        public static function setInactiveSelectionTextColor(field:TextField, value:uint):void {
            keep(field, "InactiveSelectionTextColor", value);
        }

        public static function getInactiveSelectionTextColor(field:TextField):uint {
            return kept(field, "InactiveSelectionTextColor", 0xFFFFFFFF);
        }

        public static function setInactiveSelectionBkgColor(field:TextField, value:uint):void {
            keep(field, "InactiveSelectionBkgColor", value);
        }

        public static function getInactiveSelectionBkgColor(field:TextField):uint {
            return kept(field, "InactiveSelectionBkgColor", 0xFF000000);
        }
    }
}
