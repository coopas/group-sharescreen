#!/bin/bash
# Prova que parar de mostrar a tela fecha a captura do sistema: dbus-run-session motor/tests/portal.sh
# O portal é de mentira e vive em um D-Bus só dele: nada da sua tela é lido.
set -euo pipefail
cd "$(dirname "$0")/../.."
t=$(mktemp -d); trap 'kill $p 2>/dev/null; rm -rf "$t"' EXIT
cat > "$t/portal.py" <<'P'
import os, sys
from gi.repository import Gio, GLib
S = "org.freedesktop.portal."
X = """<node><interface name="org.freedesktop.portal.ScreenCast">
<method name="CreateSession"><arg type="a{sv}" direction="in"/><arg type="o" direction="out"/></method>
<method name="SelectSources"><arg type="o" direction="in"/><arg type="a{sv}" direction="in"/><arg type="o" direction="out"/></method>
<method name="Start"><arg type="o" direction="in"/><arg type="s" direction="in"/><arg type="a{sv}" direction="in"/><arg type="o" direction="out"/></method>
<method name="OpenPipeWireRemote"><arg type="o" direction="in"/><arg type="a{sv}" direction="in"/><arg type="h" direction="out"/></method>
<property name="AvailableCursorModes" type="u" access="read"/><property name="AvailableSourceTypes" type="u" access="read"/><property name="version" type="u" access="read"/>
</interface></node>"""
Y = """<node><interface name="org.freedesktop.portal.Session"><method name="Close"/><signal name="Closed"><arg type="a{sv}"/></signal><property name="version" type="u" access="read"/></interface></node>"""
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
num = lambda *a: GLib.Variant("u", 7)
def sessao(c, de, o, i, m, a, inv):
    open(sys.argv[1], "w").close(); inv.return_value(None)
def chama(c, de, o, i, m, a, inv):
    quem = de[1:].replace(".", "_"); op = a.unpack()[-1]
    if m == "OpenPipeWireRemote":
        l = Gio.UnixFDList.new(); l.append(os.open("/dev/null", os.O_RDONLY))
        return inv.return_value_with_unix_fd_list(GLib.Variant("(h)", (0,)), l)
    pedido = f"/org/freedesktop/portal/desktop/request/{quem}/{op['handle_token']}"
    r = {}
    if m == "CreateSession":
        s = f"/org/freedesktop/portal/desktop/session/{quem}/{op['session_handle_token']}"
        bus.register_object(s, Gio.DBusNodeInfo.new_for_xml(Y).interfaces[0], sessao, num, None)
        r = {"session_handle": GLib.Variant("s", s)}
    if m == "Start": r = {"streams": GLib.Variant("a(ua{sv})", [(42, {})])}
    inv.return_value(GLib.Variant("(o)", (pedido,)))
    GLib.timeout_add(50, lambda: bus.emit_signal(None, pedido, S + "Request", "Response", GLib.Variant("(ua{sv})", (0, r))) and False)
bus.register_object("/org/freedesktop/portal/desktop", Gio.DBusNodeInfo.new_for_xml(X).interfaces[0], chama, num, None)
Gio.bus_own_name_on_connection(bus, S + "Desktop", 0, None, None)
GLib.MainLoop().run()
P
for n in parar_fecha_a_captura_do_sistema a_ultima_ponta_fora_do_tokio_tambem_fecha; do
    export PORTAL_FECHOU=$t/$n
    python3 "$t/portal.py" "$PORTAL_FECHOU" & p=$!
    sleep 1
    cargo test --locked -p motor --lib "$n" -- --ignored
    kill $p; wait $p 2>/dev/null || true
done
