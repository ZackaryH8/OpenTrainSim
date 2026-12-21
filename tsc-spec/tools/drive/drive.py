#!/usr/bin/env python3
"""Drives the running game on an X11 desktop. See README.md.

drive.py launch                 start the game through Steam, wait for its window
drive.py quit [menu]            leave the drive and close the game; "menu" = already at the main menu
drive.py shot FILE [hud]        picture of the game window; "hud" = only the bottom strip
drive.py key NAME[:SECONDS]...  press keys, e.g. w:1 a:3 shift+w:0.3 Escape
drive.py click X Y              click, in the coordinates of a full "shot"
drive.py wins                   list windows (for finding out why nothing is sent)

Keys, clicks and pictures work only while the game window has the focus.
"""
import ctypes as C,sys,time,subprocess,re
X=C.CDLL("libX11.so.6");T=C.CDLL("libXtst.so.6")
X.XOpenDisplay.restype=C.c_void_p;X.XOpenDisplay.argtypes=[C.c_char_p]
X.XStringToKeysym.restype=C.c_ulong;X.XStringToKeysym.argtypes=[C.c_char_p]
X.XKeysymToKeycode.argtypes=[C.c_void_p,C.c_ulong]
for f in("XFlush",):getattr(X,f).argtypes=[C.c_void_p]
T.XTestFakeKeyEvent.argtypes=[C.c_void_p,C.c_uint,C.c_int,C.c_ulong]
T.XTestFakeButtonEvent.argtypes=[C.c_void_p,C.c_uint,C.c_int,C.c_ulong]
T.XTestFakeMotionEvent.argtypes=[C.c_void_p,C.c_int,C.c_int,C.c_int,C.c_ulong]
d=X.XOpenDisplay(None)
def sh(*a):return subprocess.run(a,capture_output=True,text=True).stdout
def active():
    w=re.search(r"0x[0-9a-f]+",sh("xprop","-root","_NET_ACTIVE_WINDOW"))
    return (w.group(),sh("xprop","-id",w.group(),"WM_CLASS","_NET_WM_NAME","WM_NAME")) if w else ("","")
def guard():
    i,p=active()
    if "\"steam_app_24010\"" not in p:sys.exit("game not focused; nothing sent: "+p)
def spot(x,y):
    o=sh("xwininfo","-id",active()[0])
    X0,Y0,W,H=[int(re.search(k+r":\s+(-?\d+)",o).group(1)) for k in("Absolute upper-left X","Absolute upper-left Y","Width","Height")]
    f=min(1280/W,720/H);return X0+round(int(x)/f),Y0+round(int(y)/f)
def key(n,h=.08):
    mods=n.split("+");n=mods.pop()
    if mods:
        m=[X.XKeysymToKeycode(d,X.XStringToKeysym({"shift":"Shift_L","ctrl":"Control_L"}[i].encode())) for i in mods]
        for i in m:T.XTestFakeKeyEvent(d,i,1,0)
        X.XFlush(d);time.sleep(.1)
        try:key(n,h)
        finally:
            for i in m:T.XTestFakeKeyEvent(d,i,0,0)
            X.XFlush(d)
        return
    c=X.XKeysymToKeycode(d,X.XStringToKeysym(n.encode()))
    if not c:sys.exit("no key "+n)
    T.XTestFakeKeyEvent(d,c,1,0);X.XFlush(d);time.sleep(h);T.XTestFakeKeyEvent(d,c,0,0);X.XFlush(d);time.sleep(.12)
def focused():
    return '"steam_app_24010"' in active()[1] and "Train Simulator" in active()[1]
def running():
    return subprocess.run(["pgrep","-f","RailWorks64.exe -windowed"],capture_output=True).returncode==0
def click(x,y):
    guard();T.XTestFakeMotionEvent(d,-1,*spot(x,y),0);X.XFlush(d);time.sleep(.15)
    T.XTestFakeButtonEvent(d,1,1,0);X.XFlush(d);time.sleep(.08);T.XTestFakeButtonEvent(d,1,0,0);X.XFlush(d)
def launch():
    if running():sys.exit("already running")
    subprocess.Popen(["steam","steam://rungameid/24010"],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,start_new_session=True)
    for _ in range(45):
        time.sleep(2)
        if focused():time.sleep(14);return print("at the main menu")
    sys.exit("no game window after 90 s")
def quit(in_drive):
    if in_drive:
        guard();key("Escape");time.sleep(2);click(461,496);time.sleep(2);click(363,484);time.sleep(8);click(118,590);time.sleep(3)
    click(94,142)
    for _ in range(12):
        if not running():return print("closed")
        time.sleep(1)
    sys.exit("still running; take a shot and look")
if __name__=="__main__":
    a=sys.argv[1:]
    if not a:sys.exit(__doc__)
    if a[0]=="shot":
        guard();crop=["-crop","933x190+0+530"] if "hud" in a[2:] else []
        subprocess.run(["import","-window",active()[0],"-resize","1280x720",*crop,"+repage",a[1]])
    elif a[0]=="wins":
        for w in re.findall(r"0x[0-9a-f]+",sh("xprop","-root","_NET_CLIENT_LIST")):print(w,re.sub(r"\s+"," ",sh("xprop","-id",w,"WM_CLASS","_NET_WM_NAME")))
    elif a[0]=="key":
        for k in a[1:]:
            guard();n,_,h=k.partition(":");key(n,float(h or .08))
    elif a[0]=="click":click(a[1],a[2])
    elif a[0]=="launch":launch()
    elif a[0]=="quit":quit("menu" not in a[1:])
    else:sys.exit(__doc__)
