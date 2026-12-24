"""Asks the DAKZO window to close, as the X in its title bar does. X11 only."""
import ctypes as c

x = c.CDLL("libX11.so.6")
W = c.c_ulong
x.XOpenDisplay.restype = c.c_void_p
D = c.c_void_p(x.XOpenDisplay(None))
x.XDefaultRootWindow.argtypes, x.XDefaultRootWindow.restype = [c.c_void_p], W
x.XInternAtom.argtypes, x.XInternAtom.restype = [c.c_void_p, c.c_char_p, c.c_int], W
x.XQueryTree.argtypes = [c.c_void_p, W, c.POINTER(W), c.POINTER(W), c.POINTER(c.POINTER(W)), c.POINTER(c.c_uint)]
x.XFetchName.argtypes = [c.c_void_p, W, c.POINTER(c.c_char_p)]
x.XGetWMProtocols.argtypes = [c.c_void_p, W, c.POINTER(c.POINTER(W)), c.POINTER(c.c_int)]
x.XSendEvent.argtypes = [c.c_void_p, W, c.c_int, c.c_long, c.c_void_p]
x.XSync.argtypes = [c.c_void_p, c.c_int]


class Message(c.Structure):
    _fields_ = [("type", c.c_int), ("serial", c.c_ulong), ("sent", c.c_int), ("display", c.c_void_p),
                ("window", W), ("kind", W), ("format", c.c_int), ("data", c.c_long * 5), ("rest", c.c_long * 24)]


def windows(w):
    yield w
    root, parent, kids, n = W(), W(), c.POINTER(W)(), c.c_uint()
    if x.XQueryTree(D, w, root, parent, kids, n):
        for i in range(n.value):
            yield from windows(kids[i])


protocols, delete = x.XInternAtom(D, b"WM_PROTOCOLS", 0), x.XInternAtom(D, b"WM_DELETE_WINDOW", 0)
asked = 0
for w in windows(x.XDefaultRootWindow(D)):
    name, known, n = c.c_char_p(), c.POINTER(W)(), c.c_int()
    if x.XFetchName(D, w, name) and name.value and b"DAKZO" in name.value and x.XGetWMProtocols(D, w, known, n):
        if delete in known[:n.value]:
            m = Message(33, 0, 1, D, w, protocols, 32, (c.c_long * 5)(delete, 0, 0, 0, 0))
            x.XSendEvent(D, w, 0, 0, c.byref(m))
            asked += 1
x.XSync(D, 0)
raise SystemExit(0 if asked else 1)
