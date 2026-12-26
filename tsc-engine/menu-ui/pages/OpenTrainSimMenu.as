// Our own page in the game's menus, and the dark theme for the original ones. It is compiled by
// `build.sh` and added to the running movie; the game's files are not changed.
package {
    import flash.display.DisplayObject;
    import flash.display.DisplayObjectContainer;
    import flash.display.Sprite;
    import flash.events.Event;
    import flash.external.ExternalInterface;
    import flash.geom.ColorTransform;

    /** Adds a tile to the main menu that opens the page, and keeps the theme on every screen. */
    public class OpenTrainSimMenu {
        private static const NIGHT:ColorTransform =
            new ColorTransform(0.30, 0.36, 0.52, 1, 2, 5, 14, 0);
        private static const DAY:ColorTransform = new ColorTransform();

        private var root:Object;
        private var page:OTSPage;
        private var tile:OTSTile;
        private var dark:Boolean;

        /** Calls a method of whichever screen has it. The movies hand such an object to the game to
            be called back; the player cannot pass it on. */
        private function tellScreen(method:String):void {
            var waiting:Array = [this.root];
            while (waiting.length > 0) {
                var parent:DisplayObjectContainer = waiting.shift();
                if (method in Object(parent)) {
                    Object(parent)[method]();
                    return;
                }
                for (var i:int = 0; i < parent.numChildren; i++) {
                    var child:DisplayObjectContainer = parent.getChildAt(i) as DisplayObjectContainer;
                    if (child != null) {
                        waiting.push(child);
                    }
                }
            }
        }

        public function OpenTrainSimMenu(root:Object) {
            this.root = root;
            OTS.accent = OTS.colour(String(ExternalInterface.call("OpenTrainSim::Get", "accent")));
            this.dark = ExternalInterface.call("OpenTrainSim::Get", "theme") == "dark";
            ExternalInterface.addCallback("tellScreen", this.tellScreen);
            this.paint();
            root.addEventListener(Event.ENTER_FRAME, this.onFrame);
        }

        private function onFrame(event:Event):void {
            this.placeTile();
        }

        private function placeTile():void {
            var holder:DisplayObjectContainer = this.holder();
            var home:Object = null;
            for (var i:int = 0; i < holder.numChildren; i++) {
                var child:Object = holder.getChildAt(i);
                if ("storeBtn" in child && "liveBtn" in child) {
                    home = child;
                }
            }
            if (home == null || home.storeBtn == null) {
                return;
            }
            if (this.tile == null) {
                this.tile = new OTSTile(this.open);
                this.paint();
            }
            if (this.tile.parent != home) {
                home.addChildAt(this.tile, home.getChildIndex(home.storeBtn));
            }
            // It moves with its neighbour, one space further on, when the screen comes and goes.
            var store:DisplayObject = home.storeBtn;
            this.tile.x = store.x + (store.x - home.liveBtn.x);
            this.tile.y = store.y;
            this.tile.alpha = 1;
            this.tile.visible = store.visible;
        }

        /** What the original screens are in: the root's child that is a menu's parent. */
        private function holder():DisplayObjectContainer {
            for (var i:int = 0; i < root.numChildren; i++) {
                var sprite:DisplayObjectContainer = root.getChildAt(i) as DisplayObjectContainer;
                for (var j:int = 0; sprite != null && j < sprite.numChildren; j++) {
                    if ("menuType" in Object(sprite.getChildAt(j))) {
                        return sprite;
                    }
                }
            }
            return new Sprite();
        }

        private function open():void {
            // The movie's own way to send a screen off and do something else.
            root.triggerEnclosedCall(this.show);
        }

        private function show():void {
            this.page = new OTSPage(this.close, this.setDark);
            root.addChild(this.page);
        }

        private function close():void {
            root.GoToSubMenu("ScreenFrontEndHome.swf");
            this.page.leave();
        }

        private function setDark(on:Boolean):void {
            this.dark = on;
            this.paint();
        }

        /** The player changes the colours of the screens; the picture behind them is dimmed here. */
        private function paint():void {
            root.backgroundHolder.transform.colorTransform = this.dark ? NIGHT : DAY;
            if (this.tile != null) {
                this.tile.dark = this.dark;
                this.tile.draw();
            }
        }
    }
}

import flash.display.DisplayObject;
import flash.display.GradientType;
import flash.display.Graphics;
import flash.display.Loader;
import flash.display.Shape;
import flash.display.Sprite;
import flash.events.Event;
import flash.events.MouseEvent;
import flash.external.ExternalInterface;
import flash.geom.Matrix;
import flash.net.URLRequest;
import flash.text.TextField;
import flash.text.TextFieldAutoSize;
import flash.text.TextFormat;

/** Colours and drawing shared by everything here. */
class OTS {
    public static const ACCENTS:Array = [
        ["amber", 0xFFB02E], ["blue", 0x35B6FF], ["green", 0x3DDC84], ["red", 0xFF5468],
        ["violet", 0xA98BFF]];
    public static const TEXT:uint = 0xEAF1FB;
    public static const QUIET:uint = 0x8FA3C0;
    public static const NAVY:uint = 0x23417A;
    public static var accent:uint = 0xFFB02E;

    public static function colour(name:String):uint {
        for each (var pair:Array in ACCENTS) {
            if (pair[0] == name) {
                return pair[1];
            }
        }
        return ACCENTS[0][1];
    }

    public static function text(words:String, size:int, colour:uint, width:Number = 0):TextField {
        var field:TextField = new TextField();
        field.defaultTextFormat = new TextFormat("$TitleFont", size, colour);
        field.selectable = false;
        field.mouseEnabled = false;
        if (width > 0) {
            field.width = width;
            field.multiline = field.wordWrap = true;
        }
        field.autoSize = TextFieldAutoSize.LEFT;
        field.text = words;
        return field;
    }

    public static function gradient(on:Graphics, top:uint, bottom:uint, height:Number,
            topAlpha:Number = 1, bottomAlpha:Number = 1):void {
        var down:Matrix = new Matrix();
        down.createGradientBox(height, height, Math.PI / 2, 0, 0);
        on.beginGradientFill(GradientType.LINEAR, [top, bottom], [topAlpha, bottomAlpha],
            [0, 255], down);
    }

    /** A colour between two. */
    public static function mix(a:uint, b:uint, share:Number):uint {
        var red:int = (a >> 16) + ((b >> 16) - (a >> 16)) * share;
        var green:int = (a >> 8 & 255) + ((b >> 8 & 255) - (a >> 8 & 255)) * share;
        var blue:int = (a & 255) + ((b & 255) - (a & 255)) * share;
        return red << 16 | green << 8 | blue;
    }

    public static function get(key:String):String {
        return String(ExternalInterface.call("OpenTrainSim::Get", key));
    }

    public static function set(key:String, value:String):void {
        ExternalInterface.call("OpenTrainSim::Set", key, value);
    }
}

/** Something to click that lights up under the mouse. `glow` goes from 0 to 1. */
class OTSClickable extends Sprite {
    protected var glow:Number = 0;
    private var over:Boolean = false;
    private var click:Function;

    public function OTSClickable(click:Function) {
        this.click = click;
        this.buttonMode = true;
        this.mouseChildren = false;
        this.addEventListener(MouseEvent.ROLL_OVER, this.onOver);
        this.addEventListener(MouseEvent.ROLL_OUT, this.onOut);
        this.addEventListener(MouseEvent.CLICK, this.onClick);
    }

    /** Draws it as `glow` is now. */
    public function draw():void {}

    private function onOver(event:MouseEvent):void {
        this.over = true;
        this.addEventListener(Event.ENTER_FRAME, this.onFrame);
    }

    private function onOut(event:MouseEvent):void {
        this.over = false;
        this.addEventListener(Event.ENTER_FRAME, this.onFrame);
    }

    private function onClick(event:MouseEvent):void {
        event.stopPropagation();
        this.click();
    }

    private function onFrame(event:Event):void {
        var wanted:Number = this.over ? 1 : 0;
        this.glow += (wanted - this.glow) * 0.25;
        if (Math.abs(wanted - this.glow) < 0.01) {
            this.glow = wanted;
            this.removeEventListener(Event.ENTER_FRAME, this.onFrame);
        }
        this.draw();
    }
}

/** The tile on the main menu, made to look like the ones beside it. */
class OTSTile extends OTSClickable {
    private static const SIZE:Number = 218;
    public var dark:Boolean = false;
    private var back:Shape = new Shape();
    private var icon:Shape = new Shape();
    private var label:TextField;

    public function OTSTile(click:Function) {
        super(click);
        this.name = "OwnColoursTile";
        this.addChild(this.back);
        this.addChild(this.icon);
        this.label = OTS.text("Extras", 27, OTS.NAVY);
        this.label.x = -this.label.width / 2;
        this.label.y = 44;
        this.icon.scaleX = this.icon.scaleY = 0.76;
        this.addChild(this.label);
        this.draw();
    }

    override public function draw():void {
        var half:Number = SIZE / 2;
        var to:Graphics = this.back.graphics;
        to.clear();
        to.beginFill(0x0A1A33, 0.18);
        to.drawRoundRect(-half + 2, -half + 4, SIZE, SIZE, 8, 8);
        to.endFill();
        var down:Matrix = new Matrix();
        down.createGradientBox(SIZE, SIZE, Math.PI / 2, -half, -half);
        to.beginGradientFill(GradientType.LINEAR,
            [this.dark ? 0x161C28 : 0xFFFFFF, OTS.mix(this.dark ? 0x1F2839 : 0xBECADA,
            this.dark ? 0x35507F : 0x2E5CA8, this.glow)], [1, 1], [0, 255], down);
        to.drawRoundRect(-half, -half, SIZE, SIZE, 8, 8);
        to.endFill();
        // A signal showing green over a track.
        to = this.icon.graphics;
        to.clear();
        var ink:uint = this.dark ? 0xCDD9EC : OTS.NAVY;
        this.label.textColor = ink;
        to.beginFill(ink);
        to.drawRoundRect(-22, -78, 44, 84, 22, 22);
        to.drawRect(-4, 6, 8, 26);
        to.drawRoundRect(-30, 30, 60, 8, 4, 4);
        to.endFill();
        var lights:Array = [0xFF5468, 0xFFB02E, 0x3DDC84];
        for (var i:int = 0; i < 3; i++) {
            to.beginFill(lights[i], i == 2 ? 1 : 0.35 + 0.65 * this.glow);
            to.drawCircle(0, -60 + i * 24, 9);
            to.endFill();
        }
    }
}

/** A button of the page. */
class OTSButton extends OTSClickable {
    private var wide:Number;
    private var high:Number;
    private var filled:Boolean;
    private var label:TextField;

    public function OTSButton(words:String, wide:Number, high:Number, filled:Boolean,
            click:Function) {
        super(click);
        this.wide = wide;
        this.high = high;
        this.filled = filled;
        this.label = OTS.text(words, high * 0.42, filled ? 0x0B1220 : OTS.TEXT);
        this.label.x = (wide - this.label.width) / 2;
        this.label.y = (high - this.label.height) / 2;
        this.addChild(this.label);
        this.draw();
    }

    override public function draw():void {
        var to:Graphics = this.graphics;
        to.clear();
        if (this.filled) {
            to.beginFill(OTS.accent, 0.18 + 0.22 * this.glow);
            to.drawRoundRect(-7, -7, this.wide + 14, this.high + 14, this.high + 14,
                this.high + 14);
            to.endFill();
            to.beginFill(OTS.mix(OTS.accent, 0xFFFFFF, 0.3 * this.glow));
        } else {
            to.lineStyle(2, OTS.mix(0x3A4C6B, OTS.accent, this.glow));
            to.beginFill(OTS.mix(0x16223A, 0x20304F, this.glow), 0.9);
        }
        to.drawRoundRect(0, 0, this.wide, this.high, this.high, this.high);
        to.endFill();
    }
}

/** A heading of the page's side, one of which is chosen. */
class OTSTab extends OTSClickable {
    public var chosen:Boolean = false;
    private var label:TextField;

    public function OTSTab(words:String, click:Function) {
        super(click);
        this.label = OTS.text(words, 32, OTS.TEXT);
        this.label.x = 34;
        this.label.y = 14;
        this.addChild(this.label);
        this.draw();
    }

    override public function draw():void {
        var to:Graphics = this.graphics;
        to.clear();
        to.beginFill(0xFFFFFF, this.chosen ? 0.10 : 0.06 * this.glow);
        to.drawRoundRect(0, 0, 330, 70, 14, 14);
        to.endFill();
        if (this.chosen || this.glow > 0) {
            to.beginFill(OTS.accent, this.chosen ? 1 : this.glow);
            to.drawRoundRect(0, 13, 6, 44, 6, 6);
            to.endFill();
        }
        this.label.alpha = this.chosen ? 1 : 0.65 + 0.35 * this.glow;
    }
}

/** A line of the page with a viewer's setting: its name, what it does, and its values in turn. */
class OTSSetting extends OTSClickable {
    private static const WIDE:Number = 1130;
    private var key:String;
    private var values:Array;
    private var names:Array;
    private var at:int;
    private var shown:TextField;
    /** Where the knob of a switch is, from 0 to 1. */
    private var knob:Number;

    /** Without `names` it is a switch. */
    public function OTSSetting(key:String, words:String, hint:String, values:Array = null,
            names:Array = null) {
        super(this.next);
        this.key = key;
        this.values = values || ["false", "true"];
        this.names = names;
        this.at = this.values.indexOf(OTS.get(key));
        this.knob = this.at;
        var title:TextField = OTS.text(words, 28, OTS.TEXT);
        title.x = 28;
        title.y = 10;
        this.addChild(title);
        var under:TextField = OTS.text(hint, 19, OTS.QUIET);
        under.x = 28;
        under.y = 46;
        this.addChild(under);
        if (names != null) {
            this.shown = OTS.text("", 26, OTS.TEXT);
            this.addChild(this.shown);
        }
        this.draw();
    }

    private function next():void {
        this.at = (this.at + 1) % this.values.length;
        OTS.set(this.key, this.values[this.at]);
        if (this.names == null) {
            this.addEventListener(Event.ENTER_FRAME, this.slide);
        }
        this.draw();
    }

    private function slide(event:Event):void {
        this.knob += (this.at - this.knob) * 0.3;
        if (Math.abs(this.at - this.knob) < 0.01) {
            this.knob = this.at;
            this.removeEventListener(Event.ENTER_FRAME, this.slide);
        }
        this.draw();
    }

    override public function draw():void {
        var to:Graphics = this.graphics;
        to.clear();
        to.beginFill(OTS.mix(0x121C30, 0x1D2B47, this.glow), 0.88);
        to.drawRoundRect(0, 0, WIDE, 82, 16, 16);
        to.endFill();
        if (this.names == null) {
            var on:Number = Math.max(0, this.knob);
            to.beginFill(OTS.mix(0x3A4860, OTS.accent, on));
            to.drawRoundRect(WIDE - 104, 22, 74, 38, 38, 38);
            to.endFill();
            to.beginFill(0xFFFFFF);
            to.drawCircle(WIDE - 85 + 36 * on, 41, 14);
            to.endFill();
            return;
        }
        // A value the page does not offer, such as one set by hand, is shown as it is.
        this.shown.text = this.at < 0 ? OTS.get(this.key) : this.names[this.at];
        this.shown.x = WIDE - 64 - this.shown.width;
        this.shown.y = 24;
        to.lineStyle(4, OTS.accent, 0.6 + 0.4 * this.glow);
        to.moveTo(WIDE - 44, 31);
        to.lineTo(WIDE - 34, 41);
        to.lineTo(WIDE - 44, 51);
        to.lineStyle();
    }
}

/** A small picture of a theme, to choose it by. */
class OTSTheme extends OTSClickable {
    public var chosen:Boolean = false;
    private var dark:Boolean;

    public function OTSTheme(words:String, dark:Boolean, click:Function) {
        super(click);
        this.dark = dark;
        var label:TextField = OTS.text(words, 28, OTS.TEXT);
        label.x = (440 - label.width) / 2;
        label.y = 268;
        this.addChild(label);
        this.draw();
    }

    override public function draw():void {
        var to:Graphics = this.graphics;
        to.clear();
        to.lineStyle(this.chosen ? 5 : 2,
            this.chosen ? OTS.accent : OTS.mix(0x3A4C6B, OTS.accent, this.glow));
        OTS.gradient(to, this.dark ? 0x0A1428 : 0x7CC6EA, this.dark ? 0x1B2B4A : 0xE9EFC8, 250);
        to.drawRoundRect(0, 0, 440, 250, 20, 20);
        to.endFill();
        to.lineStyle();
        to.beginFill(this.dark ? 0x0C1A24 : 0x5E9A55);
        to.moveTo(3, 150);
        to.curveTo(110, 90, 220, 140);
        to.curveTo(330, 175, 437, 110);
        to.lineTo(437, 180);
        to.lineTo(3, 180);
        to.endFill();
        for (var i:int = 0; i < 4; i++) {
            to.beginFill(this.dark ? 0x22314F : 0xFFFFFF);
            to.drawRoundRect(28 + i * 98, 148, 86, 80, 8, 8);
            to.endFill();
            to.beginFill(this.dark ? 0xDCE7F7 : OTS.NAVY);
            to.drawCircle(71 + i * 98, 176, 13);
            to.drawRoundRect(46 + i * 98, 202, 50, 8, 8, 8);
            to.endFill();
        }
        if (this.dark) {
            to.beginFill(0xF4F1DC);
            to.drawCircle(372, 52, 20);
            to.endFill();
        } else {
            to.beginFill(0xFFF3B0, 0.9);
            to.drawCircle(372, 52, 24);
            to.endFill();
        }
    }
}

/** A dot of an accent colour. */
class OTSSwatch extends OTSClickable {
    public var chosen:Boolean = false;
    private var colour:uint;

    public function OTSSwatch(colour:uint, click:Function) {
        super(click);
        this.colour = colour;
        this.draw();
    }

    override public function draw():void {
        var to:Graphics = this.graphics;
        to.clear();
        to.beginFill(this.colour, this.chosen ? 0.35 : 0.25 * this.glow);
        to.drawCircle(36, 36, 36);
        to.endFill();
        to.beginFill(this.colour);
        to.drawCircle(36, 36, 22 + 3 * this.glow);
        to.endFill();
        if (this.chosen) {
            to.lineStyle(5, 0x0B1220);
            to.moveTo(26, 36);
            to.lineTo(34, 44);
            to.lineTo(47, 28);
            to.lineStyle();
        }
    }
}

/** Night countryside with a lit train passing through it now and then. */
class OTSScene extends Sprite {
    private static const GROUND:Number = 965;
    private var stars:Array = [];
    private var far:Shape = new Shape();
    private var near:Shape = new Shape();
    private var train:Sprite = new Sprite();
    private var time:Number = 0;

    public function OTSScene() {
        this.mouseEnabled = this.mouseChildren = false;
        var sky:Shape = new Shape();
        OTS.gradient(sky.graphics, 0x050912, 0x1A2C50, 1080);
        sky.graphics.drawRect(0, 0, 1920, 1080);
        sky.graphics.endFill();
        this.addChild(sky);
        for (var i:int = 0; i < 3; i++) {
            var layer:Shape = new Shape();
            for (var j:int = 0; j < 45; j++) {
                layer.graphics.beginFill(0xFFFFFF, 0.3 + Math.random() * 0.7);
                layer.graphics.drawCircle(Math.random() * 1920, Math.random() * 720,
                    0.8 + Math.random() * 1.4);
                layer.graphics.endFill();
            }
            this.stars.push(layer);
            this.addChild(layer);
        }
        var moon:Shape = new Shape();
        for (i = 5; i > 0; i--) {
            moon.graphics.beginFill(0xDCE8FF, 0.035);
            moon.graphics.drawCircle(1800, 96, 42 + i * 18);
            moon.graphics.endFill();
        }
        moon.graphics.beginFill(0xF4F1DC);
        moon.graphics.drawCircle(1800, 96, 42);
        moon.graphics.endFill();
        this.addChild(moon);
        this.hills(this.far.graphics, 0x101D36, 820, 70, 480);
        this.addChild(this.far);
        this.drawTrain();
        this.addChild(this.train);
        this.hills(this.near.graphics, 0x070D19, 1010, 22, 320);
        this.addChild(this.near);
        var track:Shape = new Shape();
        track.graphics.beginFill(0x2B3B59);
        track.graphics.drawRect(0, GROUND, 1920, 4);
        track.graphics.endFill();
        this.addChildAt(track, this.getChildIndex(this.train));
        this.addEventListener(Event.ENTER_FRAME, this.onFrame);
        this.onFrame(null);
    }

    public function stop():void {
        this.removeEventListener(Event.ENTER_FRAME, this.onFrame);
    }

    /** Two screens of hills that repeat, so that they can roll by without an end. */
    private function hills(to:Graphics, colour:uint, y:Number, high:Number, wide:Number):void {
        to.beginFill(colour);
        to.moveTo(0, y);
        for (var x:Number = 0; x < 3840; x += wide) {
            to.curveTo(x + wide / 4, y - high, x + wide / 2, y);
            to.curveTo(x + wide * 3 / 4, y + high / 2, x + wide, y);
        }
        to.lineTo(3840, 1080);
        to.lineTo(0, 1080);
        to.endFill();
    }

    private function drawTrain():void {
        var to:Graphics = this.train.graphics;
        for (var car:int = 0; car < 5; car++) {
            var left:Number = -car * 262;
            to.beginFill(0x1E2C48);
            if (car == 0) {
                to.moveTo(left - 250, GROUND - 60);
                to.lineTo(left - 46, GROUND - 60);
                to.curveTo(left - 8, GROUND - 54, left, GROUND - 14);
                to.lineTo(left - 250, GROUND - 14);
            } else {
                to.drawRoundRect(left - 250, GROUND - 60, 250, 46, 8, 8);
            }
            to.endFill();
            to.beginFill(0x0B1220);
            for each (var wheel:int in [215, 190, 60, 35]) {
                to.drawCircle(left - wheel, GROUND - 8, 8);
            }
            to.endFill();
            for (var pane:int = 0; pane < 8; pane++) {
                to.beginFill(0xFFD98A, 0.95);
                to.drawRoundRect(left - 238 + pane * 25, GROUND - 50, 17, 15, 4, 4);
                to.endFill();
            }
            to.beginFill(0xFFD98A, 0.10);
            to.drawRect(left - 238, GROUND + 4, 192, 14);
            to.endFill();
        }
        // The headlight's beam.
        var beam:Matrix = new Matrix();
        beam.createGradientBox(360, 120, 0, 0, GROUND - 80);
        to.beginGradientFill(GradientType.LINEAR, [0xFFF4CC, 0xFFF4CC], [0.45, 0], [0, 255], beam);
        to.moveTo(-4, GROUND - 28);
        to.lineTo(360, GROUND - 74);
        to.lineTo(360, GROUND + 14);
        to.lineTo(-4, GROUND - 18);
        to.endFill();
        to.beginFill(0xFFFBE8);
        to.drawCircle(-5, GROUND - 23, 5);
        to.endFill();
    }

    private function onFrame(event:Event):void {
        this.time += 1 / 60;
        for (var i:int = 0; i < this.stars.length; i++) {
            this.stars[i].alpha = 0.6 + 0.4 * Math.sin(this.time * (0.7 + i * 0.4) + i * 2);
        }
        this.far.x = -(this.time * 6) % 480;
        this.near.x = -(this.time * 26) % 320;
        // It passes in nine seconds and comes back after another five.
        this.train.x = -400 + (this.time + 1.5) % 14 * 420;
    }
}

/** The page: a side with tabs, and what the chosen one has. */
class OTSPage extends Sprite {
    private var back:Function;
    private var setDark:Function;
    private var scene:OTSScene = new OTSScene();
    private var tabs:Array = [];
    private var body:Sprite;
    private var chosen:int = 0;
    private var leaving:Boolean = false;
    private var line:Shape = new Shape();
    /** Numbers counting up: field, and what they get to. */
    private var counts:Array = [];

    public function OTSPage(back:Function, setDark:Function) {
        this.back = back;
        this.setDark = setDark;
        // The dark theme leaves what is named so alone.
        this.name = "OwnColoursPage";
        this.addChild(this.scene);
        var shade:Shape = new Shape();
        shade.graphics.beginFill(0x070D19, 0.55);
        shade.graphics.drawRoundRect(90, 215, 390, 620, 26, 26);
        shade.graphics.endFill();
        this.addChild(shade);
        var title:TextField = OTS.text("OpenTrainSim", 72, OTS.TEXT);
        title.x = 116;
        title.y = 66;
        this.addChild(title);
        this.line.x = 120;
        this.line.y = 164;
        this.addChild(this.line);
        var names:Array = ["Surprise me", "Look", "Driving", "Picture"];
        for (var i:int = 0; i < names.length; i++) {
            var tab:OTSTab = new OTSTab(names[i], this.chooser(i));
            tab.x = 120;
            tab.y = 245 + i * 84;
            this.tabs.push(tab);
            this.addChild(tab);
        }
        var button:OTSButton = new OTSButton("Main menu", 330, 64, false, this.goBack);
        button.x = 120;
        button.y = 740;
        this.addChild(button);
        this.alpha = 0;
        this.choose(0);
        this.addEventListener(Event.ENTER_FRAME, this.onFrame);
        // Nothing behind the page is to be clicked through it.
        this.addEventListener(MouseEvent.CLICK, this.swallow);
    }

    public function leave():void {
        this.leaving = true;
    }

    private function goBack():void {
        if (!this.leaving) {
            this.back();
        }
    }

    private function swallow(event:MouseEvent):void {
        event.stopPropagation();
    }

    private function chooser(tab:int):Function {
        var page:OTSPage = this;
        return function():void { page.choose(tab); };
    }

    private function choose(tab:int):void {
        this.chosen = tab;
        for (var i:int = 0; i < this.tabs.length; i++) {
            this.tabs[i].chosen = i == tab;
            this.tabs[i].draw();
        }
        if (this.body != null) {
            this.removeChild(this.body);
        }
        this.counts = [];
        this.body = new Sprite();
        // It slides up into place.
        this.body.x = 600;
        this.body.y = 260;
        this.body.alpha = 0;
        this.addChild(this.body);
        var fill:Function = [this.surprise, this.look, this.driving, this.picture][tab];
        fill();
        this.line.graphics.clear();
        this.line.graphics.beginFill(OTS.accent);
        this.line.graphics.drawRoundRect(0, 0, 330, 5, 5, 5);
        this.line.graphics.endFill();
    }

    private function onFrame(event:Event):void {
        this.alpha += ((this.leaving ? 0 : 1) - this.alpha) * 0.16;
        // The player keeps so few steps of it that it would never get there.
        if (!this.leaving && this.alpha > 0.96) {
            this.alpha = 1;
        }
        if (this.leaving && this.alpha < 0.02) {
            this.removeEventListener(Event.ENTER_FRAME, this.onFrame);
            this.scene.stop();
            this.parent.removeChild(this);
            return;
        }
        this.body.y += (215 - this.body.y) * 0.2;
        this.body.alpha = Math.min(1, this.body.alpha + 0.07);
        for each (var count:Array in this.counts) {
            if (count[2] < count[1]) {
                count[2] += Math.max(1, Math.ceil((count[1] - count[2]) * 0.09));
                count[0].text = String(count[2]);
            }
        }
    }

    private function put(what:DisplayObject, x:Number, y:Number):DisplayObject {
        what.x = x;
        what.y = y;
        this.body.addChild(what);
        return what;
    }

    private function heading(words:String, under:String):void {
        this.put(OTS.text(words, 46, OTS.TEXT), 0, 0);
        this.put(OTS.text(under, 23, OTS.QUIET), 0, 62);
    }

    private function surprise():void {
        this.heading("Surprise me", "Let the points fall where they may: any train, anywhere.");
        var facts:Object = ExternalInterface.call("OpenTrainSim::Facts");
        var names:Array = ["routes", "trains", "scenarios"];
        for (var i:int = 0; i < 3; i++) {
            var number:TextField = OTS.text("0", 58, OTS.accent);
            this.put(number, 720 + i * 150, -14);
            this.put(OTS.text(names[i], 21, OTS.QUIET), 722 + i * 150, 58);
            this.counts.push([number, facts[names[i]], 0]);
        }
        this.roll();
    }

    private var drawn:Sprite;

    /** Picks a train and a place, and shows them on a card. */
    private function roll():void {
        if (this.drawn != null && this.drawn.parent == this.body) {
            this.body.removeChild(this.drawn);
        }
        var card:Sprite = this.drawn = new Sprite();
        this.put(card, 0, 130);
        card.graphics.beginFill(0x121C30, 0.92);
        card.graphics.drawRoundRect(0, 0, 1130, 380, 24, 24);
        card.graphics.endFill();
        var picked:Object = ExternalInterface.call("OpenTrainSim::Surprise");
        if (picked == null) {
            var none:TextField = OTS.text("There is no train and route to drive.", 28, OTS.TEXT);
            none.x = none.y = 40;
            card.addChild(none);
            return;
        }
        this.showPicture(card, picked.trainPicture, 32);
        this.showPicture(card, picked.routePicture, 397);
        var lines:Array = [["TRAIN", picked.train], ["ROUTE", picked.route],
            ["FROM", picked.start]];
        for (var i:int = 0; i < 3; i++) {
            var y:Number = 32 + i * 112;
            var small:TextField = OTS.text(lines[i][0], 18, OTS.accent);
            small.x = 770;
            small.y = y;
            card.addChild(small);
            var words:String = lines[i][1];
            var large:TextField = OTS.text(words.length > 48 ? words.substr(0, 46) + "…" : words,
                25, OTS.TEXT, 335);
            large.x = 770;
            large.y = y + 24;
            card.addChild(large);
        }
        this.put(new OTSButton("Drive it", 300, 76, true, this.drive), 0, 545);
        this.put(new OTSButton("Roll again", 300, 76, false, this.roll), 330, 545);
    }

    private function showPicture(card:Sprite, file:String, x:Number):void {
        card.graphics.beginFill(0x0B1220);
        card.graphics.drawRoundRect(x, 32, 345, 316, 14, 14);
        card.graphics.endFill();
        if (!file) {
            var none:TextField = OTS.text("No picture", 22, OTS.QUIET);
            none.x = x + (345 - none.width) / 2;
            none.y = 175;
            card.addChild(none);
            return;
        }
        var loader:Loader = new Loader();
        loader.contentLoaderInfo.addEventListener(Event.COMPLETE, function(event:Event):void {
            // As large as fits, in the middle.
            var scale:Number = Math.min(345 / loader.width, 316 / loader.height);
            loader.scaleX = loader.scaleY = scale;
            loader.x = x + (345 - loader.width) / 2;
            loader.y = 32 + (316 - loader.height) / 2;
        });
        loader.load(new URLRequest(file));
        card.addChild(loader);
    }

    private function drive():void {
        ExternalInterface.call("QuickDriveInterface::StartQuickDrive");
    }

    private function look():void {
        this.heading("Look", "How the original menus look. This page likes the night.");
        var dark:Boolean = OTS.get("theme") == "dark";
        for (var i:int = 0; i < 2; i++) {
            var theme:OTSTheme = new OTSTheme(["Original", "Midnight"][i], i == 1,
                this.themer(i == 1));
            theme.chosen = dark == (i == 1);
            theme.draw();
            this.put(theme, i * 480, 125);
        }
        this.put(OTS.text("Accent", 30, OTS.TEXT), 0, 470);
        for (i = 0; i < OTS.ACCENTS.length; i++) {
            var swatch:OTSSwatch = new OTSSwatch(OTS.ACCENTS[i][1], this.painter(i));
            swatch.chosen = OTS.ACCENTS[i][1] == OTS.accent;
            swatch.draw();
            this.put(swatch, i * 96, 520);
        }
    }

    private function themer(dark:Boolean):Function {
        var page:OTSPage = this;
        return function():void {
            OTS.set("theme", dark ? "dark" : "original");
            page.setDark(dark);
            page.choose(1);
        };
    }

    private function painter(accent:int):Function {
        var page:OTSPage = this;
        return function():void {
            OTS.accent = OTS.ACCENTS[accent][1];
            OTS.set("accent", OTS.ACCENTS[accent][0]);
            page.choose(1);
        };
    }

    private function driving():void {
        this.heading("Driving", "Settings of the simulator that the original menus do not have.");
        this.settings([
            new OTSSetting("hud", "HUD", "How much is shown over the view",
                ["full", "minimal", "off"], ["Full", "Minimal", "Off"]),
            new OTSSetting("classic_hud", "Classic HUD", "Draw it with the game's own pictures"),
            new OTSSetting("exit_on_spad", "Strict signals",
                "Passing a signal at danger ends the drive"),
            new OTSSetting("show_fps", "Frame rate counter", "Show how fast it is drawn")]);
    }

    private function picture():void {
        this.heading("Picture", "Clearer, further or faster: these apply to the next drive.");
        this.settings([
            new OTSSetting("distance", "View distance", "How far the scenery is drawn",
                ["1", "2", "4", "6", "8", "12", "16"],
                ["1 km", "2 km", "4 km", "6 km", "8 km", "12 km", "16 km"]),
            new OTSSetting("antialiasing", "Antialiasing", "Smooth edges; the later, the slower",
                ["0", "1", "2", "3", "6"],
                ["Off", "FXAA", "FXAA + 4x MSAA", "FXAA + 8x MSAA", "FXAA + 2x2 SSAA"]),
            new OTSSetting("fov", "Field of view", "A wider one shows more of the cab",
                ["default", "55", "65", "75", "85", "95"],
                ["Game's own", "55°", "65°", "75°", "85°", "95°"]),
            new OTSSetting("vsync", "Vertical sync", "Draw in step with the screen"),
            new OTSSetting("fullscreen", "Full screen", "Drives fill the whole screen")]);
    }

    private function settings(lines:Array):void {
        for (var i:int = 0; i < lines.length; i++) {
            this.put(lines[i], 0, 125 + i * 98);
        }
    }
}
