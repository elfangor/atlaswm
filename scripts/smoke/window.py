"""A minimal Wayland client for scripts/smoke-nested.sh.

usage: window.py APP_ID

Maps one 200x200 xdg toplevel with that app-id (and title), then waits.
It exits when the compositor asks it to close, or when the connection ends.
"""
import os
import select
import sys

from pywayland.client import Display
from pywayland.protocol.wayland import WlCompositor, WlShm
from pywayland.protocol.xdg_shell import XdgWmBase
from pywayland.utils import AnonymousFile

app_id = sys.argv[1]
display = Display()
display.connect()
globals_ = {}


def on_global(registry, name, interface, version):
    for cls in (WlCompositor, WlShm, XdgWmBase):
        if interface == cls.name:
            globals_[interface] = registry.bind(name, cls, min(version, cls.version))


registry = display.get_registry()
registry.dispatcher["global"] = on_global
display.roundtrip()
compositor, shm, wm_base = globals_["wl_compositor"], globals_["wl_shm"], globals_["xdg_wm_base"]
wm_base.dispatcher["ping"] = lambda base, serial: base.pong(serial)

surface = compositor.create_surface()
xdg_surface = wm_base.get_xdg_surface(surface)
toplevel = xdg_surface.get_toplevel()
toplevel.set_title(app_id)
toplevel.set_app_id(app_id)
closed = {"asked": False}
xdg_surface.dispatcher["configure"] = lambda xs, serial: xs.ack_configure(serial)
toplevel.dispatcher["configure"] = lambda *args: None
toplevel.dispatcher["close"] = lambda *args: closed.update(asked=True)
surface.commit()
display.roundtrip()

size = 200 * 200 * 4
pixels = AnonymousFile(size)
pixels.open()
buffer = shm.create_pool(pixels.fd, size).create_buffer(
    0, 200, 200, 200 * 4, WlShm.format.argb8888.value
)
surface.attach(buffer, 0, 0)
surface.commit()

while not closed["asked"]:
    display.flush()
    readable, _, _ = select.select([display.get_fd()], [], [], 0.2)
    if readable and display.dispatch(block=True) == -1:
        break
os._exit(0)
